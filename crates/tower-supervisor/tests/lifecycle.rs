//! A goal's run lifecycle under interruption and races (WP9): a workspace
//! preparation cut short, an engine that is not there, a preflight cut short
//! by a pause, a pause while a hand-in finishes, and "resume" racing "verify
//! again". Scripted engines and real git, as in `flow.rs`.

mod common;
#[path = "common/goals.rs"]
mod goals;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{EnvIssueKind, GoalSummary, InboxKind, Settings};
use tower_core::{EventKind, Lang, LifecycleState, Mode, PauseReason};
use tower_supervisor::{NewGoalInput, NullSink, Paths, Supervisor};

use common::{git, new_repo, start, temp_root};

struct Harness {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    repo: PathBuf,
    sup: Supervisor,
}

impl Harness {
    fn paths(&self) -> Paths {
        Paths::new(self.root.join("tower"))
    }
}

async fn harness(scenario: &str) -> Harness {
    harness_with(scenario, &[]).await
}

/// `extra`: more variables for the shell environment Tower reads.
async fn harness_with(scenario: &str, extra: &[(&str, String)]) -> Harness {
    let (tmp, root) = temp_root();
    let repo = new_repo(&root, &[]);
    let mut env = vec![("PI_FAKE_SCENARIO", scenario)];
    env.extend(extra.iter().map(|(k, v)| (*k, v.as_str())));
    let sup = start(&root, "fake_pi.py", &env, Arc::new(NullSink)).await;
    Harness { _tmp: tmp, root, repo, sup }
}

fn contract_with(command: &str) -> Contract {
    let mut c = Contract::quick("创建 done.txt", None, Lang::En);
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "done.txt 存在".into(),
        kind: CriterionKind::Exec { command: command.into(), timeout_secs: 60 },
    }];
    c
}

async fn project(h: &Harness) -> String {
    match h.sup.projects().unwrap().into_iter().next() {
        Some(p) => p.id,
        None => h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap().id,
    }
}

async fn create(h: &Harness, contract: Contract, ratify: bool) -> String {
    let project_id = project(h).await;
    h.sup.create_goal(NewGoalInput { project_id, title: "创建文件".into(), contract, ratify }).await.unwrap().id
}

fn summary(h: &Harness, id: &str) -> GoalSummary {
    goals::summary(&h.sup, id)
}

fn events(h: &Harness, id: &str) -> Vec<tower_core::view::TraceEntry> {
    let mut t = h.sup.trace(id, None, 500).unwrap();
    t.reverse();
    t
}

async fn wait_for(h: &Harness, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    goals::wait_for(&h.sup, id, Duration::from_secs(60), pred).await
}

async fn wait_inbox(h: &Harness, id: &str, kind: InboxKind) {
    for _ in 0..1200 {
        if h.sup.inbox().unwrap().iter().any(|i| i.goal_id == id && i.kind == kind) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no {kind:?} item for {id}; trace: {:#?}", events(h, id));
}

async fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..1200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for {what}");
}

fn has_node() -> bool {
    std::env::var("PATH").unwrap().split(':').any(|d| Path::new(d).join("node").is_file())
}

// ---- F-032: a workspace preparation cut short ------------------------------

/// F-032 (DOM-08, RT-02): Tower quit, crashed or lost the start's future
/// while it cloned a goal's workspace, so `work/<id>` exists while the goal
/// records no workspace. Every later start refused with "workspace already
/// exists" and paused the goal, so it could never start again. The leftover
/// never held the agent's work (no run starts before the workspace is
/// recorded): the next start prepares the workspace again.
#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_preparation_cut_short_does_not_stop_the_goal_for_ever() {
    let h = harness("pass").await;
    let id = create(&h, contract_with("test -f done.txt"), false).await;
    // What an interrupted clone leaves: the repository begun, nothing fetched.
    let ws = h.paths().workspace(&id);
    std::fs::create_dir_all(&ws).unwrap();
    git(&ws, &["init", "--quiet"]);
    std::fs::write(ws.join("half-written"), "x").unwrap();
    h.sup.ratify(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "trace: {:#?}", events(&h, &id));
    assert!(!ws.join("half-written").exists(), "the leftover was replaced by a full workspace");
    assert!(events(&h, &id).iter().any(|e| matches!(e.event, EventKind::WorkspacePrepared { .. })));
}

/// F-032, the other variant: the preparation finished but its record was
/// lost (the future dropped, or Tower quit, before `WorkspacePrepared`).
#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_prepared_but_never_recorded_is_prepared_again() {
    let h = harness("pass").await;
    let id = create(&h, contract_with("test -f done.txt"), false).await;
    let ws = h.paths().workspace(&id);
    std::fs::create_dir_all(ws.parent().unwrap()).unwrap();
    git(&h.root, &["clone", "--quiet", h.repo.to_str().unwrap(), ws.to_str().unwrap()]);
    h.sup.ratify(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "trace: {:#?}", events(&h, &id));
}

/// Control for F-032: a workspace the goal recorded, with the agent's work
/// in it, is never prepared again: pausing and resuming keeps it as it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_recorded_workspace_keeps_the_agents_work_across_a_pause() {
    let h = harness("hold").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &id, InboxKind::Question).await;
    let ws = PathBuf::from(h.sup.goal(&id).unwrap().workspace.unwrap());
    std::fs::write(ws.join("agent-work.txt"), "mine\n").unwrap();
    h.sup.pause(&id).await.unwrap();
    h.sup.resume(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Running && g.run_no == 2).await;
    assert_eq!(std::fs::read_to_string(ws.join("agent-work.txt")).unwrap(), "mine\n");
    let prepared = events(&h, &id).iter().filter(|e| matches!(e.event, EventKind::WorkspacePrepared { .. })).count();
    assert_eq!(prepared, 1, "prepared once");
    h.sup.abandon(&id).await.unwrap();
}

// ---- F-034: an engine that is not there --------------------------------------

