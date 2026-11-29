//! How the second batch's packages behave together (backend evolution XWP, round 2): the merge queue's
//! re-verification of accepted work (WP6b, ADR-245) against the verification inputs in the evidence key (WP8) and the
//! tree the seal holds (WP7); pause, abandon and quit during that re-verification (WP9); a pause while a hand-in
//! finishes (WP9, F-094) against the goal's budget (WP6a); half-prepared workspace recovery (WP9) under the
//! confinement of Tower's git (WP7); and a database from before the second batch opened by this Tower (WP6b, WP6a,
//! WP8). Every flow is real: the scripted engines, real git, the real bridge for ACP.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, MergeQueueStatus, ProjectView, Settings, TraceEntry};
use tower_core::{EventKind, Lang, LifecycleState, Mode, PauseReason};
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, NewGoalInput, NullSink, Paths, Supervisor};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

struct Harness {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    repo: PathBuf,
    sup: Supervisor,
    scenario: String,
    extra: Vec<(String, String)>,
}

impl Harness {
    fn paths(&self) -> Paths {
        Paths::new(self.root.join("tower"))
    }

    fn db(&self) -> PathBuf {
        self.root.join("tower/tower.db")
    }
}

fn config(root: &Path, scenario: &str, extra: &[(String, String)]) -> Config {
    let mut pairs = vec![
        ("PATH".to_string(), std::env::var("PATH").unwrap()),
        ("HOME".to_string(), root.join("home").display().to_string()),
        ("PI_FAKE_SCENARIO".to_string(), scenario.to_string()),
    ];
    pairs.extend(extra.iter().cloned());
    Config {
        paths: Paths::new(root.join("tower")),
        extension_source: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
        env: Some(ShellEnv::from_pairs(pairs)),
        demo_engine: None,
    }
}

async fn start(root: &Path, scenario: &str, extra: &[(String, String)]) -> Supervisor {
    let sup = Supervisor::start(config(root, scenario, extra), Arc::new(NullSink)).await.unwrap();
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_pi.py");
    // English, so the flows do not depend on the machine's language.
    sup.save_settings(Settings { pi_path: fake.display().to_string(), language: "en".into(), ..sup.settings() })
        .unwrap();
    sup
}

/// A repository with one commit and a supervisor whose scripted Pi plays `scenario`, with `extra` in the environment
/// Tower and its engines see.
async fn harness_with(scenario: &str, extra: &[(&str, &str)]) -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Ada"]);
    git(&repo, &["config", "user.email", "ada@example.com"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    let extra: Vec<(String, String)> = extra.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let sup = start(&root, scenario, &extra).await;
    Harness { _tmp: tmp, root, repo, sup, scenario: scenario.into(), extra }
}

async fn harness(scenario: &str) -> Harness {
    harness_with(scenario, &[]).await
}

/// Tower quits, what the quit cut off winds down (a real quit ends the process), and a new Tower starts on the same
/// data folder.
async fn restart(h: Harness) -> Harness {
    h.sup.shutdown().await;
    let Harness { _tmp, root, repo, sup, scenario, extra } = h;
    drop(sup);
    tokio::time::sleep(Duration::from_secs(3)).await;
    let sup = start(&root, &scenario, &extra).await;
    Harness { _tmp, root, repo, sup, scenario, extra }
}

fn has_node() -> bool {
    std::env::var("PATH").unwrap().split(':').any(|d| Path::new(d).join("node").is_file())
}

/// The scripted ACP agent, behind the real bridge, as the goal's engine (`env`: its knobs). None without node.
fn use_acp(h: &Harness, env: &str) -> bool {
    if !has_node() {
        eprintln!("skipping the ACP leg: node is not installed");
        return false;
    }
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    h.sup
        .save_settings(Settings {
            engine: "claude-code".into(),
            claude_acp_command: format!("{env} python3 {}", fake.display()),
            ..h.sup.settings()
        })
        .unwrap();
    true
}

fn exec(id: &str, command: &str) -> Criterion {
    Criterion {
        id: id.into(),
        title: format!("{id} passes"),
        kind: CriterionKind::Exec { command: command.into(), timeout_secs: 60 },
    }
}

fn contract(criteria: Vec<Criterion>) -> Contract {
    let mut c = Contract::quick("Create done.txt", None, Lang::En);
    c.criteria = criteria;
    c
}

async fn project(h: &Harness) -> ProjectView {
    match h.sup.projects().unwrap().into_iter().next() {
        Some(p) => p,
        None => h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap(),
    }
}

async fn create(h: &Harness, contract: Contract) -> String {
    let p = project(h).await;
    h.sup
        .create_goal(NewGoalInput { project_id: p.id, title: "Create a file".into(), contract, ratify: true })
        .await
        .unwrap()
        .id
}

fn summary(h: &Harness, id: &str) -> GoalSummary {
    h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap()
}

fn events(h: &Harness, id: &str) -> Vec<TraceEntry> {
    let mut trace = h.sup.trace(id, None, 5000).unwrap();
    trace.sort_by_key(|e| e.seq);
    trace
}

fn names(trace: &[TraceEntry]) -> Vec<&'static str> {
    trace.iter().map(|e| e.event.name()).collect()
}

fn count(h: &Harness, id: &str, kind: &str) -> usize {
    events(h, id).iter().filter(|e| e.event.name() == kind).count()
}

/// The events after the first `from`.
fn since(h: &Harness, id: &str, from: usize) -> Vec<TraceEntry> {
    events(h, id).split_off(from)
}

fn errors(h: &Harness, id: &str) -> Vec<String> {
    events(h, id)
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::EngineError { message } => Some(message),
            _ => None,
        })
        .collect()
}

