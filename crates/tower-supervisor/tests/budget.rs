//! The goal's budget across runs (F-039): spend and wall-clock time belong to the goal, not to one run or one
//! engine process, and spend an engine could not price is not shown as measured.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, Settings};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, NewGoalInput, Paths, Supervisor, UiSink, UiUpdate};

struct Quiet;

impl UiSink for Quiet {
    fn emit(&self, _: UiUpdate) {}
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

struct Harness {
    _tmp: tempfile::TempDir,
    repo: PathBuf,
    sup: Supervisor,
}

/// A fresh repository in `root`.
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

/// A supervisor whose home is in `root`, whose engine is the scripted Pi in `scenario`, with `env` added.
async fn start(root: &Path, scenario: &str, env: &[(&str, &str)]) -> Supervisor {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut pairs = vec![
        ("PATH".to_string(), std::env::var("PATH").unwrap()),
        ("HOME".to_string(), home.display().to_string()),
        ("PI_FAKE_SCENARIO".to_string(), scenario.to_string()),
    ];
    pairs.extend(env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let ext = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal");
    let sup = Supervisor::start(
        Config {
            paths: Paths::new(root.join("tower")),
            extension_source: ext,
            env: Some(ShellEnv::from_pairs(pairs)),
            demo_engine: None,
        },
        Arc::new(Quiet),
    )
    .await
    .unwrap();
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_pi.py");
    sup.save_settings(Settings { pi_path: fake.display().to_string(), language: "en".into(), ..Settings::default() })
        .unwrap();
    sup
}

/// A supervisor on a fresh repository whose engine is the scripted Pi in `scenario`, with `env` added.
async fn harness(scenario: &str, env: &[(&str, &str)]) -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root);
    let sup = start(&root, scenario, env).await;
    Harness { _tmp: tmp, repo, sup }
}

fn has_node() -> bool {
    std::env::var("PATH").unwrap().split(':').any(|d| Path::new(d).join("node").is_file())
}

/// A harness whose engine is the scripted ACP agent (through the real bridge) in `mode`, each prompt costing `cost`
/// (`none`: it reports no cost). None without node, which the bridge needs.
async fn acp_harness(mode: &str, cost: &str) -> Option<Harness> {
    acp_harness_env(mode, &format!("FAKE_ACP_COST={cost}")).await
}

async fn acp_harness_env(mode: &str, env: &str) -> Option<Harness> {
    if !has_node() {
        eprintln!("skipping: node is not installed");
        return None;
    }
    let h = harness("pass", &[]).await;
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_acp.py");
    h.sup
        .save_settings(Settings {
            engine: "claude-code".into(),
            claude_acp_command: format!("{env} FAKE_ACP_MODE={mode} python3 {}", fake.display()),
            ..h.sup.settings()
        })
        .unwrap();
    Some(h)
}

fn contract(soft_usd: f64, hard_usd: f64) -> Contract {
    let mut c = Contract::quick("创建 done.txt", None, Lang::En);
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "done.txt 存在".into(),
        kind: CriterionKind::Exec { command: "test -f done.txt".into(), timeout_secs: 30 },
    }];
    c.budget.soft_usd = soft_usd;
    c.budget.hard_usd = hard_usd;
    c
}

async fn create(h: &Harness, contract: Contract) -> String {
    create_in(&h.sup, &h.repo, contract).await
}

async fn create_in(sup: &Supervisor, repo: &Path, contract: Contract) -> String {
    let p = match sup.projects().unwrap().into_iter().next() {
        Some(p) => p,
        None => sup.add_project(repo.to_str().unwrap()).await.unwrap(),
    };
    sup.create_goal(NewGoalInput { project_id: p.id, title: "创建文件".into(), contract, ratify: true })
        .await
        .unwrap()
        .id
}

fn summary(h: &Harness, id: &str) -> GoalSummary {
    summary_of(&h.sup, id)
}

fn summary_of(sup: &Supervisor, id: &str) -> GoalSummary {
    sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap()
}