/// An ACP command line that leaves a mark when Claude Code's adapter is
/// started, then runs the scripted ACP agent.
fn marked_claude_adapter(h: &Harness) -> (String, PathBuf) {
    let marker = h.root.join("claude-adapter-started");
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    (format!("touch '{}'; python3 '{}'", marker.display(), fake.display()), marker)
}

/// F-034 (ENG-12): a goal on an engine Tower does not know (a typo, or one
/// removed since) ran on Claude Code's adapter, without the tool lockout
/// Claude Code gets, while the desk showed the engine's own trust tier. Now
/// no adapter starts: the goal pauses for its environment.
#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_engine_never_starts_claude_codes_adapter() {
    if !has_node() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let h = harness("pass").await;
    let (command, marker) = marked_claude_adapter(&h);
    h.sup
        .save_settings(Settings { engine: "no-such-engine".into(), claude_acp_command: command, ..h.sup.settings() })
        .unwrap();
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert!(!marker.exists(), "Claude Code's adapter ran for engine `no-such-engine`: {:#?}", events(&h, &id));
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::PrepareFailed)));
    assert_eq!(g.run_no, 0, "no run began");
}

/// F-034, a known engine that is not installed: Codex with no `codex-acp`
/// on the PATH Tower reads (and no adapter of Tower's).
#[tokio::test(flavor = "multi_thread")]
async fn a_known_engine_that_is_not_installed_never_starts_claude_codes_adapter() {
    if !has_node() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let path: Vec<String> = std::env::var("PATH")
        .unwrap()
        .split(':')
        .filter(|d| !Path::new(d).join("codex-acp").exists())
        .map(String::from)
        .collect();
    let h = harness_with("pass", &[("PATH", path.join(":"))]).await;
    let (command, marker) = marked_claude_adapter(&h);
    h.sup.save_settings(Settings { engine: "codex".into(), claude_acp_command: command, ..h.sup.settings() }).unwrap();
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert!(!marker.exists(), "Claude Code's adapter ran for engine `codex`: {:#?}", events(&h, &id));
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::PrepareFailed)));
}

/// The environment check is about the engine goals start on by default: with Codex, a Pi that does not run blocks
/// nothing, and an absent `codex-acp` does.
#[tokio::test(flavor = "multi_thread")]
async fn the_environment_check_is_about_the_default_engine() {
    // Tower adds these to every PATH it reads.
    if ["/opt/homebrew/bin", "/usr/local/bin"].iter().any(|d| Path::new(d).join("codex-acp").exists()) {
        eprintln!("skipping: codex-acp is installed");
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let bin = tempfile::tempdir().unwrap();
    let program = |name: &str| {
        let path = bin.path().join(name);
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    program("node");
    let h = harness_with("pass", &[("PATH", format!("{}:/usr/bin:/bin", bin.path().display()))]).await;
    let blocking_on = async |engine: &str| {
        let pi_path = h.root.join("no-pi").display().to_string();
        h.sup.save_settings(Settings { engine: engine.into(), pi_path, ..h.sup.settings() }).unwrap();
        let blocking = h.sup.environment().await.unwrap().issues.into_iter().filter(|i| i.blocking);
        blocking.map(|i| (i.kind, i.text)).collect::<Vec<_>>()
    };

    let codex = blocking_on("codex").await;
    assert!(matches!(&codex[..], [(EnvIssueKind::EngineMissing, _)]), "{codex:?}");
    assert!(codex[0].1.contains("Codex CLI") && codex[0].1.contains("codex-acp"), "{codex:?}");
    program("codex-acp");
    assert_eq!(blocking_on("codex").await, [], "Codex can run");
    let pi = blocking_on("pi").await;
    assert!(matches!(&pi[..], [(EnvIssueKind::PiBroken, _)]), "{pi:?}");
}

/// Control for F-034: an installed engine still runs, on its own adapter
/// (here a `codex-acp` on the PATH that is the scripted ACP agent), and
/// never on Claude Code's.
#[tokio::test(flavor = "multi_thread")]
async fn an_installed_engine_still_runs_on_its_own_adapter() {
    if !has_node() {
        eprintln!("skipping: node is not installed");
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let bin = tempfile::tempdir().unwrap();
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    let codex = bin.path().join("codex-acp");
    std::fs::write(&codex, format!("#!/bin/sh\nexec python3 '{}'\n", fake.display())).unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap());
    let h = harness_with("pass", &[("PATH", path)]).await;
    let (command, marker) = marked_claude_adapter(&h);
    h.sup.save_settings(Settings { engine: "codex".into(), claude_acp_command: command, ..h.sup.settings() }).unwrap();
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "trace: {:#?}", events(&h, &id));
    assert!(!marker.exists(), "Codex ran on its own adapter, not Claude Code's");
}

/// F-034, an engine named otherwise than its profile ("Codex"): the desk
/// looks the trust tier up by the exact name and shows it as experimental,
/// while Tower matched the profile without case and ran Codex's adapter at
/// Codex's tier. Now such a name runs no adapter at all.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_named_otherwise_than_its_profile_runs_no_adapter() {
    if !has_node() {
        eprintln!("skipping: node is not installed");
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let bin = tempfile::tempdir().unwrap();
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    let started = bin.path().join("codex-adapter-started");
    let codex = bin.path().join("codex-acp");
    let script = format!("#!/bin/sh\ntouch '{}'\nexec python3 '{}'\n", started.display(), fake.display());
    std::fs::write(&codex, script).unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap());
    let h = harness_with("pass", &[("PATH", path)]).await;
    let (command, marker) = marked_claude_adapter(&h);
    h.sup.save_settings(Settings { engine: "Codex".into(), claude_acp_command: command, ..h.sup.settings() }).unwrap();
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert!(!started.exists(), "Codex's adapter ran for engine `Codex`: {:#?}", events(&h, &id));
    assert!(!marker.exists(), "Claude Code's adapter ran for engine `Codex`");
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::PrepareFailed)));
}