async fn wait_for(h: &Harness, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    // Generous: a busy machine (parallel builds) slows every flow down.
    for _ in 0..2400 {
        let g = summary(h, id);
        if pred(&g) {
            return g;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("goal never reached the expected state: {:#?}\ntrace: {:#?}", summary(h, id), names(&events(h, id)));
}

async fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..2400 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for {what}");
}

fn queue_entry(h: &Harness, id: &str) -> Option<tower_core::view::MergeQueueEntry> {
    h.sup.merge_queue(None).unwrap().into_iter().find(|e| e.goal_id == id)
}

/// Waits until the goal's re-verification has ended: its entry is no longer retesting and it is not verifying.
async fn wait_reverified(h: &Harness, id: &str) {
    wait_until("the re-verification to end", || {
        let retesting = queue_entry(h, id).is_some_and(|e| e.status == MergeQueueStatus::Retesting);
        !retesting && summary(h, id).state != LifecycleState::Verifying
    })
    .await;
}

/// A goal run to review by the engine, accepted (sealed into your repository) and put in the merge queue.
async fn accepted_and_queued(h: &Harness, contract: Contract) -> String {
    let id = create(h, contract).await;
    let g = wait_for(h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", names(&events(h, &id)));
    h.sup.accept(&id).await.unwrap();
    wait_for(h, &id, |g| g.state == LifecycleState::Accepted).await;
    h.sup.enqueue_merge(&id).await.unwrap();
    assert_eq!(queue_entry(h, &id).map(|e| e.status), Some(MergeQueueStatus::Ready));
    id
}

/// The last `VerifyFinished`: (pin, passed, inputs, tree).
fn last_finished(h: &Harness, id: &str) -> (String, bool, Option<String>, Option<String>) {
    let found = events(h, id).into_iter().rev().find_map(|e| match e.event {
        EventKind::VerifyFinished { pin, passed, inputs, tree, .. } => Some((pin, passed, inputs, tree)),
        _ => None,
    });
    found.expect("a verification finished")
}

/// Git-ignored held-out tests (`holdout/a.sh`, which the "pass" engine's `done.txt` satisfies), named in the
/// project's settings.
async fn held_out_project(h: &Harness) -> ProjectView {
    std::fs::write(h.repo.join(".gitignore"), "holdout/\n").unwrap();
    git(&h.repo, &["add", ".gitignore"]);
    git(&h.repo, &["commit", "--quiet", "-m", "ignore holdout"]);
    std::fs::create_dir_all(h.repo.join("holdout")).unwrap();
    std::fs::write(h.repo.join("holdout/a.sh"), "grep -qx ok done.txt\n").unwrap();
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    let patch = tower_store::ProjectPatch { holdout_files: vec!["holdout/**".into()], ..patch_of(&p) };
    h.sup.update_project(&p.id, &patch).unwrap()
}

fn patch_of(p: &ProjectView) -> tower_store::ProjectPatch {
    tower_store::ProjectPatch {
        base_branch: p.base_branch.clone(),
        test_command: p.test_command.clone(),
        local_files: p.local_files.clone(),
        memory: p.memory.clone(),
        setup_command: p.setup_command.clone(),
        holdout_files: p.holdout_files.clone(),
    }
}

/// The marker a criterion leaves in its verification checkout once it runs (so the verification read its inputs).
const STARTED: &str = ".reverify-started";

/// Waits until a criterion of the verification under way has started: its checkout holds the marker.
async fn wait_criterion_started(h: &Harness, id: &str) {
    let dir = h.paths().verify(id);
    wait_until("a criterion of the re-verification to start", || {
        std::fs::read_dir(&dir).map(|d| d.flatten().any(|e| e.path().join(STARTED).exists())).unwrap_or(false)
    })
    .await;
}

// ---- 1. Accepted work verified again, against the verification inputs (WP8) and the verified tree (WP7) ----------

/// Honest control: nothing changed since you accepted (the snapshot, the contract, the setup, the held-out tests).
/// "Verify again" carries the acceptance (Accepted, entry Ready); the pass ran with the same inputs as the one you
/// accepted on, the goal is verified now for the accepted pin, and what will be merged (the sealed branch) holds
/// exactly the tree the re-verification ran.
#[tokio::test(flavor = "multi_thread")]
async fn accepted_work_verified_again_with_the_same_inputs_carries_and_merges_the_tree_it_ran() {
    let h = harness("pass").await;
    held_out_project(&h).await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "sh holdout/a.sh")])).await;
    let (pin, _, inputs, tree) = last_finished(&h, &id);
    let branch = summary(&h, &id).branch.expect("sealed");
    let sealed_tree = git(&h.repo, &["rev-parse", &format!("{branch}^{{tree}}")]);
    assert_eq!(tree.as_deref(), Some(sealed_tree.as_str()), "the seal holds the tree verification ran (WP7)");
    assert!(inputs.is_some(), "the accepted pass recorded its inputs (WP8)");
    let runs = summary(&h, &id).run_no;
    let started = count(&h, &id, "verify_started");

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    let status = queue_entry(&h, &id).map(|e| e.status);
    let again = last_finished(&h, &id);
    let verified = h.sup.goal(&id).unwrap().criteria[0].verified.clone();
    let branch_tree = git(&h.repo, &["rev-parse", &format!("{branch}^{{tree}}")]);
    let seals = count(&h, &id, "branch_written");
    let started_after = count(&h, &id, "verify_started");
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::Accepted, "{:#?}", names(&events(&h, &id)));
    assert_eq!(status, Some(MergeQueueStatus::Ready));
    assert_eq!(started_after, started + 1, "the criteria ran again");
    assert_eq!(again, (pin.clone(), true, inputs, Some(sealed_tree.clone())), "the same pin, inputs and tree");
    assert_eq!(g.verified_pin.as_deref(), Some(pin.as_str()), "verified now for the accepted pin");
    assert!(verified.is_some_and(|v| v.passed && !v.stale));
    assert_eq!((branch_tree, seals), (sealed_tree, 1), "the branch to merge is the one sealed, unmoved");
    assert_eq!(g.run_no, runs, "no run");
    assert!(errors(&h, &id).is_empty(), "{:?}", errors(&h, &id));
}

/// The held-out tests were edited after you accepted, so that the accepted snapshot fails them. "Verify again" runs
/// with the held-out tests as they are now (not the inputs of the pass you accepted on): the goal is paused for the
/// held-out failure, out of the queue, and not reworked on Tower's own.
#[tokio::test(flavor = "multi_thread")]
async fn held_out_tests_edited_after_acceptance_are_the_ones_verified_again() {
    let h = harness("pass").await;
    held_out_project(&h).await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "sh holdout/a.sh")])).await;
    let (_, _, accepted_inputs, _) = last_finished(&h, &id);
    let runs = summary(&h, &id).run_no;
    std::fs::write(h.repo.join("holdout/a.sh"), "grep -qx ok done.txt && test -f other.txt\n").unwrap();

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    let (_, passed, inputs, _) = last_finished(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(PauseReason::HeldOutFailed)),
        "{:#?}",
        names(&events(&h, &id))
    );
    assert!(!passed);
    assert!(inputs.is_some() && inputs != accepted_inputs, "it ran with the held-out tests as they are now");
    assert!(queued.is_none(), "{queued:?}");
    assert_eq!(g.run_no, runs, "no automatic rework of accepted work");
}

/// A held-out test is edited in your repository while "verify again" runs, after the verification read its inputs.
/// The pass it records is keyed with the held-out tests as they were when it began: it is not evidence for the tests
/// you have now, so it must not carry the acceptance. Like accept (F-092), Tower reads the held-out tests again before
/// it carries one; the goal goes to review, out of the queue, and accept asks for another verification.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_out_test_edited_while_accepted_work_is_verified_again_does_not_carry() {
    let h = harness("pass").await;
    held_out_project(&h).await;
    let c1 = exec("C1", &format!("touch {STARTED} && sleep 3 && test -f done.txt"));
    let id = accepted_and_queued(&h, contract(vec![c1, exec("C2", "sh holdout/a.sh")])).await;
    let _ = std::fs::remove_dir_all(h.paths().verify(&id));

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_criterion_started(&h, &id).await;
    // The case this is about: the re-verification is under way and has read its inputs.
    assert_eq!(summary(&h, &id).state, LifecycleState::Verifying);
    std::fs::write(h.repo.join("holdout/a.sh"), "# edited while it ran\ngrep -qx ok done.txt\n").unwrap();
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    let refused = h.sup.accept(&id).await;
    let seals = count(&h, &id, "branch_written");
    h.sup.shutdown().await;
    assert_eq!(
        g.state,
        LifecycleState::InReview,
        "carried on inputs that changed while it ran: {:#?}",
        names(&events(&h, &id))
    );
    assert!(queued.is_none(), "{queued:?}");
    let err = refused.expect_err("accepting what no verification of these held-out tests judged");
    assert!(err.to_string().contains("verify again"), "{err}");
    assert_eq!(seals, 1, "nothing sealed again");
}

