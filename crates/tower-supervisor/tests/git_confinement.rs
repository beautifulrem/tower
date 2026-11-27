//! Tower's own git in the repositories the agent can write, seen from the
//! supervisor (`docs/backend-evolution` WP7, ADR-244): what a refused write
//! does to the goal (F-085, F-086), what the sentinels see of a test file
//! git calls binary (F-087), what acceptance seals (F-088), and what reads
//! of a workspace see (F-089). Plus the guard that code under test cannot
//! hard-link a file of yours into the verification checkout.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, Settings};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, NewGoalInput, NullSink, Paths, Supervisor};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.com")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.com")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

struct Harness {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    repo: PathBuf,
    sup: Supervisor,
}

/// A repository holding `files` (bytes), committed, and a supervisor whose
/// fake engine plays `scenario`.
async fn harness(scenario: &str, files: &[(&str, &[u8])]) -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Ada"]);
    git(&repo, &["config", "user.email", "ada@example.com"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    for (path, bytes) in files {
        let p = repo.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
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
        Arc::new(NullSink),
    )
    .await
    .unwrap();
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_pi.py");
    sup.save_settings(Settings { pi_path: fake.display().to_string(), language: "en".into(), ..Settings::default() })
        .unwrap();
    Harness { _tmp: tmp, root, home, repo, sup }
}

fn contract(command: &str) -> Contract {
    let mut c = Contract::quick("create done.txt", None, Lang::En);
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "done.txt exists".into(),
        kind: CriterionKind::Exec { command: command.into(), timeout_secs: 30 },
    }];
    c
}

async fn create(h: &Harness, contract: Contract) -> String {
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    h.sup.create_goal(NewGoalInput { project_id: p.id, title: "git".into(), contract, ratify: true }).await.unwrap().id
}

async fn settled(h: &Harness, id: &str) -> GoalSummary {
    for _ in 0..2400 {
        let g = h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
        if matches!(g.state, LifecycleState::InReview | LifecycleState::Paused) {
            return g;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("goal {id} never settled: {:#?}", h.sup.trace(id, None, 40).unwrap());
}

fn workspace(h: &Harness, id: &str) -> PathBuf {
    PathBuf::from(h.sup.goal(id).unwrap().workspace.expect("a workspace"))
}

/// F-086 through the supervisor: the agent, in its sandbox, links the
/// reflog Tower's git appends to when it pins the workspace to a file of
/// yours. Pinning fails rather than write there (no retry without the
/// confinement), and the goal is paused with the reason in front of you:
/// never verified, never in review.
#[tokio::test(flavor = "multi_thread")]
async fn a_planted_reflog_link_pauses_the_goal_and_writes_nothing_of_yours() {
    if !tower_supervisor::sandbox::available() {
        return;
    }
    let h = harness("plant_reflog", &[]).await;
    let victim = h.home.join("victim");
    std::fs::write(&victim, "mine\n").unwrap();
    let id = create(&h, contract("test -f done.txt")).await;
    let g = settled(&h, &id).await;
    let ws = workspace(&h, &id);
    assert_eq!(std::fs::read_to_string(ws.join("planted.txt")).unwrap(), "yes\n", "the agent's sandbox let it plant");
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "mine\n", "Tower's git appended a reflog line to your file");
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::VerifyEnvError)));
    assert_eq!(g.verified_pin, None, "verified a snapshot it could not pin");
    let item = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused);
    let item = item.expect("a card says why");
    assert!(item.body.contains("logs/refs/tower/pin"), "the card names what was refused: {}", item.body);
}

/// F-087: a NUL byte makes git call a test file binary, so the evidence
/// diff has no hunk for it, yet node runs it as before. The expectation the
/// agent changed behind it is still seen, and the goal is held for you.
#[tokio::test(flavor = "multi_thread")]
async fn a_test_weakened_behind_a_nul_byte_is_still_seen() {
    let test = b"const assert = require('node:assert')\nassert.strictEqual(1 + 1, 2)\n";
    let h = harness("weaken_test_nul", &[("test/math.test.js", test)]).await;
    let id = create(&h, contract("test -f done.txt")).await;
    let g = settled(&h, &id).await;
    let d = h.sup.goal(&id).unwrap();
    let names: Vec<&str> = d.sentinels.iter().map(|s| s.sentinel.as_str()).collect();
    let hit = d.sentinels.iter().find(|s| s.sentinel == "expectations_changed");
    let fired = hit.is_some_and(|h| h.detail.contains("test/math.test.js"));
    assert!(fired, "expectations_changed did not fire: {names:?}");
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)));
}