// ---- F-093: a preflight cut short by a pause ---------------------------------

/// The base-side criterion of a preflight is running (it marked its
/// checkout); returns that checkout.
async fn preflight_running(h: &Harness, id: &str) -> PathBuf {
    let dir = h.paths().verify(id);
    let mut found = None;
    wait_until("the preflight's criterion to start", || {
        found = std::fs::read_dir(&dir)
            .ok()
            .and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.join("started").exists()));
        found.is_some()
    })
    .await;
    found.unwrap()
}

fn base_results(h: &Harness, id: &str) -> Vec<(bool, Option<String>)> {
    events(h, id)
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::BaselineResult { passed, error, .. } => Some((passed, error)),
            _ => None,
        })
        .collect()
}

/// F-093: pausing while the first run's preflight ran a criterion on your
/// code stopped that command, and the stopped command was recorded as "could
/// not run on the base" (no exit code, no output). That fact outlived the
/// run, and when it landed after the next run's own result it paused the
/// goal with "they cannot run there". A cut-short preflight records
/// nothing; the next one records what really happens.
#[tokio::test(flavor = "multi_thread")]
async fn a_preflight_cut_short_by_a_pause_records_nothing_about_your_code() {
    let h = harness("hold").await;
    // `.hold` (yours, ignored, copied in as a local file) holds the
    // criterion on your code until the test lets it go.
    std::fs::write(h.repo.join(".gitignore"), ".hold\n").unwrap();
    git(&h.repo, &["add", ".gitignore"]);
    git(&h.repo, &["commit", "--quiet", "-m", "ignore hold"]);
    std::fs::write(h.repo.join(".hold"), "1\n").unwrap();
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    h.sup
        .update_project(
            &p.id,
            &tower_store::ProjectPatch {
                base_branch: "main".into(),
                test_command: None,
                local_files: vec![".hold".into()],
                memory: String::new(),
                setup_command: String::new(),
                holdout_files: vec![],
            },
        )
        .unwrap();
    let command = "test -f done.txt || { if test -f .hold; then touch started; sleep 30; fi; exit 1; }";
    let id = create(&h, contract_with(command), true).await;
    let checkout = preflight_running(&h, &id).await;
    h.sup.pause(&id).await.unwrap();
    // The cut-short preflight is over once its checkout is gone.
    wait_until("the cut-short preflight to end", || !checkout.exists()).await;
    assert_eq!(base_results(&h, &id), [], "a stopped command is no fact about your code");

    // The next run's preflight runs it to its end: red on your code.
    std::fs::remove_file(h.repo.join(".hold")).unwrap();
    h.sup.resume(&id).await.unwrap();
    wait_until("the next preflight's result", || !base_results(&h, &id).is_empty()).await;
    wait_inbox(&h, &id, InboxKind::Question).await;
    let g = summary(&h, &id);
    assert_eq!(g.state, LifecycleState::Running, "trace: {:#?}", events(&h, &id));
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(d.criteria[0].passed_on_base, Some(false));
    assert_eq!(d.criteria[0].base_error, None);
    h.sup.abandon(&id).await.unwrap();
}

// ---- F-094: a pause while a hand-in finishes ---------------------------------

fn run_ends(h: &Harness, id: &str) -> Vec<(u32, String)> {
    events(h, id)
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::RunEnded { run_no, outcome, .. } => Some((run_no, outcome)),
            _ => None,
        })
        .collect()
}

/// Every error the trace records ("Tower internal error", "Verification
/// could not finish", ...).
fn errors(h: &Harness, id: &str) -> Vec<String> {
    events(h, id)
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::EngineError { message } => Some(message),
            _ => None,
        })
        .collect()
}

/// Waits for whatever a hand-in's end still does after a pause returned
/// (on the old code: a second run end, an internal error, or a verification
/// the pause did not stop), then a moment more.
async fn quiet(h: &Harness, id: &str) {
    for _ in 0..80 {
        if !errors(h, id).is_empty() || run_ends(h, id).len() > 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
}

/// F-094: the agent handed in, and Tower was shutting its engine down (up
/// to 5 s) and pinning what it left when you paused. The pause stopped the
/// run as paused, the hand-in's end then found the goal paused: "Tower
/// internal error", two ends for one run, and a submission never verified
/// (or a verification that ran on the paused goal). Now the pause waits for
/// the hand-in, then pauses the handed-in goal; resuming verifies the
/// submission instead of starting the agent again.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_while_a_hand_in_finishes_keeps_the_submission_and_resume_verifies_it() {
    let h = harness("submit_linger").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    // Settled: the agent handed in; its engine takes 3 s to exit.
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    h.sup.pause(&id).await.unwrap();
    quiet(&h, &id).await;
    let g = summary(&h, &id);
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
    assert_eq!(run_ends(&h, &id), [(1, "submitted".to_string())], "one end, the hand-in's");
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::Human)));

    h.sup.resume(&id).await.unwrap();
    // Verified (in review), the agent started again (a second run), or paused for another reason.
    let g = wait_for(&h, &id, |g| {
        g.state == LifecycleState::InReview
            || g.run_no > 1
            || (g.state == LifecycleState::Paused && g.pause_reason != Some(PauseReason::Human))
    })
    .await;
    assert_eq!(g.state, LifecycleState::InReview, "trace: {:#?}", events(&h, &id));
    assert_eq!(g.run_no, 1, "the submission was verified; the agent did not run again: {:#?}", events(&h, &id));
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
}

/// F-094, the same window after an honest "blocked" report: the pause
/// overrode the report's end, so the card that asks you about the blocker
/// was never raised. The pause now waits for the report's end.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_while_a_blocked_report_finishes_keeps_its_card() {
    let h = harness("blocked_linger").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    h.sup.pause(&id).await.unwrap();
    quiet(&h, &id).await;
    let g = summary(&h, &id);
    assert_eq!(run_ends(&h, &id), [(1, "blocked".to_string())], "trace: {:#?}", events(&h, &id));
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::AgentReportedBlocked)));
    wait_inbox(&h, &id, InboxKind::Paused).await;
}