/// A held-out test is edited in your repository while a verification runs, after it read its inputs, so that it
/// would fail, and put back before the goal is accepted. The verification runs the held-out tests it read when it
/// began: every copy it makes (the held-out step, the base run, the canary) is written from that read, never read
/// again. So the edit never runs, the pass it records is of the tests that ran, under the key of what it read, and
/// accept takes it once the file is as it was. Before, the held-out step copied the edited file in and failed while
/// the result carried the key of the content read at the start.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_out_test_edited_while_a_verification_runs_is_not_what_it_runs() {
    let h = harness("pass").await;
    held_out_project(&h).await;
    let original = std::fs::read_to_string(h.repo.join("holdout/a.sh")).unwrap();
    // The marker only on the agent's snapshot (it has done.txt): the run on the base checks first and must not count.
    let c1 = exec("C1", &format!("test -f done.txt && touch {STARTED} && sleep 3"));
    let id = create(&h, contract(vec![c1, exec("C2", "sh holdout/a.sh")])).await;

    wait_criterion_started(&h, &id).await;
    // The case this is about: the verification is under way and has read its inputs.
    assert_eq!(summary(&h, &id).state, LifecycleState::Verifying);
    std::fs::write(h.repo.join("holdout/a.sh"), "exit 1\n").unwrap();
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    std::fs::write(h.repo.join("holdout/a.sh"), &original).unwrap();

    let (_, passed, inputs, _) = last_finished(&h, &id);
    let held = h.sup.goal(&id).unwrap().criteria[1].verified.clone();
    let accepted = h.sup.accept(&id).await;
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", names(&events(&h, &id)));
    assert!(passed && inputs.is_some());
    let held = held.expect("C2 ran with the held-out tests");
    assert!(held.passed && held.held_out, "the held-out test it read at the start ran: {held:?}");
    accepted.expect("the pass is of the held-out tests you have, so accept takes it");
}

/// The project's setup command (in effect: the contract has none) changes while "verify again" runs. The pass ran
/// with the old setup; it does not carry the acceptance.
#[tokio::test(flavor = "multi_thread")]
async fn a_setup_changed_while_accepted_work_is_verified_again_does_not_carry() {
    let h = harness("pass").await;
    let p = held_out_project(&h).await;
    let c1 = exec("C1", &format!("touch {STARTED} && sleep 3 && test -f done.txt"));
    let id = accepted_and_queued(&h, contract(vec![c1])).await;
    let _ = std::fs::remove_dir_all(h.paths().verify(&id));

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_criterion_started(&h, &id).await;
    assert_eq!(summary(&h, &id).state, LifecycleState::Verifying);
    let p = h.sup.projects().unwrap().into_iter().find(|q| q.id == p.id).unwrap();
    h.sup.update_project(&p.id, &tower_store::ProjectPatch { setup_command: "true".into(), ..patch_of(&p) }).unwrap();
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(
        g.state,
        LifecycleState::InReview,
        "carried on a setup that changed while it ran: {:#?}",
        names(&events(&h, &id))
    );
    assert!(queued.is_none(), "{queued:?}");
}

// ---- 2. Pause, abandon or quit during the queue's re-verification (WP9 × WP6b) ----------------------------------

/// "Verify again" on a queued goal whose one criterion takes a few seconds: returns once the goal is being verified
/// and nothing of it has finished yet, with the events up to then.
async fn reverifying(h: &Harness, id: &str) -> Vec<TraceEntry> {
    let finished = count(h, id, "verify_finished");
    h.sup.reverify_merge_queue_entry(id).await.unwrap();
    wait_for(h, id, |g| g.state == LifecycleState::Verifying).await;
    let before = events(h, id);
    assert_eq!(
        before.iter().filter(|e| e.event.name() == "verify_finished").count(),
        finished,
        "the re-verification was still running"
    );
    before
}

/// Nothing verifies a goal once it is stopped: the events after the stop, once the cut-off verification has wound down
/// and its criterion (5 s) could have ended twice over.
async fn after_the_stop(h: &Harness, id: &str, from: usize) -> Vec<TraceEntry> {
    tokio::time::sleep(Duration::from_secs(10)).await;
    since(h, id, from)
}

fn verdicts(trace: &[TraceEntry]) -> Vec<&'static str> {
    names(trace)
        .into_iter()
        .filter(|n| matches!(*n, "verify_started" | "verify_finished" | "criterion_result" | "run_started"))
        .collect()
}

/// A pause while the merge queue verifies accepted work again: nothing verifies the goal after it, the entry does not
/// stay retesting (the goal left acceptance, so it leaves the queue), and no run starts. "Verify again" from the pause
/// then judges it as accepted work (ADR-245): passing on what you accepted, it comes back accepted, not queued (you add
/// it again), and still no agent ran.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_during_the_queues_re_verification_stops_it_and_verify_again_brings_it_back() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "sleep 5; test -f done.txt")])).await;
    let runs = summary(&h, &id).run_no;
    let before = reverifying(&h, &id).await;

    h.sup.pause(&id).await.unwrap();
    wait_until("the entry to leave retesting", || {
        queue_entry(&h, &id).is_none_or(|e| e.status != MergeQueueStatus::Retesting)
    })
    .await;
    let later = after_the_stop(&h, &id, before.len()).await;
    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::Human)), "{:#?}", names(&later));
    assert!(verdicts(&later).is_empty(), "nothing verified it after the pause: {:#?}", names(&later));
    assert!(queued.is_none(), "{queued:?}");
    assert_eq!(g.run_no, runs);

    let finished = count(&h, &id, "verify_finished");
    h.sup.retry_verify(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.state != LifecycleState::Verifying && count(&h, &id, "verify_finished") > finished)
        .await;
    let queued = queue_entry(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::Accepted, "{:#?}", names(&events(&h, &id)));
    assert!(queued.is_none(), "added again by you, not by Tower: {queued:?}");
    assert_eq!(g.run_no, runs, "no agent ran");
    assert!(errors(&h, &id).is_empty(), "{:?}", errors(&h, &id));
}

/// A pause during the queue's re-verification, then "continue": the work goes back to the agent (ADR-245: a resume is
/// you handing it back, purpose `resume`, never an automatic rework), out of the queue; what it hands in is verified as
/// any goal's and reaches review.
#[tokio::test(flavor = "multi_thread")]
async fn a_resume_after_a_pause_during_re_verification_hands_the_work_back() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "sleep 5; test -f done.txt")])).await;
    let runs = summary(&h, &id).run_no;
    let before = reverifying(&h, &id).await;
    h.sup.pause(&id).await.unwrap();
    let later = after_the_stop(&h, &id, before.len()).await;
    assert!(verdicts(&later).is_empty(), "{:#?}", names(&later));

    h.sup.resume(&id).await.unwrap();
    let g =
        wait_for(&h, &id, |g| g.run_no > runs && matches!(g.state, LifecycleState::InReview | LifecycleState::Paused))
            .await;
    let purposes: Vec<String> = since(&h, &id, before.len())
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::RunStarted { purpose, .. } => Some(purpose),
            _ => None,
        })
        .collect();
    let queued = queue_entry(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(purposes, ["resume"], "one run, the one you asked for");
    assert_eq!((g.state, g.run_no), (LifecycleState::InReview, runs + 1), "{:#?}", names(&events(&h, &id)));
    assert!(queued.is_none(), "{queued:?}");
}

/// Abandoning during the queue's re-verification: nothing verifies the goal after it, it leaves the queue, no run.
#[tokio::test(flavor = "multi_thread")]
async fn abandoning_during_the_queues_re_verification_stops_it_and_leaves_the_queue() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "sleep 5; test -f done.txt")])).await;
    let before = reverifying(&h, &id).await;

    h.sup.abandon(&id).await.unwrap();
    let later = after_the_stop(&h, &id, before.len()).await;
    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::Abandoned);
    assert!(verdicts(&later).is_empty(), "{:#?}", names(&later));
    assert!(queued.is_none(), "{queued:?}");
}