/// Waits up to `limit` for `pred`; returns the goal as it then is, whether or not it got there.
async fn wait_up_to(h: &Harness, id: &str, limit: Duration, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    let start = Instant::now();
    while start.elapsed() < limit {
        let g = summary(h, id);
        if pred(&g) {
            return g;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    summary(h, id)
}

async fn wait_for(h: &Harness, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    let g = wait_up_to(h, id, Duration::from_secs(90), &pred).await;
    if !pred(&g) {
        let trace = h.sup.trace(id, None, 60).unwrap();
        panic!("goal never reached the expected state: {g:#?}\ntrace: {trace:#?}");
    }
    g
}

fn paused(g: &GoalSummary) -> bool {
    g.state == LifecycleState::Paused
}

/// What the goal's summary says outside the fields this test was written against.
fn field(g: &GoalSummary, name: &str) -> serde_json::Value {
    serde_json::to_value(g).unwrap()[name].clone()
}

/// F-039 (ENG-05): each ACP bridge process counts its engine's spend from zero. Run 1 spends $1.20 (two prompts at
/// $0.60) and stops without submitting; run 2 spends $0.60 more. Together they pass the $1.50 hard cap: the goal is
/// stopped there, with the goal's whole spend, not run 2's alone.
#[tokio::test(flavor = "multi_thread")]
async fn two_acp_runs_whose_spend_passes_the_hard_cap_stop_the_goal() {
    let Some(h) = acp_harness("idle", "0.6").await else { return };
    let id = create(&h, contract(1.4, 1.5)).await;
    let g = wait_for(&h, &id, paused).await;
    assert_eq!(g.pause_reason, Some(PauseReason::IdleWithoutSubmit), "{g:#?}");
    assert!((g.cost_usd - 1.2).abs() < 1e-6, "run 1 spent $1.20: {g:#?}");

    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 2 && paused(g)).await;
    assert_eq!(g.pause_reason, Some(PauseReason::BudgetHardCap), "{g:#?}");
    assert!((g.cost_usd - 1.8).abs() < 1e-6, "the goal's spend, both runs: {g:#?}");
}

/// F-039 (ENG-05, RT-03): an engine that reports no cost is not an engine that spent nothing. The goal's spend is not
/// shown as measured ($0): its summary says part of it was not.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_engine_reports_no_cost_is_not_shown_as_measured() {
    let Some(h) = acp_harness("normal", "none").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::json!(true), "{g:#?}");
}

/// Control for the above: an engine that prices what it spends has its spend shown as measured.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_engine_reports_its_cost_is_measured() {
    let Some(h) = acp_harness("normal", "0.25").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    assert!((g.cost_usd - 0.25).abs() < 1e-6, "{g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::Value::Null, "{g:#?}");
}

/// F-039 (RT-03): an automatic rework spends more on the claim that the goal is under its hard cap. With spend the
/// engine could not price, that cannot be claimed: the failed verification goes to the human instead.
#[tokio::test(flavor = "multi_thread")]
async fn spend_that_was_not_measured_does_not_start_an_automatic_rework() {
    let Some(h) = acp_harness("fail_then_fix", "none").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(
        (g.state, g.pause_reason, g.run_no),
        (LifecycleState::Paused, Some(PauseReason::VerifyFailedLimit), 1),
        "{g:#?}"
    );
}

/// Control for the above: measured spend under the cap still reworks on its own, and the rework's spend adds up.
#[tokio::test(flavor = "multi_thread")]
async fn measured_spend_under_the_cap_still_reworks_on_its_own() {
    let Some(h) = acp_harness("fail_then_fix", "0.25").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    let g =
        wait_for(&h, &id, |g| g.run_no >= 2 && matches!(g.state, LifecycleState::InReview | LifecycleState::Paused))
            .await;
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    assert!((g.cost_usd - 0.5).abs() < 1e-6, "both runs' spend: {g:#?}");
}

/// Control, the Pi path: Pi's cost is its session's, so a run that resumes the session reports what earlier runs
/// spent as well. Two runs on one session ($0.02 each) are $0.04, not counted twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_resumed_pi_session_is_not_counted_twice() {
    let h = harness("idle", &[("PI_FAKE_SESSION_COST", "1")]).await;
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, paused).await;
    assert!((g.cost_usd - 0.02).abs() < 1e-6, "run 1: {g:#?}");
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 2 && paused(g)).await;
    assert!((g.cost_usd - 0.04).abs() < 1e-6, "two runs on one session: {g:#?}");
}