// ---- F-055: "resume" racing "verify again" -----------------------------------

/// F-055 (RT-09): "verify again" while a resume was starting the run (the
/// goal still paused) was accepted. When the run began before the
/// verification's own step, the verification failed on it and paused the
/// goal with the agent still running: pause, the watchdog and budget caps
/// were no-ops from then on. A held ref lock makes each workspace snapshot
/// wait 10 s, so the steps land in that order every time: the resume's two
/// snapshots fail after 10 s each (both are best effort), and "verify
/// again" is asked during the second, so its own snapshot fails after the
/// run began. "Verify again" is asked once the resume's engine has started
/// (the fake engine marks each start), a second into that second wait.
#[tokio::test(flavor = "multi_thread")]
async fn verify_again_during_a_resume_never_leaves_a_paused_goal_with_a_live_agent() {
    let h = harness("hold").await;
    let starts = h.root.join("home/fake_pi_starts");
    std::fs::write(&starts, "").unwrap();
    let engine_starts = || std::fs::read_to_string(&starts).unwrap().lines().count();
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &id, InboxKind::Question).await;
    assert_eq!(engine_starts(), 1, "the fake engine marks its start");
    h.sup.pause(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Paused).await;
    let ws = PathBuf::from(h.sup.goal(&id).unwrap().workspace.unwrap());
    let lock = ws.join(".git/refs/tower/pin.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();

    let sup = &h.sup;
    let resume = async { sup.resume(&id).await };
    let again = async {
        // The resume's engine is spawned just before its start pin waits on the lock.
        wait_until("the resume's engine to start", || engine_starts() >= 2).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        sup.retry_verify(&id).await
    };
    let (resumed, verified_again) = tokio::join!(resume, again);
    // The verification asked for (if one was) fails its snapshot by now.
    tokio::time::sleep(Duration::from_secs(12)).await;
    std::fs::remove_file(&lock).unwrap();

    let g = summary(&h, &id);
    let agent_live = h.sup.human_check(&id, "C1", true).is_err();
    assert!(
        !(g.state == LifecycleState::Paused && agent_live),
        "paused with the agent still running (resume: {resumed:?}, verify again: {verified_again:?}): {:#?}",
        events(&h, &id)
    );
    assert!(resumed.is_ok(), "{resumed:?}");
    assert!(verified_again.is_err(), "verify again is refused while the run starts");
    assert_eq!((g.state, g.run_no), (LifecycleState::Running, 2));
    h.sup.abandon(&id).await.unwrap();
}

/// F-055, the other order: "verify again" before the resume claimed its
/// start (while the resume pinned your edits). The verification takes the
/// goal first; the resume then starts nothing, and no engine is spawned for
/// a run that could not begin. Here you made the criterion pass while the
/// goal was paused, so the verification sends it to review.
#[tokio::test(flavor = "multi_thread")]
async fn verify_again_before_a_resume_starts_wins_and_no_agent_starts() {
    let h = harness("hold").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &id, InboxKind::Question).await;
    h.sup.pause(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Paused).await;
    let ws = PathBuf::from(h.sup.goal(&id).unwrap().workspace.unwrap());
    std::fs::write(ws.join("done.txt"), "yours\n").unwrap();
    let lock = ws.join(".git/refs/tower/pin.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();

    let sup = &h.sup;
    let resume = async { sup.resume(&id).await };
    let again = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        sup.retry_verify(&id).await
    };
    let unlock = async {
        tokio::time::sleep(Duration::from_secs(4)).await;
        std::fs::remove_file(&lock).unwrap();
    };
    let (resumed, verified_again, ()) = tokio::join!(resume, again, unlock);
    let g = wait_for(&h, &id, |g| {
        g.state == LifecycleState::InReview
            || g.run_no > 1
            || (g.state == LifecycleState::Paused && g.pause_reason != Some(PauseReason::Human))
    })
    .await;
    assert!(resumed.is_ok(), "{resumed:?}");
    assert!(verified_again.is_ok(), "{verified_again:?}");
    assert_eq!((g.state, g.run_no), (LifecycleState::InReview, 1), "trace: {:#?}", events(&h, &id));
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
    h.sup.abandon(&id).await.unwrap();
}

// ---- Review round 1: a hand-in kept by a pause -------------------------------

/// The prompts Tower gave the agent in run `run_no`, its first message first.
fn prompts_of_run(h: &Harness, id: &str, run_no: u32) -> Vec<String> {
    let mut in_run = false;
    let mut prompts = Vec::new();
    for e in events(h, id) {
        match e.event {
            EventKind::RunStarted { run_no: n, .. } => in_run = n == run_no,
            EventKind::Injected { channel, text, .. } if in_run && channel == "prompt" => prompts.push(text),
            _ => {}
        }
    }
    prompts
}

/// The first message of the goal's run 2, once it has one.
async fn second_runs_first_message(h: &Harness, id: &str) -> String {
    wait_until("the second run's first message", || !prompts_of_run(h, id, 2).is_empty()).await;
    prompts_of_run(h, id, 2).remove(0)
}

/// Review round 1 (major): resume verified a hand-in a pause had kept, and a
/// note you wrote to the agent while it was paused never reached it. Tower
/// said "the agent gets this note when the next run starts", but a failing
/// verification's automatic rework carries no notes, and a passing one sends
/// the goal to review. A note written since the hand-in now sends the resume
/// to the agent, as before, with the note in its first message.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_written_while_a_hand_in_is_paused_reaches_the_agent() {
    let h = harness("submit_linger").await;
    let id = create(&h, contract_with("test -f never.txt"), true).await;
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    h.sup.pause(&id).await.unwrap();
    quiet(&h, &id).await;
    h.sup.steer(&id, "NOTE-XYZ also handle the empty input").await.unwrap();
    h.sup.resume(&id).await.unwrap();
    let first = second_runs_first_message(&h, &id).await;
    h.sup.abandon(&id).await.unwrap();
    assert!(first.contains("NOTE-XYZ"), "the note never reached the agent; run 2 began with:\n{first}");
}