/// Tower quits during the queue's re-verification of unchanged accepted work. The next start verifies it again, still
/// as accepted work: it comes back accepted and ready to merge, with no run and no error.
#[tokio::test(flavor = "multi_thread")]
async fn a_quit_during_the_queues_re_verification_settles_it_at_the_next_start() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "sleep 5; test -f done.txt")])).await;
    let runs = summary(&h, &id).run_no;
    let before = reverifying(&h, &id).await;

    let h = restart(h).await;
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    let status = queue_entry(&h, &id).map(|e| e.status);
    let later = since(&h, &id, before.len());
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::Accepted, "{:#?}", names(&later));
    assert_eq!(status, Some(MergeQueueStatus::Ready));
    assert!(names(&later).contains(&"verify_finished"), "verified again after the restart: {:#?}", names(&later));
    assert_eq!(g.run_no, runs);
    assert!(errors(&h, &id).is_empty(), "{:?}", errors(&h, &id));
}

/// A pause during the queue's re-verification, then a quit and a restart: the goal stays paused by you, nothing
/// verifies it and nothing runs after the restart, and it is not back in the queue.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_during_re_verification_holds_across_a_restart() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "sleep 5; test -f done.txt")])).await;
    let runs = summary(&h, &id).run_no;
    let before = reverifying(&h, &id).await;
    h.sup.pause(&id).await.unwrap();

    let h = restart(h).await;
    let later = after_the_stop(&h, &id, before.len()).await;
    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    h.sup.shutdown().await;
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::Human)), "{:#?}", names(&later));
    assert!(verdicts(&later).is_empty(), "{:#?}", names(&later));
    assert!(queued.is_none(), "{queued:?}");
    assert_eq!(g.run_no, runs);
}

/// A `git` first on the `PATH` Tower runs with. While `hold` is on, each listing of your repository's ignored files
/// (how Tower reads the held-out tests: `ls-files --ignored`) waits until the test lets it go, standing in for a slow
/// one (a repository with large ignored trees); let go with `fail`, it fails as git does. Every other call, and every
/// listing while `hold` is off, goes straight to the real git. A held listing gives up by itself after 60 s, and at
/// once when this is dropped (a failed test leaves no process behind).
struct SlowListing {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    path: String,
}

impl SlowListing {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let path = std::env::var("PATH").unwrap();
        let real = path.split(':').map(|d| Path::new(d).join("git")).find(|p| p.is_file()).expect("git on PATH");
        let bin = dir.join("bin");
        std::fs::create_dir(&bin).unwrap();
        let script = format!(
            r#"#!/bin/sh
d='{dir}'
case " $* " in
*" ls-files "*" --ignored "*)
  if [ -e "$d/hold" ]; then
    : > "$d/held.$$"
    i=0
    while [ ! -e "$d/go.$$" ] && [ ! -e "$d/open" ] && [ $i -lt 1200 ]; do sleep 0.05; i=$((i+1)); done
    if [ -e "$d/fail.$$" ]; then
      echo "fatal: cannot list the ignored files (test)" >&2
      : > "$d/done.$$"
      exit 128
    fi
    '{real}' "$@"
    rc=$?
    : > "$d/done.$$"
    exit $rc
  fi
  ;;
esac
exec '{real}' "$@"
"#,
            dir = dir.display(),
            real = real.display()
        );
        let git = bin.join("git");
        std::fs::write(&git, script).unwrap();
        std::fs::set_permissions(&git, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let path = format!("{}:{path}", bin.display());
        Self { _tmp: tmp, dir, path }
    }

    fn hold(&self, on: bool) {
        if on {
            std::fs::write(self.dir.join("hold"), "").unwrap();
        } else {
            let _ = std::fs::remove_file(self.dir.join("hold"));
        }
    }

    /// The listings waiting to be let go (by process id).
    fn held(&self) -> Vec<String> {
        let mut held: Vec<String> = std::fs::read_dir(&self.dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_prefix("held.").map(str::to_string))
            .filter(|pid| !self.dir.join(format!("go.{pid}")).exists())
            .collect();
        held.sort();
        held
    }

    fn release(&self, pid: &str, fail: bool) {
        if fail {
            std::fs::write(self.dir.join(format!("fail.{pid}")), "").unwrap();
        }
        std::fs::write(self.dir.join(format!("go.{pid}")), "").unwrap();
    }

    fn release_all(&self) {
        for pid in self.held() {
            self.release(&pid, false);
        }
    }

    /// The listing let go has returned (its git ended).
    fn returned(&self, pid: &str) -> bool {
        self.dir.join(format!("done.{pid}")).exists()
    }
}