/// Control, the ACP path: an adapter that loads the saved session and reports the session's spend while it loads.
/// What it restores ($1.20, run 1's) is run 2's baseline: run 2 adds only its own $1.20, so the goal is at $2.40,
/// not $3.60.
#[tokio::test(flavor = "multi_thread")]
async fn a_restored_acp_session_is_not_counted_twice() {
    let env = "FAKE_ACP_COST=0.6 FAKE_ACP_LOAD=ok FAKE_ACP_RESTORE=1.2";
    let Some(h) = acp_harness_env("idle", env).await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, paused).await;
    assert!((g.cost_usd - 1.2).abs() < 1e-6, "run 1: {g:#?}");
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 2 && paused(g)).await;
    assert_eq!(g.pause_reason, Some(PauseReason::IdleWithoutSubmit), "{g:#?}");
    assert!((g.cost_usd - 2.4).abs() < 1e-6, "run 1 and run 2 once each: {g:#?}");
}

/// F-039 (RT-03), the Pi path: a run on a new Pi session (the session file is gone) counts from zero again. Its
/// spend adds to the goal's; it does not replace it.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_pi_session_adds_to_the_goals_spend() {
    let h = harness("idle", &[("PI_FAKE_SESSION_COST", "1")]).await;
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, paused).await;
    assert!((g.cost_usd - 0.02).abs() < 1e-6, "run 1: {g:#?}");
    let session = h.sup.goal(&id).unwrap().session_file.expect("run 1's session");
    std::fs::remove_file(&session).unwrap();
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 2 && paused(g)).await;
    assert!((g.cost_usd - 0.04).abs() < 1e-6, "run 2 adds to run 1: {g:#?}");
}

/// F-039 (RT-03): the wall-clock cap is the goal's. Run 1 takes about 42 s of a one-minute cap and is paused; the
/// resumed run is stopped once the two together pass the minute (the watchdog looks every 30 s), not after a minute
/// of its own. Slow: about 80 s.
#[tokio::test(flavor = "multi_thread")]
async fn a_resume_does_not_reset_the_wall_clock() {
    let h = harness("hold", &[]).await;
    let mut c = contract(5.0, 8.0);
    c.budget.wall_minutes = 1;
    let id = create(&h, c).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Running && g.run_no == 1).await;
    tokio::time::sleep(Duration::from_secs(42)).await;
    assert_eq!(summary(&h, &id).state, LifecycleState::Running, "run 1 is under the cap on its own");
    h.sup.pause(&id).await.unwrap();
    wait_for(&h, &id, paused).await;

    h.sup.resume(&id).await.unwrap();
    wait_for(&h, &id, |g| g.run_no == 2 && g.state == LifecycleState::Running).await;
    let g = wait_up_to(&h, &id, Duration::from_secs(48), paused).await;
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::WallClockCap)), "{g:#?}");

    // Resumed over the cap (a free-text answer, one more rework): the run's opening message, which carries the human's
    // notes or a rework's failures, still reaches the engine before the cap stops the run again.
    h.sup.resume(&id).await.unwrap();
    let sent = |h: &Harness| {
        let trace = h.sup.trace(&id, None, 500).unwrap();
        let Some(started) = trace.iter().find(|e| matches!(e.event, EventKind::RunStarted { run_no: 3, .. })) else {
            return 0;
        };
        trace.iter().filter(|e| e.seq > started.seq && matches!(e.event, EventKind::Injected { .. })).count()
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while sent(&h) == 0 && !paused(&summary(&h, &id)) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let n = sent(&h);
    if !paused(&summary(&h, &id)) {
        h.sup.pause(&id).await.unwrap();
        wait_for(&h, &id, paused).await;
    }
    assert!(n >= 1, "run 3's opening message was sent: {:#?}", summary(&h, &id));
}

