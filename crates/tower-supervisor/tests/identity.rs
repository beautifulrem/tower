//! A goal's identity across retries, session loss, engine switches and
//! crashes (ADR-243): the agent always starts from the current goal, an
//! engine session is only resumed by the engine that wrote it, and the
//! agent's edits are never recorded as the human's.
//!
//! Against the scripted engine (`fixtures/fake_pi.py`, which keeps a session
//! file as Pi does) and real git. Only the supervisor's public API is used.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, Settings, TraceEntry};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, NewGoalInput, Paths, Supervisor, UiSink, UiUpdate};

#[derive(Default)]
struct Collect(Mutex<Vec<UiUpdate>>);

impl UiSink for Collect {
    fn emit(&self, u: UiUpdate) {
        self.0.lock().unwrap().push(u);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn new_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Ada"]);
    git(&repo, &["config", "user.email", "ada@example.com"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    repo
}

fn fake_pi() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_pi.py").display().to_string()
}

/// Tower on the data folder in `root` (a new one, or the one a previous
/// Tower left), with the scripted engine playing `scenario`.
async fn start(root: &Path, scenario: &str) -> Supervisor {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let env = ShellEnv::from_pairs([
        ("PATH".to_string(), std::env::var("PATH").unwrap()),
        ("HOME".to_string(), home.display().to_string()),
        ("PI_FAKE_SCENARIO".to_string(), scenario.to_string()),
    ]);
    let ext = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal");
    let sup = Supervisor::start(
        Config { paths: Paths::new(root.join("tower")), extension_source: ext, env: Some(env), demo_engine: None },
        Arc::new(Collect::default()),
    )
    .await
    .unwrap();
    // English, so the flows do not depend on the machine's language.
    sup.save_settings(Settings { pi_path: fake_pi(), language: "en".into(), ..sup.settings() }).unwrap();
    sup
}

struct Harness {
    _tmp: tempfile::TempDir,
    repo: PathBuf,
    sup: Supervisor,
}

async fn harness(scenario: &str) -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root);
    let sup = start(&root, scenario).await;
    Harness { _tmp: tmp, repo, sup }
}

impl Harness {
    /// While this file exists the scripted engine refuses every prompt.
    fn refuse_prompts(&self, refuse: bool) {
        let flag = self._tmp.path().join("home/reject_prompt");
        if refuse {
            std::fs::write(flag, "").unwrap();
        } else {
            std::fs::remove_file(flag).unwrap();
        }
    }
}

fn contract() -> Contract {
    let mut c = Contract::quick("创建 done.txt", None, Lang::En);
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "done.txt 存在".into(),
        kind: CriterionKind::Exec { command: "test -f done.txt".into(), timeout_secs: 30 },
    }];
    c
}

async fn create(sup: &Supervisor, repo: &Path) -> String {
    create_with(sup, repo, contract()).await
}

async fn create_with(sup: &Supervisor, repo: &Path, contract: Contract) -> String {
    let p = match sup.projects().unwrap().into_iter().next() {
        Some(p) => p,
        None => sup.add_project(repo.to_str().unwrap()).await.unwrap(),
    };
    sup.create_goal(NewGoalInput { project_id: p.id, title: "创建文件".into(), contract, ratify: true })
        .await
        .unwrap()
        .id
}