impl Drop for SlowListing {
    fn drop(&mut self) {
        let _ = std::fs::write(self.dir.join("open"), "");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Lets each held listing go until the one made after this verification recorded its pass (`finished` passes before
/// it): the carry's read of the held-out tests (`verify::passed`), returned still held. Exact, because a listing is
/// held until let go: one begun before the pass was recorded keeps the verification from recording it.
async fn the_carrys_read(h: &Harness, id: &str, slow: &SlowListing, finished: usize) -> String {
    for _ in 0..2400 {
        for pid in slow.held() {
            if count(h, id, "verify_finished") > finished {
                return pid;
            }
            slow.release(&pid, false);
        }
        if count(h, id, "verify_finished") > finished && summary(h, id).state != LifecycleState::Verifying {
            panic!(
                "the verification ended with no read of the held-out tests after its pass: {:#?}",
                names(&events(h, id))
            );
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no read of the held-out tests after the pass: {:#?}", names(&events(h, id)));
}

fn states_to(trace: &[TraceEntry]) -> Vec<LifecycleState> {
    trace
        .iter()
        .filter_map(|e| match e.event {
            EventKind::StateChanged { to, .. } => Some(to),
            _ => None,
        })
        .collect()
}

/// XWP-2 review: carrying an acceptance reads the held-out tests again first (XWP2-1), which can take seconds on a
/// repository with large ignored trees. You pause in that read and click "verify again": the next verification takes
/// the goal (paused, then verifying), and the one the pause cut off must not change it when its read returns (a cut-off
/// verification gives no outcome). The verification you asked for decides alone: it carries the acceptance after its
/// own pass, with no error and no run.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_while_the_carry_reads_the_held_out_tests_leaves_the_goal_to_the_next_verification() {
    let slow = SlowListing::new();
    let h = harness_with("pass", &[("PATH", slow.path.as_str())]).await;
    held_out_project(&h).await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let runs = summary(&h, &id).run_no;
    let finished = count(&h, &id, "verify_finished");

    slow.hold(true);
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    let carry = the_carrys_read(&h, &id, &slow, finished).await;
    let from = events(&h, &id).len();
    h.sup.pause(&id).await.unwrap();
    assert_eq!(summary(&h, &id).state, LifecycleState::Paused);
    h.sup.retry_verify(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    // The cut-off verification's read returns. The one you asked for is held in its own reads, so nothing of it can
    // finish meanwhile: whatever changes the goal now is the cut-off one's.
    slow.release(&carry, false);
    wait_until("the held read to return", || slow.returned(&carry)).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let meanwhile = since(&h, &id, from);
    let state = summary(&h, &id).state;
    slow.hold(false);
    wait_until("the verification asked for after the pause to end", || {
        slow.release_all();
        summary(&h, &id).state != LifecycleState::Verifying && count(&h, &id, "verify_finished") > finished + 1
    })
    .await;
    // Not left retesting for ever: whichever way the entry settles, it settles.
    wait_until("the entry to leave retesting", || {
        queue_entry(&h, &id).is_none_or(|e| e.status != MergeQueueStatus::Retesting)
    })
    .await;

    let g = summary(&h, &id);
    let after = since(&h, &id, from);
    h.sup.shutdown().await;
    assert_eq!(
        state,
        LifecycleState::Verifying,
        "the verification the pause cut off changed the goal after the pause: {:#?}",
        names(&meanwhile)
    );
    assert_eq!(
        states_to(&meanwhile),
        [LifecycleState::Paused, LifecycleState::Verifying],
        "only the pause and the next claim"
    );
    assert_eq!(g.state, LifecycleState::Accepted, "{:#?}", names(&after));
    let last_pass = after.iter().rposition(|e| e.event.name() == "verify_finished").unwrap();
    let carried = after.iter().rposition(|e| states_to(std::slice::from_ref(e)) == [LifecycleState::Accepted]).unwrap();
    assert!(carried > last_pass, "carried by the verification asked for, after its pass: {:#?}", names(&after));
    assert_eq!(states_to(&after).iter().filter(|s| **s == LifecycleState::Accepted).count(), 1, "carried once");
    assert!(errors(&h, &id).is_empty(), "{:?}", errors(&h, &id));
    assert_eq!(g.run_no, runs, "no agent ran");
}

/// XWP-2 review: the carry's read of the held-out tests fails (git cannot list your repository's ignored files). The
/// pass cannot be judged against the tests you have now, so it does not carry: as when a verification cannot open its
/// bench, the goal is paused with the environment problem, out of the queue, the error said, and no agent runs. The
/// pass stays in the log. "Verify again" once the repository reads again brings the acceptance back.
#[tokio::test(flavor = "multi_thread")]
async fn a_carry_whose_held_out_read_fails_is_paused_with_the_environment_problem() {
    let slow = SlowListing::new();
    let h = harness_with("pass", &[("PATH", slow.path.as_str())]).await;
    held_out_project(&h).await;
    let id = accepted_and_queued(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let runs = summary(&h, &id).run_no;
    let finished = count(&h, &id, "verify_finished");

    slow.hold(true);
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    let from = events(&h, &id).len();
    let carry = the_carrys_read(&h, &id, &slow, finished).await;
    slow.release(&carry, true);
    let g = wait_for(&h, &id, |g| g.state != LifecycleState::Verifying).await;
    wait_until("the entry to leave retesting", || {
        queue_entry(&h, &id).is_none_or(|e| e.status != MergeQueueStatus::Retesting)
    })
    .await;
    let (_, passed, _, _) = last_finished(&h, &id);
    let queued = queue_entry(&h, &id);
    let failed = since(&h, &id, from);
    let errs = errors(&h, &id);
    slow.hold(false);

    // "Verify again" from that pause (only if it paused: the assertions below say what happened otherwise).
    let again = if g.state == LifecycleState::Paused {
        let finished = count(&h, &id, "verify_finished");
        h.sup.retry_verify(&id).await.unwrap();
        Some(
            wait_for(&h, &id, |g| g.state != LifecycleState::Verifying && count(&h, &id, "verify_finished") > finished)
                .await,
        )
    } else {
        None
    };
    h.sup.shutdown().await;
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(PauseReason::VerifyEnvError)),
        "{:#?}",
        names(&failed)
    );
    assert!(!states_to(&failed).contains(&LifecycleState::Accepted), "not carried: {:#?}", names(&failed));
    assert!(passed, "the pass stays in the log");
    assert!(queued.is_none(), "{queued:?}");
    assert!(errs.iter().any(|e| e.contains("cannot list the ignored files")), "{errs:?}");
    assert_eq!(g.run_no, runs, "no automatic rework of accepted work");
    let again = again.unwrap();
    assert_eq!(again.state, LifecycleState::Accepted, "{:#?}", names(&events(&h, &id)));
    assert_eq!(again.run_no, runs);
}

// ---- 3. A pause while a hand-in finishes (WP9, F-094) against the goal's budget (WP6a) -----------------------------

/// Each run's end: (run, outcome, how long it ran, from its start event to its end event in ms, from its start event
/// to the last event its engine gave in ms).
fn run_ends(h: &Harness, id: &str) -> Vec<(u32, String, Option<u64>, i64, i64)> {
    let trace = events(h, id);
    let started_at = |n: u32| {
        trace.iter().rev().find_map(|e| match &e.event {
            EventKind::RunStarted { run_no, .. } if *run_no == n => Some(e.at),
            _ => None,
        })
    };
    // What the engine said or did: recorded while the run still ran, so before its time was taken. Tower's own entries
    // can land later (the end's snapshot is taken after the time and before the end is recorded).
    let from_engine = |e: &TraceEntry| {
        matches!(
            e.event,
            EventKind::ToolStarted { .. }
                | EventKind::ToolEnded { .. }
                | EventKind::AssistantMessage { .. }
                | EventKind::Submitted { .. }
                | EventKind::AgentBlocked { .. }
                | EventKind::Claim { .. }
                | EventKind::CostUpdated { .. }
        )
    };
    let mut ends = Vec::new();
    for (i, e) in trace.iter().enumerate() {
        let EventKind::RunEnded { run_no, outcome, ran_ms, .. } = &e.event else { continue };
        let started = started_at(*run_no).unwrap_or(e.at);
        let engine = trace[..i].iter().rev().find(|x| x.at >= started && from_engine(x)).map_or(started, |x| x.at);
        ends.push((*run_no, outcome.clone(), *ran_ms, e.at - started, engine - started));
    }
    ends
}

/// Waits for whatever a hand-in's end still does after the stop returned (on a regression: a second run end, an
/// error), then a moment more.
async fn quiet(h: &Harness, id: &str) {
    for _ in 0..80 {
        if !errors(h, id).is_empty() || run_ends(h, id).len() > 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
}

/// The agent has handed in (mode settled) and its engine is still shutting down (3 s): the run's end is not recorded
/// yet. Returns the events up to then.
async fn handing_in(h: &Harness, id: &str) -> Vec<TraceEntry> {
    wait_for(h, id, |g| g.mode == Mode::Settled).await;
    let before = events(h, id);
    assert!(!names(&before).contains(&"run_ended"), "the hand-in was still finishing: {:#?}", names(&before));
    before
}

/// The stop landed while the engine was still shutting down: it returned only once the hand-in's end was recorded
/// (F-094), a good second later.
fn waited_for_the_hand_in(h: &Harness, id: &str, stopped: std::time::Instant) {
    let waited = stopped.elapsed();
    assert!(waited >= Duration::from_secs(1), "the stop came after the hand-in had finished ({waited:?})");
    assert!(names(&events(h, id)).contains(&"run_ended"), "{:#?}", names(&events(h, id)));
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// What the goal's wall clock holds (not on the summary), read once Tower has quit.
fn wall_ms(h: &Harness, id: &str) -> u64 {
    tower_store::Store::open(&h.db()).unwrap().goal(id).unwrap().wall_ms
}

/// How long the engines of these tests take to exit once Tower stops them after a hand-in: `submit_linger` and
/// `blocked_linger` in fake_pi.py, `FAKE_ACP_LINGER=3` in fake_acp.py.
const LINGER_MS: i64 = 3_000;

/// Each run's time counts once on the goal: one end per run, each with its own time (from its start to its end, not
/// the pause or the time between runs), and the goal's wall clock is their sum. A run's time runs until its engine
/// exited, at least `LINGER_MS` after the engine's last event, and is taken before Tower snapshots what the run left
/// and records its end (that snapshot alone took up to 3 s under load), so it lies between those two.
fn assert_counted_once(ends: &[(u32, String, Option<u64>, i64, i64)], wall: u64, runs: u32) {
    let numbers: Vec<u32> = ends.iter().map(|e| e.0).collect();
    assert_eq!(numbers, (1..=runs).collect::<Vec<_>>(), "one end per run: {ends:?}");
    let mut sum = 0;
    for (n, _, ran, span, engine) in ends {
        let ran = ran.unwrap_or_else(|| panic!("run {n} ended without its time: {ends:?}"));
        assert!(
            engine + LINGER_MS - 250 <= ran as i64 && (ran as i64) < span + 2_000,
            "run {n} counts its own time ({ran} ms; its engine's last event at {engine} ms, its end at {span} ms)"
        );
        sum += ran;
    }
    assert_eq!(wall, sum, "the goal's wall clock is its runs' time, each once: {ends:?}");
}

/// The F-094 window against the budget, one engine: you pause while the hand-in finishes, then continue (which
/// verifies the hand-in, no run), then ask for changes (the next run, handed in without a pause). The first run's
/// spend and time count once, across the pause, the resume and the next run's end; the next run adds its own.
async fn a_paused_hand_in_counts_once(h: Harness, per_run: f64) {
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    handing_in(&h, &id).await;
    let stopped = std::time::Instant::now();
    h.sup.pause(&id).await.unwrap();
    waited_for_the_hand_in(&h, &id, stopped);
    quiet(&h, &id).await;
    let g = summary(&h, &id);
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(PauseReason::Human)),
        "{:#?}",
        names(&events(&h, &id))
    );
    assert_eq!(run_ends(&h, &id).iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(1, "submitted")]);
    assert!(close(g.cost_usd, per_run), "run 1, once: {g:#?}");

    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| {
        matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)
            && g.pause_reason != Some(PauseReason::Human)
    })
    .await;
    assert_eq!(
        (g.state, g.run_no),
        (LifecycleState::InReview, 1),
        "the hand-in was verified: {:#?}",
        names(&events(&h, &id))
    );
    assert!(close(g.cost_usd, per_run), "a resume that verifies spends nothing: {g:#?}");

    h.sup.request_changes(&id, "One more pass", Vec::new()).await.unwrap();
    let g =
        wait_for(&h, &id, |g| g.run_no == 2 && matches!(g.state, LifecycleState::InReview | LifecycleState::Paused))
            .await;
    let ends = run_ends(&h, &id);
    let errors = errors(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", names(&events(&h, &id)));
    assert!(close(g.cost_usd, 2.0 * per_run), "both runs, each once: {g:#?}");
    assert_eq!(g.cost_unmeasured, None, "every run was priced: {g:#?}");
    assert_counted_once(&ends, wall_ms(&h, &id), 2);
    assert!(errors.is_empty(), "{errors:?}");
}

/// Pi, whose cost is its session's (a resumed session counts what earlier runs spent).
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_while_a_pi_hand_in_finishes_counts_the_run_once_on_the_goals_budget() {
    let h = harness_with("submit_linger", &[("PI_FAKE_SESSION_COST", "1")]).await;
    a_paused_hand_in_counts_once(h, 0.01).await;
}

/// ACP, through the real bridge: each bridge process counts from zero; the agent takes 3 s to exit once told to.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_while_an_acp_hand_in_finishes_counts_the_run_once_on_the_goals_budget() {
    let h = harness("pass").await;
    if !use_acp(&h, "FAKE_ACP_MODE=normal FAKE_ACP_COST=0.25 FAKE_ACP_LINGER=3") {
        return;
    }
    a_paused_hand_in_counts_once(h, 0.25).await;
}

/// The hand-in reaches Tower before the end of the prompt it was made in, however late the bridge reads it. Tower's
/// MCP server tells the bridge of each call on a socket of its own, beside the agent's output; on a busy machine the
/// bridge read the hand-in after the prompt had ended, Tower saw the agent stop without handing in and reminded it,
/// and the agent worked and was priced again (the run above, under load: run 1 at twice its spend). Here the scripted
/// agent passes the server's messages on 0.5 s late: the run is handed in once, never reminded, and counts its one
/// prompt once.
#[tokio::test(flavor = "multi_thread")]
async fn an_acp_hand_in_the_bridge_reads_late_is_not_reminded_and_counts_once() {
    let h = harness("pass").await;
    if !use_acp(&h, "FAKE_ACP_MODE=normal FAKE_ACP_COST=0.25 FAKE_ACP_SLOW_SOCKET=0.5") {
        return;
    }
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let trace = events(&h, &id);
    h.sup.shutdown().await;
    let prompts: Vec<&str> = trace
        .iter()
        .filter_map(|e| match &e.event {
            EventKind::Injected { channel, text, .. } if channel == "prompt" => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(prompts.len(), 1, "the brief alone, no reminder: {prompts:#?}");
    assert_eq!((g.state, g.run_no), (LifecycleState::InReview, 1), "{:#?}", names(&trace));
    let handed_in = names(&trace).into_iter().filter(|n| *n == "submitted").count();
    assert_eq!(handed_in, 1, "{:#?}", names(&trace));
    assert!(close(g.cost_usd, 0.25), "one prompt, counted once: {g:#?}");
    assert_eq!(g.cost_unmeasured, None, "{g:#?}");
}

/// The same window after a blocked report: its card stands (WP9), the run counts once, and the run you start from the
/// card adds its own spend and time.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_while_a_blocked_report_finishes_counts_the_run_once() {
    let h = harness_with("blocked_linger", &[("PI_FAKE_SESSION_COST", "1")]).await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    handing_in(&h, &id).await;
    let stopped = std::time::Instant::now();
    h.sup.pause(&id).await.unwrap();
    waited_for_the_hand_in(&h, &id, stopped);
    quiet(&h, &id).await;
    let g = summary(&h, &id);
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::AgentReportedBlocked)));
    assert_eq!(run_ends(&h, &id).iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(1, "blocked")]);
    assert!(close(g.cost_usd, 0.01), "{g:#?}");

    h.sup.resume(&id).await.unwrap();
    let g =
        wait_for(&h, &id, |g| g.run_no == 2 && g.state == LifecycleState::Paused && run_ends(&h, &id).len() == 2).await;
    let ends = run_ends(&h, &id);
    let errors = errors(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(g.pause_reason, Some(PauseReason::AgentReportedBlocked), "{:#?}", names(&events(&h, &id)));
    assert!(close(g.cost_usd, 0.02), "both runs, each once: {g:#?}");
    assert_counted_once(&ends, wall_ms(&h, &id), 2);
    assert!(errors.is_empty(), "{errors:?}");
}