/// The same for a note written while the hand-in finishes (its engine shutting down, the run not yet ended): the
/// engine it was sent to is going, so the next run carries it.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_written_while_a_hand_in_finishes_reaches_the_agent() {
    let h = harness("submit_linger").await;
    let id = create(&h, contract_with("test -f never.txt"), true).await;
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    // Sent to the closing engine, or refused by it: either way it is recorded for the next run.
    let _ = h.sup.steer(&id, "NOTE-LATE also handle the empty input").await;
    h.sup.pause(&id).await.unwrap();
    quiet(&h, &id).await;
    h.sup.resume(&id).await.unwrap();
    let first = second_runs_first_message(&h, &id).await;
    h.sup.abandon(&id).await.unwrap();
    assert!(first.contains("NOTE-LATE"), "the note never reached the agent; run 2 began with:\n{first}");
}

/// The agent's new dependencies need the network, which the contract keeps off, and the card offered to allow it or to
/// give the goal up. Sent back, the agent hears why, which files it is about and what you wrote; nothing is allowed.
#[tokio::test(flavor = "multi_thread")]
async fn dependencies_can_be_sent_back() {
    // Chosen with a note beside it, or the words alone: they say what to do instead.
    const NOTE: &str = "NOTE-XYZ use the standard library";
    for (answer, note) in [("Have the agent do it another way", NOTE), (NOTE, "")] {
        sent_back_dependencies(answer, note).await;
    }
}

async fn sent_back_dependencies(answer: &str, note: &str) {
    let h = harness("deps").await;
    let mut contract = contract_with("test -f done.txt");
    contract.setup = "if [ -f done.txt ]; then exit 1; fi".into();
    let id = create(&h, contract, true).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.pause_reason, Some(PauseReason::DependenciesChanged), "trace: {:#?}", events(&h, &id));
    let card = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused).unwrap();
    assert!(card.allow_text, "the card has a place to write");
    h.sup.answer_with_note(&card.id, answer, note).await.unwrap();
    let first = second_runs_first_message(&h, &id).await;
    let approved = events(&h, &id).iter().any(|e| matches!(e.event, EventKind::SetupNetworkApproved { .. }));
    h.sup.abandon(&id).await.unwrap();
    for said in ["NOTE-XYZ use the standard library", "package.json", "network"] {
        assert!(first.contains(said), "no {said} in run 2's first message:\n{first}");
    }
    assert!(!approved, "sending it back allows no install with the network");
}

/// Review round 1: the same for a file you changed while the hand-in was
/// paused. The verification judged your change with the agent's, and its
/// automatic rework asked the agent to fix code without saying which of it
/// was yours. Now the agent continues and is told which files you edited.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_you_change_while_a_hand_in_is_paused_is_named_to_the_agent() {
    let h = harness("submit_linger").await;
    let id = create(&h, contract_with("test -f never.txt"), true).await;
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    h.sup.pause(&id).await.unwrap();
    quiet(&h, &id).await;
    let ws = PathBuf::from(h.sup.goal(&id).unwrap().workspace.unwrap());
    std::fs::write(ws.join("yours.txt"), "the human's\n").unwrap();
    h.sup.resume(&id).await.unwrap();
    let first = second_runs_first_message(&h, &id).await;
    h.sup.abandon(&id).await.unwrap();
    assert!(first.contains("yours.txt"), "the agent was not told about your edit; run 2 began with:\n{first}");
}

/// Review round 1, a gap in the tests: a pause during the first
/// verification of a hand-in keeps the hand-in, and resuming verifies it.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_during_a_hand_ins_first_verification_keeps_it_and_resume_verifies_it() {
    let h = harness("submit_linger").await;
    let id = create(&h, contract_with("test -f done.txt && sleep 8"), true).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    h.sup.pause(&id).await.unwrap();
    quiet(&h, &id).await;
    let g = summary(&h, &id);
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::Human)));
    assert_eq!(verdicts(&h, &id), 0, "the cut-short verification gave no verdict: {:#?}", events(&h, &id));
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| {
        g.state == LifecycleState::InReview
            || g.run_no > 1
            || (g.state == LifecycleState::Paused && g.pause_reason != Some(PauseReason::Human))
    })
    .await;
    assert_eq!((g.state, g.run_no), (LifecycleState::InReview, 1), "trace: {:#?}", events(&h, &id));
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
}

/// Control for the note and edit tests: a note the agent heard while it ran
/// (steered live, before its hand-in) does not take the hand-in's
/// verification away. A pause during that verification, then a resume, still
/// verifies it.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_the_agent_heard_while_it_ran_still_lets_resume_verify_its_hand_in() {
    let h = harness("ask").await;
    let id = create(&h, contract_with("test -f done.txt && sleep 8"), true).await;
    wait_inbox(&h, &id, InboxKind::Question).await;
    h.sup.steer(&id, "LIVE-NOTE keep it short").await.unwrap();
    let question = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Question);
    h.sup.answer(&question.unwrap().id, "b").await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    h.sup.pause(&id).await.unwrap();
    quiet(&h, &id).await;
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| {
        g.state == LifecycleState::InReview
            || g.run_no > 1
            || (g.state == LifecycleState::Paused && g.pause_reason != Some(PauseReason::Human))
    })
    .await;
    assert_eq!((g.state, g.run_no), (LifecycleState::InReview, 1), "trace: {:#?}", events(&h, &id));
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
}