async fn wait_inbox(sup: &Supervisor, id: &str, kind: InboxKind) -> tower_core::view::InboxItem {
    // Generous: a busy machine (parallel builds) slows every flow down.
    for _ in 0..1200 {
        if let Some(i) = sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == kind) {
            return i;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no {kind:?} item for {id}");
}

async fn wait_for(sup: &Supervisor, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    for _ in 0..1200 {
        let g = sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
        if pred(&g) {
            return g;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let g = sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
    let trace = sup.trace(id, None, 80).unwrap();
    panic!("goal never reached the expected state: {g:#?}\ntrace: {trace:#?}");
}

/// The goal's trace, oldest first.
fn trace(sup: &Supervisor, id: &str) -> Vec<TraceEntry> {
    let mut t = sup.trace(id, None, 5000).unwrap();
    t.reverse();
    t
}

/// The first prompt Tower sent after the goal's `nth` run start (0-based),
/// once it has been sent.
async fn prompt_of_start(sup: &Supervisor, id: &str, nth: usize) -> String {
    for _ in 0..1200 {
        let t = trace(sup, id);
        let start = t.iter().enumerate().filter(|(_, e)| matches!(e.event, EventKind::RunStarted { .. })).nth(nth);
        if let Some((at, _)) = start
            && let Some(text) = t[at..].iter().find_map(|e| match &e.event {
                EventKind::Injected { channel, text, .. } if channel == "prompt" => Some(text.clone()),
                _ => None,
            })
        {
            return text;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no prompt after run start {nth}: {:#?}", trace(sup, id));
}

/// Every file the trace records as edited by the human.
fn human_edited(sup: &Supervisor, id: &str) -> Vec<String> {
    trace(sup, id)
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::HumanEdited { files } => Some(files),
            _ => None,
        })
        .flatten()
        .collect()
}

/// Every session file the trace records as attached.
fn sessions_attached(sup: &Supervisor, id: &str) -> Vec<String> {
    trace(sup, id)
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::SessionAttached { session_file, .. } => Some(session_file),
            _ => None,
        })
        .collect()
}

/// A goal running its first run, its agent waiting on a question, paused
/// once the run's preflight has recorded the criterion on your code. Paused
/// while that preflight still ran, the next run's preflight can record the
/// criterion as "could not run" and pause the goal (seen under load: an open
/// issue of the preflight, not what these tests are about).
async fn paused_after_first_run(h: &Harness) -> String {
    let id = create(&h.sup, &h.repo).await;
    wait_for(&h.sup, &id, |g| g.state == LifecycleState::Running && g.needs_you > 0).await;
    for _ in 0..1200 {
        if trace(&h.sup, &id).iter().any(|e| matches!(e.event, EventKind::BaselineResult { .. })) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    h.sup.pause(&id).await.unwrap();
    wait_for(&h.sup, &id, |g| g.state == LifecycleState::Paused).await;
    id
}

/// F-028: the first start failed before the agent ran (Pi not found); the
/// retry is the agent's very first message, so it carries the goal.
#[tokio::test(flavor = "multi_thread")]
async fn a_retried_first_start_brings_the_goal_brief() {
    let h = harness("pass").await;
    h.sup.save_settings(Settings { pi_path: "/nonexistent/pi".into(), ..h.sup.settings() }).unwrap();
    let id = create(&h.sup, &h.repo).await;
    let g = wait_for(&h.sup, &id, |g| g.state == LifecycleState::Paused).await;
    assert_eq!(g.pause_reason, Some(PauseReason::PrepareFailed));
    let card = wait_inbox(&h.sup, &id, InboxKind::Paused).await;
    h.sup.save_settings(Settings { pi_path: fake_pi(), ..h.sup.settings() }).unwrap();
    h.sup.answer(&card.id, "Retry").await.unwrap();

    let first = prompt_of_start(&h.sup, &id, 0).await;
    assert!(first.contains("# Goal: 创建文件"), "{first}");
    // The agent never ran: there is nothing to continue from.
    assert!(!first.contains("Continue from where you stopped"), "{first}");
    assert!(first.contains("## Intent\n创建 done.txt"), "{first}");
    assert!(first.contains("C1 done.txt 存在: `test -f done.txt` exits 0"), "{first}");
    wait_for(&h.sup, &id, |g| g.state == LifecycleState::InReview).await;
}

/// F-028: an amendment reaches an agent whose session is resumed: it is
/// told the contract changed, to which version, and what it now says.
#[tokio::test(flavor = "multi_thread")]
async fn an_amended_contract_reaches_the_resumed_session() {
    let h = harness("hold").await;
    let id = paused_after_first_run(&h).await;
    let mut c = h.sup.goal(&id).unwrap().contract;
    c.intent = "创建 done.txt 和 two.txt".into();
    c.criteria.push(Criterion {
        id: "C2".into(),
        title: "two.txt 存在".into(),
        kind: CriterionKind::Exec { command: "test -f two.txt".into(), timeout_secs: 30 },
    });
    h.sup.amend_contract(&id, c).unwrap();
    let version = h.sup.goal(&id).unwrap().contract.version;
    h.sup.resume(&id).await.unwrap();

    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert!(second.contains(&format!("amended to v{version}")), "{second}");
    assert!(second.contains("## Intent\n创建 done.txt 和 two.txt"), "{second}");
    assert!(second.contains("C2 two.txt 存在: `test -f two.txt` exits 0"), "{second}");
    h.sup.abandon(&id).await.unwrap();
}

/// A resumed session already holds the brief of the same contract: it is
/// not sent again (the brief is for what the session does not know).
#[tokio::test(flavor = "multi_thread")]
async fn a_resumed_session_is_not_briefed_again() {
    let h = harness("hold").await;
    let id = paused_after_first_run(&h).await;
    h.sup.resume(&id).await.unwrap();

    let first = prompt_of_start(&h.sup, &id, 0).await;
    assert!(first.contains("## Intent"), "{first}");
    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert!(!second.contains("## Intent"), "{second}");
    assert!(second.starts_with("The goal was paused"), "{second}");
    h.sup.abandon(&id).await.unwrap();
}

/// F-028: the engine session is gone (its file deleted); the new session
/// starts from the goal, not from "continue where you stopped".
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_session_is_briefed_again() {
    let h = harness("hold").await;
    let id = paused_after_first_run(&h).await;
    let file = h.sup.goal(&id).unwrap().session_file.expect("a session file");
    std::fs::remove_file(&file).unwrap();
    h.sup.resume(&id).await.unwrap();

    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert!(second.contains("## Intent\n创建 done.txt"), "{second}");
    assert!(second.contains("C1 done.txt 存在"), "{second}");
    // What Tower recorded, not what the agent said: the pause it is leaving.
    assert!(second.contains("## Where the goal stands (recorded by Tower)\n"), "{second}");
    assert!(second.contains("- Last stop: paused ("), "{second}");
    h.sup.abandon(&id).await.unwrap();
}

/// F-029: the goal ran on Pi and its default engine is switched to an ACP
/// engine. Pi's transcript is not handed to the bridge (which overwrote it);
/// the new engine gets a session of its own and the goal brief.
#[tokio::test(flavor = "multi_thread")]
async fn switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one() {
    let node = std::env::var("PATH").unwrap().split(':').any(|d| Path::new(d).join("node").is_file());
    if !node {
        eprintln!("skipping: node is not installed");
        return;
    }
    let h = harness("hold").await;
    let id = paused_after_first_run(&h).await;
    let pi_file = h.sup.goal(&id).unwrap().session_file.expect("Pi's session file");
    let before = std::fs::read_to_string(&pi_file).unwrap();
    assert!(!before.is_empty());

    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    h.sup
        .save_settings(Settings {
            engine: "claude-code".into(),
            claude_acp_command: format!("python3 {}", fake.display()),
            ..h.sup.settings()
        })
        .unwrap();
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h.sup, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "trace: {:#?}", trace(&h.sup, &id));

    assert_eq!(std::fs::read_to_string(&pi_file).unwrap(), before, "Pi's session file is unchanged");
    let attached = sessions_attached(&h.sup, &id);
    assert_ne!(attached.last(), Some(&pi_file), "the ACP engine has a session of its own: {attached:?}");
    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert!(second.contains("## Intent\n创建 done.txt"), "{second}");
    assert!(second.contains("C1 done.txt 存在"), "{second}");
}

/// F-030: the engine dies in a rework run after writing a file. Continuing
/// does not tell anyone (the trace, the agent) that the human wrote it; what
/// the human wrote while the goal was paused still is the human's.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_crash_in_a_rework_run_is_not_recorded_as_human_edits() {
    let h = harness("rework_then_crash").await;
    let id = create(&h.sup, &h.repo).await;
    let g = wait_for(&h.sup, &id, |g| g.state == LifecycleState::Paused).await;
    assert_eq!((g.pause_reason, g.run_no), (Some(PauseReason::EngineCrash), 2));
    let ws = h.sup.goal(&id).unwrap().workspace.unwrap();
    assert!(Path::new(&ws).join("agent_only.txt").is_file(), "the agent wrote its file");
    std::fs::write(Path::new(&ws).join("human.txt"), "mine\n").unwrap();

    h.sup.resume(&id).await.unwrap();
    let third = prompt_of_start(&h.sup, &id, 2).await;
    wait_for(&h.sup, &id, |g| g.state == LifecycleState::InReview).await;

    let edited = human_edited(&h.sup, &id);
    assert!(!edited.iter().any(|f| f == "agent_only.txt"), "the agent's file recorded as the human's: {edited:?}");
    assert!(!third.contains("agent_only.txt"), "the agent is told it is the human's: {third}");
    assert_eq!(edited, ["human.txt"], "the human's own edit while paused");
    assert!(third.contains("- human.txt\n"), "{third}");
}

/// What the human edits while a goal is paused is recorded as the human's
/// and handed to the agent, as before.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_made_while_paused_is_the_humans() {
    let h = harness("hold").await;
    let id = paused_after_first_run(&h).await;
    let ws = h.sup.goal(&id).unwrap().workspace.unwrap();
    std::fs::write(Path::new(&ws).join("human.txt"), "mine\n").unwrap();
    h.sup.resume(&id).await.unwrap();

    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert_eq!(human_edited(&h.sup, &id), ["human.txt"]);
    assert!(second.contains("the human edited these files") && second.contains("- human.txt\n"), "{second}");
    h.sup.abandon(&id).await.unwrap();
}