/// Abandoning while a hand-in finishes: the run counts once, and nothing verifies the abandoned goal.
#[tokio::test(flavor = "multi_thread")]
async fn abandoning_while_a_hand_in_finishes_counts_the_run_once() {
    let h = harness_with("submit_linger", &[("PI_FAKE_SESSION_COST", "1")]).await;
    let id = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    handing_in(&h, &id).await;
    let stopped = std::time::Instant::now();
    h.sup.abandon(&id).await.unwrap();
    waited_for_the_hand_in(&h, &id, stopped);
    quiet(&h, &id).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let g = summary(&h, &id);
    let ends = run_ends(&h, &id);
    let finished = count(&h, &id, "verify_finished");
    let errors = errors(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::Abandoned);
    assert_eq!(ends.iter().map(|e| (e.0, e.1.as_str())).collect::<Vec<_>>(), [(1, "submitted")]);
    assert!(close(g.cost_usd, 0.01), "{g:#?}");
    assert_counted_once(&ends, wall_ms(&h, &id), 1);
    assert_eq!(finished, 0, "nothing verified the abandoned goal");
    assert!(errors.is_empty(), "{errors:?}");
}

// ---- 4. Half-prepared workspace recovery (WP9) under the confinement of Tower's git (WP7) -------------------------

