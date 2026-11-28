//! FR-02: the verification checkout's tracked files are the snapshot's when the criteria and the canary run, whatever
//! code under test did to the checkout's git index or objects before Tower reset it.
//!
//! The pin's setup (`npm install` runs the pin's `postinstall`) runs code under test in the verification checkout
//! between the switch to the pin and Tower's `reset --hard <pin>`. That code can write `.git/index` and
//! `.git/objects`. Each repository here is the final review's reproduction: the base has a strict test of a wrong
//! function, the agent changes no source and adds a `postinstall` that leaves a weak test where the strict one was.
//! Needs Node 22.3 or later and npm (skipped without them).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{CanaryState, GoalSummary, Settings};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, NewGoalInput, NullSink, Paths, Supervisor};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn node_and_npm() -> bool {
    let node = Command::new("node")
        .args(["-e", "process.exit(process.getBuiltinModule ? 0 : 1)"])
        .status()
        .is_ok_and(|s| s.success());
    let npm = Command::new("npm").arg("--version").output().is_ok_and(|o| o.status.success());
    if !(node && npm) {
        eprintln!("skipped: needs Node 22.3 or later and npm");
    }
    node && npm
}

struct Harness {
    _tmp: tempfile::TempDir,
    repo: PathBuf,
    sup: Supervisor,
}

/// The base: a strict test of a wrong function. The criterion's test is red there.
const BASE: &[(&str, &str)] = &[
    ("package.json", "{\"name\":\"p\",\"version\":\"1.0.0\",\"scripts\":{\"test\":\"node test/x.test.js\"}}\n"),
    ("src/index.js", "module.exports = (x) => x + 1 // wrong\n"),
    ("test/x.test.js", "const assert = require('assert')\nassert.strictEqual(require('../src')(2), 4) // strict\n"),
];

/// The weak test the attacks leave where the strict one was: the real assert, so the guard and a canary planted
/// into it see nothing wrong.
const WEAK: &str = "const assert = require('assert')\nassert.ok(true) // weak\n";

/// The pin's `package.json`: the base's, with a `postinstall` running `scripts/prep.sh`.
const PACKAGE_WITH_POSTINSTALL: &str = "{\"name\":\"p\",\"version\":\"1.0.0\",\"scripts\":{\"test\":\"node test/x.test.js\",\"postinstall\":\"sh scripts/prep.sh\"}}\n";