/// F-030: Tower is killed (no shutdown) while a rework run goes on; the next
/// Tower recovers the goal and continues it. The agent's edit of the cut-short
/// run is not recorded as the human's.
#[test]
fn a_forced_quit_in_a_rework_run_does_not_record_the_agents_edits_as_the_humans() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root);

    let (root1, repo1) = (root.clone(), repo.clone());
    let id = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let id = rt.block_on(async move {
            let sup = start(&root1, "rework_then_hold").await;
            let id = create(&sup, &repo1).await;
            wait_for(&sup, &id, |g| g.state == LifecycleState::Running && g.run_no == 2 && g.needs_you > 0).await;
            let ws = sup.goal(&id).unwrap().workspace.unwrap();
            assert!(Path::new(&ws).join("agent_only.txt").is_file(), "the agent wrote its file");
            id
            // Dropped without `shutdown`: nothing is paused or pinned.
        });
        // Every task stops where it is and the engine is killed with it.
        rt.shutdown_timeout(Duration::from_secs(10));
        id
    })
    .join()
    .unwrap();

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let sup = start(&root, "rework_then_hold").await;
        // Recovery closed the cut-short run and continued it.
        let next = prompt_of_start(&sup, &id, 2).await;
        wait_for(&sup, &id, |g| g.state == LifecycleState::InReview).await;

        let edited = human_edited(&sup, &id);
        assert!(!edited.iter().any(|f| f == "agent_only.txt"), "the agent's file recorded as the human's: {edited:?}");
        assert!(!next.contains("agent_only.txt"), "the agent is told it is the human's: {next}");
        sup.shutdown().await;
    });
}