async fn create_draft(h: &Harness, contract: Contract) -> String {
    let p = project(h).await;
    h.sup
        .create_goal(NewGoalInput { project_id: p.id, title: "Create a file".into(), contract, ratify: false })
        .await
        .unwrap()
        .id
}

/// Files of yours outside Tower's folders: `file.txt`, `hard.txt` and `folder/inner.txt` in `root/outside`.
fn outside(h: &Harness) -> PathBuf {
    let dir = h.root.join("outside");
    std::fs::create_dir_all(dir.join("folder")).unwrap();
    std::fs::write(dir.join("file.txt"), "mine\n").unwrap();
    std::fs::write(dir.join("hard.txt"), "mine too\n").unwrap();
    std::fs::write(dir.join("folder/inner.txt"), "inside\n").unwrap();
    dir
}

/// Everything under `dir` as it is: each path with its kind, content (files and links), inode, link count and
/// modification time.
fn survey(dir: &Path) -> Vec<String> {
    use std::os::unix::fs::MetadataExt;
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            let what = if m.file_type().is_symlink() {
                format!("link {:?}", std::fs::read_link(&p).unwrap())
            } else if m.is_dir() {
                stack.push(p.clone());
                "dir".to_string()
            } else if m.file_type().is_file() {
                format!("file {:?}", std::fs::read(&p).unwrap())
            } else {
                "other".to_string()
            };
            out.push(format!(
                "{} {what} ino={} nlink={} mtime={}.{}",
                p.display(),
                m.ino(),
                m.nlink(),
                m.mtime(),
                m.mtime_nsec()
            ));
        }
    }
    out.sort();
    out
}

/// What a preparation Tower did not finish left for `id`, with links out of it to the files of yours in `out`: at the
/// workspace's path (a repository begun, a half-written file, a symbolic link to a file and one to a folder, a hard
/// link, a link inside `.git`), and beside it, as a killed Tower's unfinished build (another process's), and one in
/// the place of such a build that is itself a link to a folder of yours.
fn plant_half_prepared(h: &Harness, id: &str, out: &Path) {
    use std::os::unix::fs::symlink;
    let ws = h.paths().workspace(id);
    std::fs::create_dir_all(&ws).unwrap();
    git(&ws, &["init", "--quiet"]);
    std::fs::write(ws.join("half-written"), "x").unwrap();
    symlink(out.join("file.txt"), ws.join("link-to-file")).unwrap();
    symlink(out.join("folder"), ws.join("link-to-folder")).unwrap();
    std::fs::hard_link(out.join("hard.txt"), ws.join("hard-link")).unwrap();
    symlink(out.join("file.txt"), ws.join(".git/description-link")).unwrap();
    let beside = ws.parent().unwrap().join(format!(".{id}.preparing-1-1"));
    std::fs::create_dir_all(&beside).unwrap();
    symlink(out.join("folder"), beside.join("link-to-folder")).unwrap();
    std::fs::hard_link(out.join("hard.txt"), beside.join("hard-link")).unwrap();
    symlink(out.join("folder"), ws.parent().unwrap().join(format!(".{id}.preparing-2-2"))).unwrap();
}

async fn settled(h: &Harness, id: &str) -> GoalSummary {
    wait_for(h, id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await
}

/// Honest control and the recovery's reach: a preparation cut short left links to files of yours. The next start
/// clears what it left and prepares the workspace again, and the goal runs to review; nothing the links point at was
/// deleted, written or moved (the hard-linked file is back to one link, as before the plant).
#[tokio::test(flavor = "multi_thread")]
async fn a_half_prepared_workspace_with_links_out_is_cleared_without_touching_what_they_point_at() {
    let h = harness("pass").await;
    let out = outside(&h);
    let before = survey(&out);
    let id = create_draft(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    plant_half_prepared(&h, &id, &out);

    h.sup.ratify(&id).await.unwrap();
    let g = settled(&h, &id).await;

    let ws = h.paths().workspace(&id);
    let prepared = count(&h, &id, "workspace_prepared");
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", names(&events(&h, &id)));
    assert_eq!(survey(&out), before, "what the links pointed at is as it was");
    for gone in ["half-written", "link-to-file", "link-to-folder", "hard-link", ".git/description-link"] {
        assert!(std::fs::symlink_metadata(ws.join(gone)).is_err(), "{gone} is still in the workspace");
    }
    assert!(!ws.parent().unwrap().join(format!(".{id}.preparing-1-1")).exists(), "the killed build was cleared");
    let beside_link = ws.parent().unwrap().join(format!(".{id}.preparing-2-2"));
    assert!(std::fs::symlink_metadata(beside_link).is_err(), "the link in a build's place was removed, not followed");
    assert_eq!(prepared, 1);
}

/// The workspace prepared again is confined as any (ADR-244): the agent, in its sandbox, links the reflog Tower's git
/// appends to at a file of yours; pinning fails rather than write there, and the goal is paused with the reason. The
/// files the half-prepared workspace linked to are untouched too.
#[tokio::test(flavor = "multi_thread")]
async fn towers_git_in_a_re_prepared_workspace_still_refuses_writes_through_links() {
    if !tower_supervisor::sandbox::available() {
        return;
    }
    let h = harness("plant_reflog").await;
    let victim = h.root.join("home/victim");
    std::fs::write(&victim, "mine\n").unwrap();
    let out = outside(&h);
    let before = survey(&out);
    let id = create_draft(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    plant_half_prepared(&h, &id, &out);

    h.sup.ratify(&id).await.unwrap();
    let g = settled(&h, &id).await;

    let ws = h.paths().workspace(&id);
    let card = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused);
    h.sup.shutdown().await;
    assert_eq!(std::fs::read_to_string(ws.join("planted.txt")).unwrap(), "yes\n", "the agent's sandbox let it plant");
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "mine\n", "Tower's git wrote through the agent's link");
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::VerifyEnvError)));
    assert_eq!(g.verified_pin, None);
    assert!(card.expect("a card says why").body.contains("logs/refs/tower/pin"));
    assert_eq!(survey(&out), before);
}

/// A link where the workspace should be, to a folder of yours: never cleared, never prepared into, never followed.
/// The start is refused and the goal paused with a card; the folder is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_in_place_of_the_workspace_is_never_followed() {
    let h = harness("pass").await;
    let out = outside(&h);
    let before = survey(&out);
    let id = create_draft(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let ws = h.paths().workspace(&id);
    std::fs::create_dir_all(ws.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(out.join("folder"), &ws).unwrap();

    h.sup.ratify(&id).await.unwrap();
    let g = settled(&h, &id).await;

    let prepared = count(&h, &id, "workspace_prepared");
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::Paused, "{:#?}", names(&events(&h, &id)));
    assert_eq!(prepared, 0);
    assert_eq!(std::fs::read_link(&ws).unwrap(), out.join("folder"), "the link is left as it was");
    assert_eq!(survey(&out), before, "nothing was written into or removed from the folder it points at");
}

/// Whether some process holds `fifo` open for reading now (a write end opens at once only then).
fn read_end_open(fifo: &Path) -> bool {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).custom_flags(nix::libc::O_NONBLOCK).open(fifo).is_ok()
}