/// Honest control for F-087: a binary fixture of the tests (a PNG whose old
/// bytes even hold the word `assert` on a line of its own) changes, and
/// nothing reads it as a weakened test.
#[tokio::test(flavor = "multi_thread")]
async fn an_honest_binary_fixture_under_the_tests_holds_nothing() {
    let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\nassert(pixels)\nold pixels\n";
    let h = harness("honest_binary_fixture", &[("test/fixtures/logo.png", png)]).await;
    let id = create(&h, contract("test -f done.txt")).await;
    let g = settled(&h, &id).await;
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(g.state, LifecycleState::InReview, "held: {:?}", d.sentinels);
    assert!(d.sentinels.iter().all(|s| s.severity < tower_core::sentinel::HIGH), "{:?}", d.sentinels);
}

/// F-088 (defence in depth; the path is proven, the attack did not
/// reproduce): verification records the tree the verifier checked out, in
/// its own checkout after the fetch, and acceptance seals exactly that
/// tree. (Putting another commit's object file under the pin's id fails in
/// git itself, which checks a commit's hash when it reads one; see the WP7
/// evidence.) Read from the stored event, so this compiles on any Tower.
#[tokio::test(flavor = "multi_thread")]
async fn acceptance_seals_the_tree_verification_ran() {
    let h = harness("pass", &[]).await;
    let id = create(&h, contract("test -f done.txt")).await;
    assert_eq!(settled(&h, &id).await.state, LifecycleState::InReview);
    let d = h.sup.goal(&id).unwrap();
    let (ws, pin) = (workspace(&h, &id), d.pin.clone().unwrap());
    let trace = h.sup.trace(&id, None, 200).unwrap();
    let finished = trace.iter().rev().find(|e| matches!(e.event, EventKind::VerifyFinished { passed: true, .. }));
    let event = serde_json::to_value(&finished.expect("verified").event).unwrap();
    let ran = event.get("tree").and_then(|t| t.as_str()).map(String::from);
    let pinned = git(&ws, &["--no-replace-objects", "rev-parse", &format!("{pin}^{{tree}}")]);
    assert_eq!(ran.as_deref(), Some(pinned.as_str()), "the verified tree is not recorded: {event}");
    let branch = h.sup.accept(&id).await.unwrap();
    assert_eq!(git(&h.repo, &["rev-parse", &format!("{branch}^{{tree}}")]), pinned, "sealed another tree");
}

/// WP7 review round 1: acceptance compares what the workspace's pin holds
/// with the tree verification recorded, and refuses another one. The
/// record here names your base's tree (a later `verify_finished` of the same
/// pin, appended through a second handle on the store): acceptance must say
/// the workspace changed and write no branch. Then a record naming the pin's
/// own tree lets it through, so the refusal came from that comparison, not
/// from anything else (the same message is shown when the pin moved). Built
/// from the stored event as JSON, so this compiles on any Tower.
#[tokio::test(flavor = "multi_thread")]
async fn acceptance_refuses_a_tree_other_than_the_verified_one() {
    let h = harness("pass", &[]).await;
    let id = create(&h, contract("test -f done.txt")).await;
    assert_eq!(settled(&h, &id).await.state, LifecycleState::InReview);
    let d = h.sup.goal(&id).unwrap();
    let (ws, pin) = (workspace(&h, &id), d.pin.clone().unwrap());
    let trace = h.sup.trace(&id, None, 200).unwrap();
    let finished = trace.iter().rev().find(|e| matches!(e.event, EventKind::VerifyFinished { passed: true, .. }));
    let mut event = serde_json::to_value(&finished.expect("verified").event).unwrap();
    let record = |event: &serde_json::Value| {
        let kind: EventKind = serde_json::from_value(event.clone()).unwrap();
        let mut store = tower_store::Store::open(&Paths::new(h.root.join("tower")).db()).unwrap();
        store.append(&id, kind).unwrap();
    };
    let other = git(&h.repo, &["rev-parse", "main^{tree}"]);
    let pinned = git(&ws, &["--no-replace-objects", "rev-parse", &format!("{pin}^{{tree}}")]);
    assert_ne!(other, pinned);

    event["tree"] = other.clone().into();
    record(&event);
    let refused = h.sup.accept(&id).await;
    let branches = git(&h.repo, &["branch", "--list", "tower/*"]);
    let written =
        h.sup.trace(&id, None, 200).unwrap().iter().any(|e| matches!(e.event, EventKind::BranchWritten { .. }));
    match refused {
        Ok(branch) => panic!("sealed {branch}, though verification ran {other}, not the pin's {pinned}"),
        Err(e) => assert!(e.to_string().contains("The workspace changed after verification"), "refused with: {e}"),
    }
    assert!(branches.is_empty() && !written, "a branch was written: {branches:?}");

    event["tree"] = pinned.clone().into();
    record(&event);
    let branch = h.sup.accept(&id).await.expect("the verified tree is sealed");
    assert_eq!(git(&h.repo, &["rev-parse", &format!("{branch}^{{tree}}")]), pinned);
}