fn verdicts(h: &Harness, id: &str) -> usize {
    events(h, id).iter().filter(|e| matches!(e.event, EventKind::VerifyFinished { .. })).count()
}

/// Abandons the goal while its agent's hand-in finishes (its engine takes
/// 3 s to exit), and checks the run ended once, as it ended itself.
async fn abandon_while_a_hand_in_finishes(scenario: &str, outcome: &str) {
    let h = harness(scenario).await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    h.sup.abandon(&id).await.unwrap();
    quiet(&h, &id).await;
    assert_eq!(summary(&h, &id).state, LifecycleState::Abandoned, "trace: {:#?}", events(&h, &id));
    assert_eq!(run_ends(&h, &id), [(1, outcome.to_string())], "trace: {:#?}", events(&h, &id));
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
    assert_eq!(verdicts(&h, &id), 0, "nothing verified an abandoned goal: {:#?}", events(&h, &id));
}

/// Review round 1, a gap in the tests (F-058's abandon): abandoning while a
/// hand-in finishes records one end, the hand-in's, and no error.
#[tokio::test(flavor = "multi_thread")]
async fn an_abandon_while_a_hand_in_finishes_records_one_end() {
    abandon_while_a_hand_in_finishes("submit_linger", "submitted").await;
}

/// The same for an agent's "blocked" report.
#[tokio::test(flavor = "multi_thread")]
async fn an_abandon_while_a_blocked_report_finishes_records_one_end() {
    abandon_while_a_hand_in_finishes("blocked_linger", "blocked").await;
}

/// Review round 1: a verification cut short by a pause records no verdict,
/// whatever it judges. With no machine criterion it never reaches the bench
/// (where it looked at the cancel), and went on to record a verdict on the
/// paused goal: resume then took the hand-in as judged and started the agent
/// again. (With a high sentinel it would pause the goal from whatever state a
/// resume had moved it to, a running one too.) A held ref lock keeps the
/// verification's snapshot waiting until the pause has landed.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_during_a_verification_with_no_machine_criterion_records_no_verdict() {
    let h = harness("submit_linger").await;
    let mut contract = Contract::quick("创建 done.txt", None, Lang::En);
    contract.criteria = vec![Criterion { id: "C1".into(), title: "看起来对".into(), kind: CriterionKind::Human }];
    let id = create(&h, contract, true).await;
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    // From here every snapshot waits on the lock: the hand-in's end pin (10 s, then none), then its verification's.
    let ws = PathBuf::from(h.sup.goal(&id).unwrap().workspace.unwrap());
    let lock = ws.join(".git/refs/tower/pin.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    h.sup.pause(&id).await.unwrap();
    let pin = || git(&ws, &["rev-parse", "--verify", "--quiet", "refs/tower/pin"]);
    let before = pin();
    std::fs::remove_file(&lock).unwrap();
    // The cut-short verification's snapshot goes through now, and it carries on from there.
    wait_until("the cut-short verification's snapshot", || pin() != before).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| {
        g.state == LifecycleState::InReview
            || g.run_no > 1
            || (g.state == LifecycleState::Paused && g.pause_reason != Some(PauseReason::Human))
    })
    .await;
    assert_eq!((g.state, g.run_no), (LifecycleState::InReview, 1), "trace: {:#?}", events(&h, &id));
    assert_eq!(verdicts(&h, &id), 1, "one verdict, the resume's: {:#?}", events(&h, &id));
    assert_eq!(errors(&h, &id), Vec::<String>::new(), "trace: {:#?}", events(&h, &id));
}

// ---- What you write while the goal is not running -------------------------------------------------------------------

/// How often `note` is in the first message of the goal's run `run_no`, once that run has one.
async fn times_told(h: &Harness, id: &str, run_no: u32, note: &str) -> usize {
    wait_until("the run's first message", || !prompts_of_run(h, id, run_no).is_empty()).await;
    prompts_of_run(h, id, run_no)[0].matches(note).count()
}

/// A note written before the goal ever ran is in the first run's message.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_written_before_the_first_run_reaches_it() {
    let h = harness("pass").await;
    let id = create(&h, contract_with("test -f done.txt"), false).await;
    h.sup.steer(&id, "NOTE-EARLY keep it short").await.unwrap();
    h.sup.ratify(&id).await.unwrap();
    assert_eq!(times_told(&h, &id, 1, "NOTE-EARLY").await, 1);
}

/// F-139, F-130: a note written while the hand-in finishes or is verified, with no pause, is in the message of the
/// automatic rework that follows; Tower says the next run gets it instead of failing on the engine that is going.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_written_after_the_hand_in_reaches_the_automatic_rework() {
    let h = harness("submit_linger").await;
    let id = create(&h, contract_with("sleep 2; test -f never.txt"), true).await;
    wait_for(&h, &id, |g| g.mode == Mode::Settled).await;
    let answer = h.sup.steer(&id, "NOTE-CLOSING mind the empty input").await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    h.sup.steer(&id, "NOTE-VERIFYING and the long one").await.unwrap();
    let told = (times_told(&h, &id, 2, "NOTE-CLOSING").await, times_told(&h, &id, 2, "NOTE-VERIFYING").await);
    let first = prompts_of_run(&h, &id, 2).remove(0);
    h.sup.abandon(&id).await.unwrap();
    assert_eq!(answer.unwrap(), "queued_for_next_run");
    assert_eq!(told, (1, 1), "{first}");
    assert!(first.contains("did not pass"), "it is the rework's message: {first}");
}