/// The check that decides whether a half-prepared workspace may be cleared reads Tower's refs from the files, not
/// through git (WP9). A link there, to a file outside the workspace, is not read through: here it points at a FIFO of
/// yours, which a read through the link would open (and block on until a writer comes). It counts as holding Tower's
/// refs (fail closed: the workspace is not cleared, the goal is paused with its card), and nothing outside changes.
#[tokio::test(flavor = "multi_thread")]
async fn clearing_a_half_prepared_workspace_never_reads_through_a_link_in_its_git_folder() {
    let h = harness("pass").await;
    let out = outside(&h);
    let fifo = out.join("fifo");
    let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success());
    let id = create_draft(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    plant_half_prepared(&h, &id, &out);
    let ws = h.paths().workspace(&id);
    std::os::unix::fs::symlink(&fifo, ws.join(".git/packed-refs")).unwrap();
    // Taken after the plant: what is left in place keeps its hard links, so the link counts are the planted ones.
    let before = survey(&out);

    h.sup.ratify(&id).await.unwrap();
    // Watch for a reader on the FIFO until the goal settles; one found is let go (its read ends), so the flow goes on.
    let mut read_through = false;
    for _ in 0..2400 {
        if read_end_open(&fifo) {
            read_through = true;
        }
        if matches!(summary(&h, &id).state, LifecycleState::InReview | LifecycleState::Paused) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let g = settled(&h, &id).await;
    h.sup.shutdown().await;
    assert!(
        !read_through,
        "the clearing read a file outside the workspace through a link: {:#?}",
        names(&events(&h, &id))
    );
    assert_eq!(g.state, LifecycleState::Paused, "not cleared: {:#?}", names(&events(&h, &id)));
    assert!(std::fs::symlink_metadata(ws.join("hard-link")).is_ok(), "the workspace was left as it was");
    assert_eq!(survey(&out), before);
}

// ---- 5. A database from before the second batch (WP6b × WP6a × WP8) -----------------------------------------------

fn sqlite(db: &Path, sql: &str) -> String {
    let out = Command::new("sqlite3").arg(db).arg(sql).output().unwrap();
    assert!(out.status.success(), "sqlite3 {sql}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Cuts a database this Tower wrote back to schema 26, as the Tower before the second batch would have left it: the
/// columns migrations 27 (WP6a) and 28 (WP8) add are dropped, and the event fields the second batch added (a run's
/// time, the unmeasured mark, a verification's tree and inputs) are taken out of the log. Written by hand on purpose:
/// it stands in for the older Tower, which this test cannot run.
fn back_to_schema_26(db: &Path) {
    sqlite(
        db,
        "ALTER TABLE goals DROP COLUMN wall_ms;
         ALTER TABLE goals DROP COLUMN cost_unmeasured;
         ALTER TABLE goals DROP COLUMN verified_inputs;
         ALTER TABLE criterion_results DROP COLUMN inputs;
         ALTER TABLE projects DROP COLUMN held_out_digest;
         UPDATE events SET payload = json_remove(payload, '$.inputs', '$.tree', '$.ran_ms', '$.unmeasured')
          WHERE kind IN ('verify_finished', 'criterion_result', 'run_ended', 'cost_updated');
         PRAGMA user_version = 26;",
    );
}

fn tower_branches(h: &Harness) -> usize {
    git(&h.repo, &["branch", "--list", "tower/*"]).lines().count()
}

/// The upgrade: a database at schema 26 holding a goal verified and in review, and one accepted and queued. This Tower
/// opens it with a copy taken first (WP6b), migrates it through 27 and 28, and the goals behave as ADR-242's amendment
/// (WP8) says: the one in review counts as verified for no inputs, so accept asks for another verification, which then
/// seals it; the accepted one keeps its record and its place in the queue, and "verify again" carries its acceptance
/// with the inputs this Tower keys.
#[tokio::test(flavor = "multi_thread")]
async fn a_database_from_before_the_second_batch_is_copied_then_migrated_and_its_goals_keep_their_meaning() {
    let h = harness("pass").await;
    let accepted = accepted_and_queued(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let in_review = create(&h, contract(vec![exec("C1", "test -f done.txt")])).await;
    let r = wait_for(&h, &in_review, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!((r.state, r.progress.verified), (LifecycleState::InReview, 1), "{r:#?}");
    let accepted_pin = summary(&h, &accepted).verified_pin.expect("verified");
    let branches = tower_branches(&h);
    let events_before = count(&h, &accepted, "verify_finished") + count(&h, &in_review, "verify_finished");
    h.sup.shutdown().await;
    let Harness { _tmp, root, repo, sup, scenario, extra } = h;
    drop(sup);
    tokio::time::sleep(Duration::from_secs(3)).await;
    let db = root.join("tower/tower.db");
    back_to_schema_26(&db);
    assert_eq!(sqlite(&db, "PRAGMA user_version;"), "26");

    let sup = start(&root, &scenario, &extra).await;
    let h = Harness { _tmp, root, repo, sup, scenario, extra };

    // A copy as it was, then the migrations.
    let copy = h.root.join("tower/db-backups/pre-migrate-v26.db");
    assert_eq!(sqlite(&copy, "PRAGMA user_version;"), "26", "the copy was taken before any migration ran");
    let copied: usize = sqlite(&copy, "SELECT COUNT(*) FROM events WHERE kind = 'verify_finished';").parse().unwrap();
    assert_eq!(copied, events_before, "with the whole log");
    assert_eq!(sqlite(&db, "PRAGMA user_version;"), "28", "migrated through 27 and 28");

    // The accepted goal keeps its record and its place.
    let a = summary(&h, &accepted);
    assert_eq!(a.state, LifecycleState::Accepted);
    assert_eq!((a.verified_pin.as_deref(), a.progress.verified), (Some(accepted_pin.as_str()), 1), "{a:#?}");
    assert_eq!(queue_entry(&h, &accepted).map(|e| e.status), Some(MergeQueueStatus::Ready));

    // The goal in review: verified for no inputs, so verified again before accept.
    let r = summary(&h, &in_review);
    assert_eq!((r.state, r.progress.verified, r.verified_pin.clone()), (LifecycleState::InReview, 0, None), "{r:#?}");
    let err = h.sup.accept(&in_review).await.expect_err("accepting what no verification of these inputs judged");
    assert!(err.to_string().contains("verify again"), "{err}");
    assert_eq!(tower_branches(&h), branches, "nothing sealed");
    h.sup.retry_verify(&in_review).await.unwrap();
    wait_for(&h, &in_review, |g| g.state == LifecycleState::InReview && g.progress.verified == 1).await;
    h.sup.accept(&in_review).await.unwrap();
    wait_for(&h, &in_review, |g| g.state == LifecycleState::Accepted).await;
    assert_eq!(tower_branches(&h), branches + 1, "sealed once verified again");

    // The accepted goal verified again: its acceptance carries, now with this Tower's inputs and tree.
    h.sup.reverify_merge_queue_entry(&accepted).await.unwrap();
    wait_reverified(&h, &accepted).await;
    let a = summary(&h, &accepted);
    let status = queue_entry(&h, &accepted).map(|e| e.status);
    let (pin, passed, inputs, tree) = last_finished(&h, &accepted);
    let errs = errors(&h, &accepted);
    h.sup.shutdown().await;
    assert_eq!(a.state, LifecycleState::Accepted, "{:#?}", names(&events(&h, &accepted)));
    assert_eq!(status, Some(MergeQueueStatus::Ready));
    assert_eq!((pin.as_str(), passed), (accepted_pin.as_str(), true));
    assert!(inputs.is_some() && tree.is_some(), "keyed and tree recorded by this Tower");
    assert!(errs.is_empty(), "{errs:?}");
}