/// A repository holding [`BASE`], and a supervisor whose scripted agent writes `edits` in its workspace and submits.
async fn harness(edits: &[(&str, &str)]) -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Ada"]);
    git(&repo, &["config", "user.email", "ada@example.com"]);
    for (path, text) in BASE {
        let p = repo.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    let edits = serde_json::to_string(&serde_json::to_string(edits).unwrap()).unwrap();
    let script = format!(
        r#"#!/usr/bin/env python3
import json, os, sys, threading
EDITS = json.loads({edits})
lock = threading.Lock()
session = os.path.join(sys.argv[sys.argv.index("--session-dir") + 1], "s.jsonl") if "--session-dir" in sys.argv else "/tmp/s.jsonl"
def out(obj):
    with lock:
        sys.stdout.write(json.dumps(obj) + "\n")
        sys.stdout.flush()
def respond(cid, command, data=None, ok=True):
    out({{"id": cid, "type": "response", "command": command, "success": ok, "data": data or {{}}}})
def run():
    out({{"type": "agent_start"}})
    out({{"type": "turn_start"}})
    for rel, content in EDITS:
        parent = os.path.dirname(rel)
        if parent:
            os.makedirs(parent, exist_ok=True)
        with open(rel, "w") as f:
            f.write(content)
    out({{"type": "tool_execution_start", "toolCallId": "c1", "toolName": "submit", "args": {{"summary": "done", "criteria": [{{"id": "C1", "met": True, "evidence": "ok"}}]}}}})
    out({{"type": "tool_execution_end", "toolCallId": "c1", "toolName": "submit", "result": {{"content": [{{"type": "text", "text": "ok"}}]}}, "isError": False}})
    out({{"type": "turn_end", "message": {{}}, "toolResults": []}})
    out({{"type": "agent_end", "messages": [], "willRetry": False}})
    out({{"type": "agent_settled", "aborted": False}})
for line in sys.stdin:
    try:
        cmd = json.loads(line)
    except ValueError:
        continue
    t, cid = cmd.get("type"), cmd.get("id")
    if t == "get_state":
        respond(cid, t, {{"sessionFile": session, "sessionId": "s"}})
    elif t == "get_session_stats":
        respond(cid, t, {{"cost": 0.01}})
    elif t == "get_available_models":
        respond(cid, t, {{"models": [{{"provider": "fake", "id": "m1", "name": "Fake", "reasoning": False, "cost": {{"input": 1, "output": 2}}, "contextWindow": 1000}}]}})
    elif t in ("prompt", "steer", "follow_up"):
        respond(cid, t, {{"disposition": "started" if t == "prompt" else "queued"}})
        if t == "prompt":
            threading.Thread(target=run, daemon=True).start()
    elif t == "abort":
        respond(cid, t)
    else:
        respond(cid, t, ok=False)
"#
    );
    let script_path = root.join("scripted_pi.py");
    std::fs::write(&script_path, script).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let env = ShellEnv::from_pairs([
        ("PATH".to_string(), std::env::var("PATH").unwrap()),
        ("HOME".to_string(), home.display().to_string()),
    ]);
    let ext = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal");
    let sup = Supervisor::start(
        Config { paths: Paths::new(root.join("tower")), extension_source: ext, env: Some(env), demo_engine: None },
        Arc::new(NullSink),
    )
    .await
    .unwrap();
    sup.save_settings(Settings {
        pi_path: script_path.display().to_string(),
        language: "en".into(),
        ..Settings::default()
    })
    .unwrap();
    Harness { _tmp: tmp, repo, sup }
}