fn has_node() -> bool {
    std::env::var("PATH").unwrap().split(':').any(|d| Path::new(d).join("node").is_file())
}

/// The scripted ACP agent, in one of its modes (`fixtures/fake_acp.py`).
fn fake_acp_command(mode: &str) -> String {
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    format!("FAKE_ACP_MODE={mode} python3 {}", fake.display())
}

/// F-028 (review): the engine refused the first message, which carried the
/// brief. Its session never got the goal, so the retry, which resumes that
/// session, brings the brief again.
#[tokio::test(flavor = "multi_thread")]
async fn a_brief_the_engine_refused_is_sent_again() {
    let h = harness("hold").await;
    h.refuse_prompts(true);
    let id = create(&h.sup, &h.repo).await;
    let g = wait_for(&h.sup, &id, |g| g.state == LifecycleState::Paused).await;
    assert_eq!(g.pause_reason, Some(PauseReason::PrepareFailed));
    let first = prompt_of_start(&h.sup, &id, 0).await;
    assert!(first.contains("## Intent"), "the refused message was the brief: {first}");
    let session = h.sup.goal(&id).unwrap().session_file.expect("the engine's session");
    h.refuse_prompts(false);
    h.sup.resume(&id).await.unwrap();

    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert_eq!(sessions_attached(&h.sup, &id), [session], "the same session is resumed");
    assert!(second.contains("## Intent\n创建 done.txt"), "{second}");
    assert!(second.contains("C1 done.txt 存在"), "{second}");
    h.sup.abandon(&id).await.unwrap();
}