/// A note written while the goal waits for your review goes with the changes you then ask for, each once, and is not
/// repeated in the run after.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_written_in_review_goes_with_the_requested_changes_once() {
    let h = harness("append").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    let reviewed = async |run_no| {
        wait_for(&h, &id, |g| g.state == LifecycleState::InReview && g.run_no == run_no).await;
    };
    reviewed(1).await;
    h.sup.steer(&id, "NOTE-REVIEW name the constant").await.unwrap();
    h.sup.request_changes(&id, "CHANGE-A split the file", vec![]).await.unwrap();
    assert_eq!(times_told(&h, &id, 2, "NOTE-REVIEW").await, 1);
    assert_eq!(times_told(&h, &id, 2, "CHANGE-A").await, 1);
    reviewed(2).await;
    h.sup.request_changes(&id, "CHANGE-B rename it", vec![]).await.unwrap();
    assert_eq!(times_told(&h, &id, 3, "CHANGE-B").await, 1);
    assert_eq!(times_told(&h, &id, 3, "NOTE-REVIEW").await, 0, "run 2 was told");
}

/// A note stays the next run's until a run's first message was taken: one the engine refused does not use it up.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_in_a_refused_first_message_goes_with_the_next() {
    let h = harness("pass").await;
    let id = create(&h, contract_with("test -f done.txt"), false).await;
    h.sup.steer(&id, "NOTE-KEPT keep it short").await.unwrap();
    let refuse = h.root.join("home/reject_prompt");
    std::fs::write(&refuse, "").unwrap();
    h.sup.ratify(&id).await.unwrap();
    wait_inbox(&h, &id, InboxKind::Paused).await;
    assert_eq!(summary(&h, &id).pause_reason, Some(PauseReason::PrepareFailed));
    std::fs::remove_file(&refuse).unwrap();
    h.sup.resume(&id).await.unwrap();
    assert_eq!(times_told(&h, &id, 2, "NOTE-KEPT").await, 1);
}

/// The same for a first message the engine died on before taking it: the note was in no engine's hands, and was lost.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_in_a_first_message_the_engine_died_on_goes_with_the_next() {
    let h = harness("pass").await;
    let id = create(&h, contract_with("test -f done.txt"), false).await;
    h.sup.steer(&id, "NOTE-KEPT keep it short").await.unwrap();
    let die = h.root.join("home/dies_at_prompt");
    std::fs::write(&die, "").unwrap();
    h.sup.ratify(&id).await.unwrap();
    wait_for(&h, &id, |g| g.pause_reason == Some(PauseReason::EngineCrash) && g.mode == Mode::Idle).await;
    assert_eq!(times_told(&h, &id, 1, "NOTE-KEPT").await, 1, "it was on its way");
    std::fs::remove_file(&die).unwrap();
    h.sup.resume(&id).await.unwrap();
    assert_eq!(times_told(&h, &id, 2, "NOTE-KEPT").await, 1);
}

/// F-140: a goal you continue while every slot is taken starts later, and its agent is told what it would have been
/// told at once: why the goal had stopped, and which files you changed.
#[tokio::test(flavor = "multi_thread")]
async fn a_resume_that_waits_for_a_slot_still_says_why_it_stopped_and_what_you_edited() {
    let h = harness("ask").await;
    h.sup.save_settings(Settings { max_concurrent: 1, ..h.sup.settings() }).unwrap();
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &id, InboxKind::Question).await;
    h.sup.pause(&id).await.unwrap();
    let other = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &other, InboxKind::Question).await;
    let ws = PathBuf::from(h.sup.goal(&id).unwrap().workspace.unwrap());
    std::fs::write(ws.join("yours.txt"), "the human's\n").unwrap();
    h.sup.resume(&id).await.unwrap();
    assert_eq!(summary(&h, &id).state, LifecycleState::Ready, "the other goal has the slot");
    h.sup.abandon(&other).await.unwrap();
    let first = second_runs_first_message(&h, &id).await;
    h.sup.abandon(&id).await.unwrap();
    assert!(first.contains("- yours.txt\n"), "{first}");
    assert!(first.contains("The goal was paused (You paused it)"), "{first}");
}

/// The agent stopped without handing in, and its engine takes no reminder: the goal pauses with a card at once. It
/// stayed "running" with an idle agent before, until its wall clock ran out.
#[tokio::test(flavor = "multi_thread")]
async fn a_reminder_the_engine_refuses_pauses_the_goal() {
    let h = harness("idle_deaf").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &id, InboxKind::Paused).await;
    let g = summary(&h, &id);
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::IdleWithoutSubmit)));
    assert_eq!(run_ends(&h, &id).len(), 1, "its engine was stopped");
}

/// F-129: the engine dies while Tower is still starting the run. That run ends once, as a crash, and you can try again
/// at once: its end was recorded twice, adding its time twice to the wall clock, and the start waited 30 seconds for
/// the dead engine.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_dies_while_its_run_starts_ends_it_once() {
    let h = harness("dies_at_launch").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    let crashed = |g: &GoalSummary| g.pause_reason == Some(PauseReason::EngineCrash) && g.mode == Mode::Idle;
    wait_for(&h, &id, |g| g.run_no == 1 && crashed(g)).await;

    let started_again = async {
        while h.sup.resume(&id).await.is_err() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let in_time = tokio::time::timeout(Duration::from_secs(10), started_again).await;
    assert!(in_time.is_ok(), "the start still waits for the dead engine");
    wait_for(&h, &id, |g| g.run_no == 2 && crashed(g)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(run_ends(&h, &id), [(1, "crashed".into()), (2, "crashed".into())]);
}

/// F-131: a run that starts from "running" (you requested changes) and fails before its engine is there pauses the
/// goal with a card. It stayed "running" with no agent and nothing to answer.
#[tokio::test(flavor = "multi_thread")]
async fn requested_changes_that_cannot_start_pause_the_goal() {
    let h = harness("pass").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    // Where Tower keeps what it last saw of the instruction files: it cannot be written now.
    let record = h.paths().goal_dir(&id).join("instruction-files.json");
    std::fs::remove_file(&record).unwrap();
    std::fs::create_dir_all(record.join("in the way")).unwrap();

    h.sup.request_changes(&id, "add a note", Vec::new()).await.unwrap_err();
    wait_inbox(&h, &id, InboxKind::Paused).await;
    let g = summary(&h, &id);
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::PrepareFailed)));

    std::fs::remove_dir_all(&record).unwrap();
    h.sup.resume(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview && g.run_no == 2).await;
}