/// Waits until the goal's agent has asked its question: its run is then in the middle of a prompt (ACP) or between
/// two calls to the model (Pi).
async fn wait_question(h: &Harness, id: &str) {
    for _ in 0..1800 {
        if h.sup.inbox().unwrap().into_iter().any(|i| i.goal_id == id && i.kind == InboxKind::Question) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the agent never asked: {:#?}", summary(h, id));
}

fn in_review_or_paused(g: &GoalSummary) -> bool {
    matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)
}

/// F-039 (review round 1): the Claude Code adapter prices a prompt when the prompt ends. A run paused while its
/// prompt waits on a question never has that prompt priced: what it spent is unknown, and the goal's spend is not
/// shown as measured (it was a measured $0). The mark stays after the next run's spend adds up.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_paused_in_the_middle_of_its_prompt_is_not_shown_as_measured() {
    let Some(h) = acp_harness("deny_then_ask", "0.6").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    wait_question(&h, &id).await;
    h.sup.pause(&id).await.unwrap();
    let g = wait_for(&h, &id, paused).await;
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::json!(true), "{g:#?}");

    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 2 && in_review_or_paused(g)).await;
    assert!((g.cost_usd - 0.6).abs() < 1e-6, "run 2's prompt: {g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::json!(true), "{g:#?}");
}

/// F-039 (review round 1): an adapter that reports its count while a prompt goes on had reported $0.60 when the
/// human paused the run. That count is kept (it was lost: the goal read $0), and the rest of the cut prompt is
/// unknown. The resumed run's $0.60 adds to it: $1.20.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_engine_counted_before_a_pause_is_kept() {
    let Some(h) = acp_harness_env("deny_then_ask", "FAKE_ACP_COST=0.6 FAKE_ACP_COST_AT=start").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    wait_question(&h, &id).await;
    h.sup.pause(&id).await.unwrap();
    let g = wait_for(&h, &id, paused).await;
    assert!((g.cost_usd - 0.6).abs() < 1e-6, "what the engine had counted: {g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::json!(true), "{g:#?}");

    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 2 && in_review_or_paused(g)).await;
    assert!((g.cost_usd - 1.2).abs() < 1e-6, "both runs: {g:#?}");
}

/// F-039 (review round 1): the engine dies in the middle of its prompt. It never priced what it spent there.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_dies_in_the_middle_of_a_prompt_leaves_the_spend_unmeasured() {
    let Some(h) = acp_harness("crash", "0.5").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, paused).await;
    assert_eq!(g.pause_reason, Some(PauseReason::EngineCrash), "{g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::json!(true), "{g:#?}");
}

/// Control for the above: an adapter that ends a cancelled prompt with its price. The pause waits for that end, and
/// the goal's spend stays measured.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_prompt_the_engine_priced_stays_measured() {
    let Some(h) = acp_harness("hang", "0.3").await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    wait_at_work(&h, &id).await;
    h.sup.pause(&id).await.unwrap();
    let g = wait_for(&h, &id, paused).await;
    assert_eq!(g.pause_reason, Some(PauseReason::Human), "{g:#?}");
    assert!((g.cost_usd - 0.3).abs() < 1e-6, "{g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::Value::Null, "{g:#?}");
}

/// Waits until the agent logged, in the middle of its first prompt.
async fn wait_at_work(h: &Harness, id: &str) {
    let logged = |h: &Harness| {
        h.sup
            .trace(id, None, 200)
            .unwrap()
            .iter()
            .any(|e| matches!(&e.event, EventKind::ToolEnded { tool, .. } if tool == "log"))
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while !logged(h) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(logged(h), "the agent is at work: {:#?}", summary(h, id));
}

/// F-039 (review round 1): a note sent while the agent is at work waits for its prompt and goes as the next one. The
/// bridge sends it as soon as the first prompt ends, so the count read at that end has a prompt under way: one that
/// is priced when it ends, not one cut short. Both prompts are priced and the goal stays measured, so a failed
/// verification would still rework on its own (the note marked the goal unmeasured).
#[tokio::test(flavor = "multi_thread")]
async fn a_note_queued_behind_a_prompt_leaves_the_spend_measured() {
    let gate = tempfile::tempdir().unwrap();
    let go = gate.path().join("go");
    let env = format!("FAKE_ACP_COST=0.3 FAKE_ACP_GATE={}", go.display());
    let Some(h) = acp_harness_env("queued", &env).await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    wait_at_work(&h, &id).await;
    assert_eq!(h.sup.steer(&id, "Go on: write done.txt").await.unwrap(), "queued");
    std::fs::write(&go, "").unwrap();
    let g = wait_for(&h, &id, in_review_or_paused).await;
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    assert!((g.cost_usd - 0.6).abs() < 1e-6, "both prompts: {g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::Value::Null, "{g:#?}");
}

/// Control, the Pi path: Pi prices a call to the model when its message ends. A run paused while the question it
/// asked after that waits on you spent nothing unpriced: the goal stays measured, and a failed verification after
/// the resume still reworks on its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_pi_run_paused_on_its_question_stays_measured() {
    let h = harness("ask_then_fail", &[]).await;
    let id = create(&h, contract(5.0, 8.0)).await;
    wait_question(&h, &id).await;
    h.sup.pause(&id).await.unwrap();
    wait_for(&h, &id, paused).await;
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 3 && in_review_or_paused(g)).await;
    assert_eq!((g.state, g.run_no), (LifecycleState::InReview, 3), "an automatic rework: {g:#?}");
    assert_eq!(field(&g, "cost_unmeasured"), serde_json::Value::Null, "{g:#?}");
}

/// F-039 (review round 1): a saved session the agent cannot load, after it reported what that session had spent.
/// That figure is not the new session's: run 2's new session spends $1.20 (two prompts) and all of it counts.
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_session_that_does_not_load_does_not_hide_the_new_sessions_spend() {
    let env = "FAKE_ACP_COST=0.6 FAKE_ACP_LOAD=fail FAKE_ACP_RESTORE=1.2";
    let Some(h) = acp_harness_env("idle", env).await else { return };
    let id = create(&h, contract(5.0, 8.0)).await;
    let g = wait_for(&h, &id, paused).await;
    assert!((g.cost_usd - 1.2).abs() < 1e-6, "run 1: {g:#?}");
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.run_no >= 2 && paused(g)).await;
    assert_eq!(g.pause_reason, Some(PauseReason::IdleWithoutSubmit), "{g:#?}");
    assert!((g.cost_usd - 2.4).abs() < 1e-6, "run 2's new session counts: {g:#?}");
}

/// F-039 (review round 1): Tower is killed (no shutdown) while a run goes on. Nothing read what the run spent after
/// the last count; the next Tower recovers the goal with its spend not shown as measured.
#[test]
fn a_run_cut_short_by_a_forced_quit_is_not_shown_as_measured() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root);
    let root1 = root.clone();
    let id = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let id = rt.block_on(async move {
            let sup = start(&root1, "hold", &[]).await;
            let id = create_in(&sup, &repo, contract(5.0, 8.0)).await;
            let deadline = Instant::now() + Duration::from_secs(90);
            while !(summary_of(&sup, &id).state == LifecycleState::Running && summary_of(&sup, &id).needs_you > 0) {
                assert!(Instant::now() < deadline, "the run never asked: {:#?}", summary_of(&sup, &id));
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            id
            // Dropped without `shutdown`: nothing is paused or read.
        });
        // Every task stops where it is and the engine is killed with it.
        rt.shutdown_timeout(Duration::from_secs(10));
        id
    })
    .join()
    .unwrap();

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let sup = start(&root, "hold", &[]).await;
        let g = summary_of(&sup, &id);
        assert_eq!(field(&g, "cost_unmeasured"), serde_json::json!(true), "{g:#?}");
        sup.shutdown().await;
    });
}