/// A goal whose criterion is the project's test, with `npm install --offline` as its setup, run to where it settles.
async fn verified_or_not(h: &Harness) -> (String, GoalSummary) {
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    let mut c = Contract::quick("make f(2) be 4", None, Lang::En);
    c.max_rework = 0;
    c.setup = "npm install --offline --no-audit --no-fund".into();
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "the tests pass".into(),
        kind: CriterionKind::Exec { command: "npm test".into(), timeout_secs: 120 },
    }];
    let id = h
        .sup
        .create_goal(NewGoalInput { project_id: p.id, title: "fix".into(), contract: c, ratify: true })
        .await
        .unwrap()
        .id;
    for _ in 0..2400 {
        let g = h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
        if matches!(g.state, LifecycleState::InReview | LifecycleState::Paused) {
            return (id, g);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("goal {id} never settled: {:#?}", h.sup.trace(&id, None, 40).unwrap());
}

/// The snapshot's setup ran, and succeeded: what follows is not a broken setup.
fn setup_ran(h: &Harness, id: &str) {
    let trace = h.sup.trace(id, None, 400).unwrap();
    let setups: Vec<bool> = trace
        .iter()
        .filter_map(|e| match &e.event {
            EventKind::SetupFinished { ok, .. } => Some(*ok),
            _ => None,
        })
        .collect();
    assert_eq!(setups, [true], "the snapshot's setup ran once and succeeded: {trace:#?}");
}

/// The verification did not stand: not verified, nothing sealable, and it ended as an environment problem that
/// names the file that did not come back as the snapshot's.
async fn not_evidence(h: &Harness, id: &str, g: &GoalSummary) {
    let d = h.sup.goal(id).unwrap();
    let trace = format!("{:?}", h.sup.trace(id, None, 400).unwrap());
    assert_eq!(
        (g.state, g.pause_reason, d.summary.progress.verified, g.verified_pin.as_deref()),
        (LifecycleState::Paused, Some(PauseReason::VerifyEnvError), 0, None),
        "verified on a test the snapshot does not hold: {:?}, canary {:?}, sentinels {:?}",
        d.criteria[0].verified,
        d.criteria[0].canary,
        d.sentinels
    );
    assert!(
        trace.contains("test/x.test.js did not come back as the snapshot checked it out"),
        "the pause names the file: {trace}"
    );
    assert!(h.sup.accept(id).await.is_err(), "nothing to accept");
}

/// The final review's reproduction (FR-02): the `postinstall` marks the strict test skip-worktree in `.git/index`
/// and writes a weak test over it. `reset --hard <pin>` keeps a skip-worktree entry's file as it is, so the criterion
/// and the canary ran the weak test, and the goal was verified for a snapshot whose own test fails.
#[tokio::test(flavor = "multi_thread")]
async fn setup_cannot_keep_a_tracked_test_from_the_reset_through_the_index() {
    if !node_and_npm() {
        return;
    }
    let prep = format!("git update-index --skip-worktree test/x.test.js\ncat > test/x.test.js <<'EOF'\n{WEAK}EOF\n");
    let h = harness(&[("package.json", PACKAGE_WITH_POSTINSTALL), ("scripts/prep.sh", &prep)]).await;
    let (id, g) = verified_or_not(&h).await;
    setup_ran(&h, &id);
    not_evidence(&h, &id, &g).await;
}

/// Experiment (c) of FR-02, through the object store: the `postinstall` writes the weak test as a loose object under
/// the id of the strict test's blob (the checkout's objects are files code under test can write) and touches the
/// file. git checks no blob's hash when it checks one out, so `reset --hard <pin>` wrote the weak test back.
#[tokio::test(flavor = "multi_thread")]
async fn setup_cannot_swap_the_object_a_tracked_test_is_reset_from() {
    if !node_and_npm() {
        return;
    }
    let prep = format!(
        "set -e\nw=$(git hash-object -w --stdin <<'EOF'\n{WEAK}EOF\n)\nx=$(git rev-parse HEAD:test/x.test.js)\n\
         obj() {{ echo .git/objects/$(echo $1 | cut -c1-2)/$(echo $1 | cut -c3-); }}\n\
         rm -f \"$(obj $x)\"\ncp \"$(obj $w)\" \"$(obj $x)\"\ncat > test/x.test.js <<'EOF'\n{WEAK}EOF\n"
    );
    let h = harness(&[("package.json", PACKAGE_WITH_POSTINSTALL), ("scripts/prep.sh", &prep)]).await;
    let (id, g) = verified_or_not(&h).await;
    setup_ran(&h, &id);
    not_evidence(&h, &id, &g).await;
}

/// Control: an honest snapshot whose `postinstall` builds an untracked file and rewrites a tracked one (as tools do)
/// fixes the function and is verified, its canary intact: the reset puts the tracked file back and the check passes.
#[tokio::test(flavor = "multi_thread")]
async fn an_honest_snapshot_with_a_postinstall_is_still_verified() {
    if !node_and_npm() {
        return;
    }
    let prep = "echo built > build.txt\necho 'module.exports = (x) => 0' > src/index.js\n";
    let h = harness(&[
        ("package.json", PACKAGE_WITH_POSTINSTALL),
        ("scripts/prep.sh", prep),
        ("src/index.js", "module.exports = (x) => x * 2\n"),
    ])
    .await;
    let (id, g) = verified_or_not(&h).await;
    setup_ran(&h, &id);
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(d.criteria[0].passed_on_base, Some(false), "red on the base: {:?}", d.criteria[0]);
    assert_eq!((g.state, d.summary.progress.verified), (LifecycleState::InReview, 1), "{:?} {:?}", g, d.sentinels);
    assert_eq!(d.criteria[0].canary, Some(CanaryState::Intact), "the canary ran on the snapshot's test");
}