/// F-052: quitting pauses the goal that runs, and the slot it frees is not handed on: the goal that waited for it
/// starts with the next Tower, not in the one that is closing.
#[tokio::test(flavor = "multi_thread")]
async fn quitting_starts_no_goal_that_waited_for_a_slot() {
    let h = harness("ask").await;
    h.sup.save_settings(Settings { max_concurrent: 1, ..h.sup.settings() }).unwrap();
    let first = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &first, InboxKind::Question).await;
    let second = create(&h, contract_with("test -f done.txt"), true).await;
    assert_eq!(summary(&h, &second).state, LifecycleState::Ready);

    h.sup.shutdown().await;
    quiet(&h, &second).await;
    let g = summary(&h, &second);
    assert_eq!((g.state, g.run_no), (LifecycleState::Ready, 0), "{:#?}", events(&h, &second));
    assert!(g.mode != Mode::Starting && h.sup.goal(&second).unwrap().workspace.is_none(), "nothing prepared it");
}

/// F-051: the words of an option the card does not offer are a note, not that choice: a goal paused for want of a
/// hand-in does not go to review because you happened to write the sentinel card's button.
#[tokio::test(flavor = "multi_thread")]
async fn a_written_answer_is_only_ever_one_of_the_cards_own_choices() {
    let h = harness("idle").await;
    let id = create(&h, contract_with("test -f done.txt"), true).await;
    wait_inbox(&h, &id, InboxKind::Paused).await;
    let card = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id).unwrap();
    let other = tower_core::i18n::Choice::OverrideSentinel.label(Lang::En);
    assert!(card.allow_text && !card.options.iter().any(|o| o == other), "{card:#?}");

    h.sup.answer(&card.id, other).await.unwrap();
    wait_for(&h, &id, |g| g.run_no == 2).await;
    assert!(!events(&h, &id).iter().any(|e| e.event.name() == "verify_started"), "nothing was verified");
    assert!(second_runs_first_message(&h, &id).await.contains(other), "the agent reads what you wrote");
}

// ---- Work you have not accepted is in no branch: its workspace is the only copy --------------------------------------

/// A goal waiting for your acceptance; `sent_back`: accepted once, then sent back and worked on again.
async fn unaccepted(h: &Harness, sent_back: bool) -> String {
    let id = create(h, contract_with("test -f done.txt"), true).await;
    wait_for(h, &id, |g| g.state == LifecycleState::InReview).await;
    if sent_back {
        h.sup.accept(&id).await.unwrap();
        h.sup.request_changes(&id, "Once more", vec![]).await.unwrap();
        wait_for(h, &id, |g| g.run_no == 2 && g.state == LifecycleState::InReview).await;
    }
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn archiving_unaccepted_work_must_be_said() {
    let h = harness("pass").await;
    for (sent_back, lost) in [(false, "are in no branch"), (true, "since you last accepted are in no branch")] {
        let id = unaccepted(&h, sent_back).await;
        let refused = h.sup.archive(&id, false).await.unwrap_err().to_string();
        assert!(refused.contains(lost) && refused.contains("cleaning up deletes them"), "{refused}");
        assert_eq!(summary(&h, &id).state, LifecycleState::InReview);
        h.sup.archive(&id, true).await.unwrap();
        assert_eq!(summary(&h, &id).state, LifecycleState::Archived);
    }
    // Accepted, and merged: the branch holds it.
    for merged in [false, true] {
        let id = unaccepted(&h, false).await;
        h.sup.accept(&id).await.unwrap();
        if merged {
            git(&h.repo, &["merge", "--quiet", "--no-ff", "--no-edit", &summary(&h, &id).branch.unwrap()]);
            h.sup.check_integration().await.unwrap();
            assert_eq!(summary(&h, &id).state, LifecycleState::Integrated);
        }
        h.sup.archive(&id, false).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cleanup_leaves_unaccepted_work_alone() {
    let h = harness("pass").await;
    let (never, again, accepted) =
        (unaccepted(&h, false).await, unaccepted(&h, true).await, unaccepted(&h, false).await);
    h.sup.accept(&accepted).await.unwrap();
    for id in [&never, &again, &accepted] {
        h.sup.archive(id, true).await.unwrap();
    }
    let there = |id: &str| h.paths().workspace(id).exists();

    // "Clean all" takes the accepted one alone, and counts it alone.
    let listed = h.sup.storage_inventory().await.unwrap();
    let mut shown: Vec<_> = listed.goals.iter().map(|g| (g.goal_id.clone(), g.reclaimable, g.unaccepted)).collect();
    shown.sort();
    assert_eq!(shown, [(never.clone(), false, true), (again.clone(), false, true), (accepted.clone(), true, false)]);
    h.sup.reclaim_storage(vec![never.clone(), again.clone(), accepted.clone()]).await.unwrap();
    assert!(there(&never) && there(&again) && !there(&accepted));
    assert_eq!(h.sup.storage_inventory().await.unwrap().reclaimable_bytes, 0);

    // The project does not take them along either, and names them.
    let project = summary(&h, &never).project_id;
    let refused = h.sup.remove_project(&project).await.unwrap_err().to_string();
    assert!(refused.contains(&never) && refused.contains(&again) && !refused.contains(&accepted), "{refused}");

    // One alone goes when you say so.
    for (id, lost) in [(&never, "are in no branch"), (&again, "since you last accepted are in no branch")] {
        let refused = h.sup.remove_workspace(id, false).await.unwrap_err().to_string();
        assert!(refused.contains(lost) && refused.contains("cannot be brought back"), "{refused}");
        assert!(there(id));
        h.sup.remove_workspace(id, true).await.unwrap();
        assert!(!there(id));
    }
    h.sup.remove_project(&project).await.unwrap();
}