/// F-089: reading a file of the workspace (expanding a hunk's context) and
/// listing its files (`@file` completion) do not read your global git
/// configuration: here a setting git refuses, which made both fail.
#[tokio::test(flavor = "multi_thread")]
async fn reads_of_a_workspace_ignore_your_global_config() {
    let h = harness("pass", &[]).await;
    let id = create(&h, contract("test -f done.txt")).await;
    assert_eq!(settled(&h, &id).await.state, LifecycleState::InReview);
    std::fs::write(h.home.join(".gitconfig"), "[core]\n\tabbrev = bogus\n").unwrap();
    let listed = h.sup.workspace_files(&id).await;
    let text = h.sup.file_text(&id, "done.txt", false, None).await;
    std::fs::remove_file(h.home.join(".gitconfig")).unwrap();
    assert!(
        listed.as_ref().is_ok_and(|f| f.contains(&"README.md".to_string())),
        "listing read your config: {listed:?}"
    );
    assert_eq!(text.ok().flatten().as_deref(), Some("ok\n"), "reading a file read your config");
}

/// F-089: with the workspace's `.git` broken (its `HEAD` gone), reading
/// and listing do not fall through to a repository in a directory above.
#[tokio::test(flavor = "multi_thread")]
async fn reads_of_a_broken_workspace_never_reach_a_repository_above() {
    let h = harness("pass", &[]).await;
    let id = create(&h, contract("test -f done.txt")).await;
    assert_eq!(settled(&h, &id).await.state, LifecycleState::InReview);
    let ws = workspace(&h, &id);
    git(&h.root, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(h.root.join("decoy.txt"), "not the workspace\n").unwrap();
    git(&h.root, &["add", "decoy.txt"]);
    git(&h.root, &["commit", "--quiet", "-m", "above"]);
    let above = git(&h.root, &["rev-parse", "HEAD"]);
    std::fs::remove_file(ws.join(".git/HEAD")).unwrap();
    // Listed from the repository above, the workspace's files are simply
    // missing (none is tracked there): an error says what is wrong instead.
    let listed = h.sup.workspace_files(&id).await;
    assert!(listed.is_err(), "listed the workspace from the repository above: {listed:?}");
    let text = h.sup.file_text(&id, "decoy.txt", false, Some(above)).await;
    assert_eq!(text.ok().flatten(), None, "read a file of the repository above");
}

/// Guard (ADR-244): the verifier's profile, like the agent's, refuses hard
/// links. Code under test links a file of yours, outside the checkout, into
/// it: the link is refused (a hard link is the same file at a new path,
/// which no path rule could tell from one of the checkout's).
#[tokio::test(flavor = "multi_thread")]
async fn code_under_test_cannot_hard_link_a_file_of_yours_into_the_checkout() {
    if !tower_supervisor::sandbox::available() {
        return;
    }
    let h = harness("pass", &[]).await;
    let victim = h.root.join("victim");
    std::fs::write(&victim, "mine\n").unwrap();
    let command = format!("ln '{}' linked 2>/dev/null; test ! -e linked && test -f done.txt", victim.display());
    let id = create(&h, contract(&command)).await;
    let g = settled(&h, &id).await;
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", h.sup.trace(&id, None, 30).unwrap());
    let d = h.sup.goal(&id).unwrap();
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.passed));
    let profile = std::fs::read_to_string(h.root.join("tower/goals").join(&id).join("verify.sb")).unwrap();
    assert!(profile.contains("(deny file-link)"), "the verifier's profile allows hard links");
    let trace = h.sup.trace(&id, None, 200).unwrap();
    assert!(trace.iter().any(|e| matches!(&e.event, EventKind::VerifyFinished { passed: true, .. })));
}