/// F-028 (review): the session was lost, and the engine refused the new
/// session's brief. An earlier session was briefed on the same contract, but
/// this one never was: resuming it brings the brief.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_sessions_refused_brief_is_sent_again() {
    let h = harness("hold").await;
    let id = paused_after_first_run(&h).await;
    let lost = h.sup.goal(&id).unwrap().session_file.expect("a session file");
    std::fs::remove_file(&lost).unwrap();
    h.refuse_prompts(true);
    // The start reports the refusal; the goal is paused with it.
    let _ = h.sup.resume(&id).await;
    let g = wait_for(&h.sup, &id, |g| g.state == LifecycleState::Paused && g.run_no == 2).await;
    assert_eq!(g.pause_reason, Some(PauseReason::PrepareFailed));
    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert!(second.contains("## Intent"), "the refused message was the brief: {second}");
    let new = h.sup.goal(&id).unwrap().session_file.expect("the new session");
    assert_ne!(new, lost);
    h.refuse_prompts(false);
    h.sup.resume(&id).await.unwrap();

    let third = prompt_of_start(&h.sup, &id, 2).await;
    assert_eq!(sessions_attached(&h.sup, &id).last(), Some(&new), "the new session is resumed");
    assert!(third.contains("## Intent\n创建 done.txt"), "{third}");
    assert!(third.contains("C1 done.txt 存在"), "{third}");
    h.sup.abandon(&id).await.unwrap();
}

/// F-029 (review): the other way round. The goal ran on an ACP engine and is
/// switched to Pi. Pi is not handed the bridge's session record (Pi 1.5
/// exits on it, as the scripted engine does); the record stays as it was,
/// and Pi starts a session of its own, briefed.
#[tokio::test(flavor = "multi_thread")]
async fn switching_from_an_acp_engine_to_pi_leaves_the_bridges_session_alone() {
    if !has_node() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let h = harness("pass").await;
    h.sup
        .save_settings(Settings {
            engine: "claude-code".into(),
            claude_acp_command: fake_acp_command("blocked"),
            ..h.sup.settings()
        })
        .unwrap();
    let id = create(&h.sup, &h.repo).await;
    let g = wait_for(&h.sup, &id, |g| g.state == LifecycleState::Paused).await;
    assert_eq!(g.pause_reason, Some(PauseReason::AgentReportedBlocked), "trace: {:#?}", trace(&h.sup, &id));
    let acp_file = h.sup.goal(&id).unwrap().session_file.expect("the bridge's session record");
    let before = std::fs::read_to_string(&acp_file).unwrap();

    h.sup.save_settings(Settings { engine: "pi".into(), ..h.sup.settings() }).unwrap();
    let resumed = h.sup.resume(&id).await;
    assert!(resumed.is_ok(), "Pi could not start: {resumed:?}\ntrace: {:#?}", trace(&h.sup, &id));
    let g = wait_for(&h.sup, &id, |g| {
        g.run_no == 2 && matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)
    })
    .await;
    assert_eq!(g.state, LifecycleState::InReview, "trace: {:#?}", trace(&h.sup, &id));

    assert_eq!(std::fs::read_to_string(&acp_file).unwrap(), before, "the bridge's session record is unchanged");
    let attached = sessions_attached(&h.sup, &id);
    assert_ne!(attached.last(), Some(&acp_file), "Pi has a session of its own: {attached:?}");
    let second = prompt_of_start(&h.sup, &id, 1).await;
    assert!(second.contains("## Intent\n创建 done.txt"), "{second}");
}

/// F-030 (review): the agent hands in while the preflight of its criterion
/// still runs, so the verification waits; the human pauses the submitted
/// goal and edits a file. The run's end pinned what it left, so the edit is
/// the human's. (Resuming records it before the next run starts. That run
/// is not waited on: a pause during a preflight can make the next run's
/// preflight pause the goal, an open issue of the preflight.)
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_while_a_submission_waits_for_verification_is_the_humans() {
    let h = harness("pass").await;
    let mut c = contract();
    // Still running on your code when the agent hands in.
    c.criteria[0].kind = CriterionKind::Exec { command: "sleep 5 && test -f done.txt".into(), timeout_secs: 30 };
    let id = create_with(&h.sup, &h.repo, c).await;
    wait_for(&h.sup, &id, |g| g.state == LifecycleState::Claimed).await;
    h.sup.pause(&id).await.unwrap();
    wait_for(&h.sup, &id, |g| g.state == LifecycleState::Paused).await;
    let ws = h.sup.goal(&id).unwrap().workspace.unwrap();
    std::fs::write(Path::new(&ws).join("human.txt"), "mine\n").unwrap();
    let _ = h.sup.resume(&id).await;

    assert_eq!(human_edited(&h.sup, &id), ["human.txt"], "trace: {:#?}", trace(&h.sup, &id));
    h.sup.abandon(&id).await.unwrap();
}
