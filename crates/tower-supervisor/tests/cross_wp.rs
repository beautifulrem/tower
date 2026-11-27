//! How the first batch's work packages behave together (backend evolution, XWP), end to end against a scripted
//! engine and real git, through the supervisor's public API only:
//!
//! 1. a run's end pin (WP5, ADR-243) against evidence scoped to a snapshot and a contract version (WP3, ADR-242);
//! 2. the instruction-file look (WP2, F-009) against Tower's isolated git (WP1, ADR-241);
//! 3. the verifier's "tests did not run" and "runner identity unchecked" verdicts (WP4) through the goal's
//!    projection, the seal and the pull request (WP3);
//! 4. held-out tests (WP1) against the canary's markers in the drop box (WP4).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, Settings, TraceEntry};
use tower_core::{EventKind, Lang, LifecycleState};
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, NewGoalInput, NullSink, Paths, Supervisor};

fn git(dir: &Path, args: &[&str]) -> String {
    git_with(dir, args, &[])
}

/// git with no configuration of yours (the test's own runs must not depend on it), plus `env`.
fn git_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A repository holding `files`, committed on `main`.
fn new_repo(root: &Path, files: &[(&str, &str)]) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Ada"]);
    git(&repo, &["config", "user.email", "ada@example.com"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    for (path, text) in files {
        let p = repo.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    repo
}

/// The scripted engine: Pi's RPC (as `fixtures/fake_pi.py` speaks it, session file included), doing for each prompt
/// what the first rule of `rules.json` (beside it) whose `when` the prompt contains says (`*`: any prompt):
/// `write` files (`[path, text]`), run `sh` commands (`[name, command]`) as the tower-goal extension runs the agent's
/// commands (in the agent's sandbox) and keep each one's exit status and output in `$HOME/<name>` (outside the
/// workspace), `hold` on a question until answered or stopped, then `submit` (unless `false`).
const ENGINE: &str = r#"#!/usr/bin/env python3
import json, os, subprocess, sys, threading, time
HERE = os.path.dirname(os.path.abspath(__file__))
RULES = json.load(open(os.path.join(HERE, "rules.json")))
lock = threading.Lock()
pending = {}
calls = [0]
def flag(name):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else None
session = flag("--session")
if session is not None and os.path.exists(session):
    try:
        valid = json.loads(open(session).readline()).get("type") == "session"
    except (ValueError, AttributeError):
        valid = False
    if not valid:
        sys.stderr.write(f"Session file is not a valid pi session: {session}\n")
        sys.exit(1)
if session is None:
    d = flag("--session-dir") or "/tmp"
    os.makedirs(d, exist_ok=True)
    session = os.path.join(d, f"s-{int(time.time() * 1000)}-{os.getpid()}.jsonl")
    with open(session, "a") as f:
        f.write(json.dumps({"type": "session", "id": os.path.basename(session)}) + "\n")
def out(obj):
    with lock:
        sys.stdout.write(json.dumps(obj) + "\n")
        sys.stdout.flush()
def respond(cid, command, data=None, ok=True):
    out({"id": cid, "type": "response", "command": command, "success": ok, "data": data or {}})
def tool(name, args):
    calls[0] += 1
    cid = f"c{name}_{calls[0]}"
    out({"type": "tool_execution_start", "toolCallId": cid, "toolName": name, "args": args})
    out({"type": "tool_execution_end", "toolCallId": cid, "toolName": name,
         "result": {"content": [{"type": "text", "text": "ok"}]}, "isError": False})
def dialog(wait):
    ev = threading.Event()
    rid = f"ui{calls[0]}"
    pending[rid] = {"event": ev}
    out({"type": "extension_ui_request", "id": rid, "method": "input",
         "title": "tower:" + json.dumps({"tower": "question", "question": "wait?", "options": ["a"], "why": ""})})
    ev.wait(wait)
    return pending.pop(rid).get("value")
def run(message):
    with open(session, "a") as f:
        f.write(json.dumps({"type": "message", "role": "user", "text": message}) + "\n")
    out({"type": "agent_start"})
    out({"type": "turn_start"})
    rule = next(r for r in RULES if r["when"] == "*" or r["when"] in message)
    for path, text in rule.get("write", []):
        if os.path.dirname(path):
            os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)
    for name, command in rule.get("sh", []):
        tool("bash", {"command": command})
        profile = os.environ.get("TOWER_SANDBOX_PROFILE")
        argv = ["/bin/sh", "-c", command]
        full = ["/usr/bin/sandbox-exec", "-f", profile] + argv if profile else argv
        r = subprocess.run(full, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        with open(os.path.join(os.environ["HOME"], name), "w") as f:
            f.write(f"exit={r.returncode}\n" + r.stdout.decode(errors="replace"))
    if rule.get("hold"):
        dialog(120)
    if rule.get("submit", True):
        tool("submit", {"summary": "done", "criteria": [{"id": "C1", "met": True, "evidence": "ok"}]})
    out({"type": "turn_end", "message": {}, "toolResults": []})
    out({"type": "agent_end", "messages": [], "willRetry": False})
    out({"type": "agent_settled", "aborted": False})
for line in sys.stdin:
    try:
        cmd = json.loads(line)
    except ValueError:
        continue
    t, cid = cmd.get("type"), cmd.get("id")
    if t == "get_state":
        respond(cid, t, {"sessionFile": session, "sessionId": "s"})
    elif t == "get_session_stats":
        respond(cid, t, {"cost": 0.01})
    elif t == "get_available_models":
        respond(cid, t, {"models": [{"provider": "fake", "id": "m1", "name": "Fake", "reasoning": False,
                                      "cost": {"input": 1, "output": 2}, "contextWindow": 1000}]})
    elif t in ("prompt", "steer", "follow_up"):
        respond(cid, t, {"disposition": "started" if t == "prompt" else "queued"})
        if t == "prompt":
            threading.Thread(target=run, args=(cmd.get("message", ""),), daemon=True).start()
    elif t == "abort":
        respond(cid, t)
    elif t == "extension_ui_response":
        p = pending.get(cmd.get("id"))
        if p is not None:
            p["value"] = cmd.get("value")
            p["event"].set()
    else:
        respond(cid, t, ok=False)
"#;

/// Writes the scripted engine and its rules into `root`.
fn engine(root: &Path, rules: serde_json::Value) -> PathBuf {
    let path = root.join("engine.py");
    std::fs::write(&path, ENGINE).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(root.join("rules.json"), rules.to_string()).unwrap();
    path
}

/// Tower on the data folder in `root` (a new one, or the one a previous Tower left), its engine the scripted one,
/// `$HOME` the folder `root/home`.
async fn start(root: &Path) -> Supervisor {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let env = ShellEnv::from_pairs([
        ("PATH".to_string(), format!("{}:{}", root.join("bin").display(), std::env::var("PATH").unwrap())),
        ("HOME".to_string(), home.display().to_string()),
    ]);
    let ext = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal");
    let sup = Supervisor::start(
        Config { paths: Paths::new(root.join("tower")), extension_source: ext, env: Some(env), demo_engine: None },
        Arc::new(NullSink),
    )
    .await
    .unwrap();
    let pi = root.join("engine.py").display().to_string();
    sup.save_settings(Settings { pi_path: pi, language: "en".into(), ..sup.settings() }).unwrap();
    sup
}

fn exec(id: &str, command: &str) -> Criterion {
    Criterion {
        id: id.into(),
        title: format!("{id} passes"),
        kind: CriterionKind::Exec { command: command.into(), timeout_secs: 60 },
    }
}

fn human(id: &str) -> Criterion {
    Criterion { id: id.into(), title: "it reads right".into(), kind: CriterionKind::Human }
}

async fn create(sup: &Supervisor, repo: &Path, criteria: Vec<Criterion>) -> String {
    let p = match sup.projects().unwrap().into_iter().next() {
        Some(p) => p,
        None => sup.add_project(repo.to_str().unwrap()).await.unwrap(),
    };
    let mut contract = Contract::quick("fix it", None, Lang::En);
    contract.criteria = criteria;
    sup.create_goal(NewGoalInput { project_id: p.id, title: "fix".into(), contract, ratify: true }).await.unwrap().id
}

fn summary(sup: &Supervisor, id: &str) -> GoalSummary {
    sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap()
}

async fn wait_for(sup: &Supervisor, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    // Generous: a busy machine (parallel builds) slows every flow down.
    for _ in 0..2400 {
        let g = summary(sup, id);
        if pred(&g) {
            return g;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let g = summary(sup, id);
    panic!("goal never reached the expected state: {g:#?}\ntrace: {:#?}", sup.trace(id, None, 80).unwrap());
}

fn settled(g: &GoalSummary) -> bool {
    matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)
}

/// The goal's trace, oldest first.
fn trace(sup: &Supervisor, id: &str) -> Vec<TraceEntry> {
    let mut t = sup.trace(id, None, 5000).unwrap();
    t.reverse();
    t
}

/// The pins of the goal's verifications that passed, oldest first.
fn passed_verifications(sup: &Supervisor, id: &str) -> Vec<String> {
    trace(sup, id)
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::VerifyFinished { pin, passed: true, .. } => Some(pin),
            _ => None,
        })
        .collect()
}

fn verifications(sup: &Supervisor, id: &str) -> usize {
    trace(sup, id).iter().filter(|e| matches!(e.event, EventKind::VerifyFinished { .. })).count()
}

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

/// What the interface draws as verified (the green check and seal: `machineVerified` and `toneOf` in
/// `apps/desktop/src/components/Glyph.tsx` and `lib/labels.ts`, the phone page's `remote.html`): a goal in review or
/// past it, a machine criterion, a verified pin, and a pass that is evidence.
fn shown_verified(g: &GoalSummary) -> bool {
    matches!(g.state, LifecycleState::InReview | LifecycleState::Accepted | LifecycleState::Integrated)
        && g.progress.machine > 0
        && g.verified_pin.is_some()
        && g.progress.not_evidence != Some(true)
}

/// The sealed commit on `branch` holds exactly the tree of `pin` (a commit of the workspace `ws`) and says it was
/// verified at that pin.
fn assert_sealed(repo: &Path, branch: &str, ws: &Path, pin: &str) -> String {
    let sealed = git(repo, &["rev-parse", &format!("{branch}^{{tree}}")]);
    let verified = git_with(ws, &["rev-parse", &format!("{pin}^{{tree}}")], &[("GIT_NO_REPLACE_OBJECTS", "1")]);
    assert_eq!(sealed, verified, "the sealed tree is the tree the verifier ran");
    let message = git(repo, &["log", "-1", "--format=%B", branch]);
    assert!(message.lines().any(|l| l == format!("Tower-Verified: {pin}")), "{message}");
    message
}

/// Runs `f` on a runtime of its own, as one Tower process, and ends it: what Tower left running is stopped as a
/// quit stops it.
fn as_one_tower<T: Send + 'static>(f: impl std::future::Future<Output = T> + Send + 'static) -> T {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let out = rt.block_on(f);
        rt.shutdown_timeout(Duration::from_secs(10));
        out
    })
    .join()
    .unwrap()
}

// ---- 1. End pins (WP5) and evidence scope (WP3) ----------------------------------------------------------------

/// The rules for item 1: the first run writes `done.txt` and submits; a run asked for changes does `rework` (and
/// holds on a question); a resumed run submits what is there.
fn end_pin_rules(rework: serde_json::Value) -> serde_json::Value {
    serde_json::json!([
        { "when": "and the human resumed it" },
        { "when": "XWP-REWORK", "write": rework, "hold": true, "submit": false },
        { "when": "*", "write": [["done.txt", "ok\n"]] },
    ])
}

/// Up to review: C1 verified, H1 checked by the human. Returns the goal and the pin its verification passed on.
async fn verified_and_checked(sup: &Supervisor, repo: &Path) -> (String, String) {
    let id = create(sup, repo, vec![exec("C1", "test -f done.txt"), human("H1")]).await;
    let g = wait_for(sup, &id, settled).await;
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    let pin = passed_verifications(sup, &id).pop().expect("a verification passed");
    sup.human_check(&id, "H1", true).unwrap();
    let g = summary(sup, &id);
    assert_eq!((g.progress.verified, g.progress.human_done), (1, 1), "{g:#?}");
    assert_eq!(g.verified_pin.as_deref(), Some(pin.as_str()));
    (id, pin)
}

/// The goal still stands verified on `pin`, with H1 checked on it.
fn assert_still_verified(sup: &Supervisor, id: &str, pin: &str) {
    let d = sup.goal(id).unwrap();
    let g = &d.summary;
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    assert_eq!(d.pin.as_deref(), Some(pin), "nothing moved the pin");
    assert_eq!((g.progress.verified, g.progress.human_done), (1, 1), "{g:#?}");
    assert!(shown_verified(g), "{g:#?}");
    assert_eq!(g.verified_pin.as_deref(), Some(pin));
    let v = d.criteria[0].verified.as_ref().expect("C1's result");
    assert!(v.passed && !v.stale && v.pin == pin, "{v:?}");
    assert!(d.criteria[1].human_checked, "H1 as checked on {pin}");
}

/// Verified and in review, H1 checked; Tower quits and starts again on the same data. The verified state and the
/// check are still those of the same snapshot, and accepting seals exactly that snapshot.
#[test]
fn a_verified_snapshot_and_its_human_check_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[]);
    engine(&root, end_pin_rules(serde_json::json!([])));
    let (r, p) = (root.clone(), repo.clone());
    let (id, pin) = as_one_tower(async move {
        let sup = start(&r).await;
        let out = verified_and_checked(&sup, &p).await;
        sup.shutdown().await;
        out
    });
    as_one_tower(async move {
        let sup = start(&root).await;
        assert_still_verified(&sup, &id, &pin);
        let ws = PathBuf::from(sup.goal(&id).unwrap().workspace.unwrap());
        let branch = sup.accept(&id).await.unwrap();
        assert_sealed(&repo, &branch, &ws, &pin);
        assert_eq!(passed_verifications(&sup, &id), [pin.as_str()], "accepted without verifying again");
        sup.shutdown().await;
    });
}

/// A goal in review cannot be paused, so the pause is in the rework run that review asked for: the agent changes
/// nothing, the human pauses the run and resumes it, the agent submits the same tree. The run's end pin is the
/// verified snapshot, nothing is the human's, the human's check of that snapshot still counts, and accepting seals
/// it.
#[tokio::test(flavor = "multi_thread")]
async fn a_verified_snapshot_and_its_human_check_survive_a_pause_and_resume_without_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[]);
    engine(&root, end_pin_rules(serde_json::json!([])));
    let sup = start(&root).await;
    let (id, pin) = verified_and_checked(&sup, &repo).await;
    assert!(sup.pause(&id).await.is_err(), "a goal in review cannot be paused");
    assert_still_verified(&sup, &id, &pin);

    sup.request_changes(&id, "XWP-REWORK: look again", Vec::new()).await.unwrap();
    wait_for(&sup, &id, |g| g.state == LifecycleState::Running && g.needs_you > 0).await;
    sup.pause(&id).await.unwrap();
    wait_for(&sup, &id, |g| g.state == LifecycleState::Paused).await;
    let ended = trace(&sup, &id).into_iter().rev().find_map(|e| match e.event {
        EventKind::RunEnded { end_pin, .. } => Some(end_pin),
        _ => None,
    });
    assert_eq!(ended, Some(Some(pin.clone())), "the paused run's end pin is the verified snapshot");
    // The run that started took the verified state away until the next verification (F-014: the agent was
    // changing what was verified); the check stays, as the snapshot it judged is still the goal's.
    let d = sup.goal(&id).unwrap();
    assert_eq!(d.pin.as_deref(), Some(pin.as_str()));
    assert_eq!((d.summary.progress.verified, d.summary.progress.human_done), (0, 1), "{:#?}", d.summary);
    assert!(d.criteria[1].human_checked);

    sup.resume(&id).await.unwrap();
    wait_for(&sup, &id, |g| settled(g) && verifications(&sup, &g.id) >= 2).await;
    assert_still_verified(&sup, &id, &pin);
    assert_eq!(passed_verifications(&sup, &id), [pin.as_str(), pin.as_str()]);
    assert!(human_edited(&sup, &id).is_empty(), "nobody edited: {:?}", human_edited(&sup, &id));
    let ws = PathBuf::from(sup.goal(&id).unwrap().workspace.unwrap());
    let branch = sup.accept(&id).await.unwrap();
    assert_sealed(&repo, &branch, &ws, &pin);
    sup.shutdown().await;
}

/// The negative: in the rework run the agent writes a file, then the human pauses the run before it submits. The
/// run's end pin takes the agent's edit, so the verification and the human's check (both of the snapshot before)
/// no longer count, the edit is not recorded as the human's, and nothing can be accepted until the new snapshot is
/// verified and checked; accepting then seals the new snapshot.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_edit_after_verification_takes_the_verified_state_and_the_check_away() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[]);
    engine(&root, end_pin_rules(serde_json::json!([["late.txt", "the agent's\n"]])));
    let sup = start(&root).await;
    let (id, pin) = verified_and_checked(&sup, &repo).await;

    sup.request_changes(&id, "XWP-REWORK: look again", Vec::new()).await.unwrap();
    wait_for(&sup, &id, |g| g.state == LifecycleState::Running && g.needs_you > 0).await;
    let ws = PathBuf::from(sup.goal(&id).unwrap().workspace.unwrap());
    assert!(ws.join("late.txt").is_file(), "the agent wrote its file");
    sup.pause(&id).await.unwrap();
    wait_for(&sup, &id, |g| g.state == LifecycleState::Paused).await;
    let d = sup.goal(&id).unwrap();
    let moved = d.pin.clone().unwrap();
    assert_ne!(moved, pin, "the run's end pin holds the agent's edit");
    assert_eq!((d.summary.progress.verified, d.summary.progress.human_done), (0, 0), "{:#?}", d.summary);
    assert_eq!(d.summary.verified_pin, None, "no verified snapshot is the goal's now: {:#?}", d.summary);
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", d.criteria[0].verified);
    assert!(!d.criteria[1].human_checked, "H1 was checked on the snapshot before");
    let err = sup.accept(&id).await.expect_err("nothing verified to accept");
    assert!(err.to_string().contains("ready to accept"), "{err}");

    sup.resume(&id).await.unwrap();
    wait_for(&sup, &id, |g| settled(g) && verifications(&sup, &g.id) >= 2).await;
    let d = sup.goal(&id).unwrap();
    assert_eq!(d.summary.state, LifecycleState::InReview, "{:#?}", d.summary);
    assert_eq!(d.pin.as_deref(), Some(moved.as_str()));
    assert_eq!(passed_verifications(&sup, &id), [pin.as_str(), moved.as_str()]);
    assert!(!human_edited(&sup, &id).iter().any(|f| f == "late.txt"), "the agent's edit recorded as the human's");
    assert_eq!(d.summary.progress.human_done, 0, "H1 not judged on the new snapshot");
    let err = sup.accept(&id).await.expect_err("H1 is not checked on this snapshot");
    assert!(err.to_string().contains("Human criterion H1 is not checked yet"), "{err}");
    sup.human_check(&id, "H1", true).unwrap();
    let branch = sup.accept(&id).await.unwrap();
    assert_sealed(&repo, &branch, &ws, &moved);
    assert_eq!(git(&repo, &["show", &format!("{branch}:late.txt")]), "the agent's");
    sup.shutdown().await;
}

/// The same edge, made by the human: a small edit in the review moves the pin while the goal stays in review. The
/// snapshot in front of you was never verified, so the goal must not be drawn as verified (green, with the old pin's
/// seal), and accepting asks for a verification first.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_in_the_review_leaves_nothing_drawn_as_verified() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[]);
    engine(&root, end_pin_rules(serde_json::json!([])));
    let sup = start(&root).await;
    let (id, pin) = verified_and_checked(&sup, &repo).await;
    assert!(shown_verified(&summary(&sup, &id)));

    sup.write_file(&id, "done.txt", "edited in the review\n").await.unwrap();
    let d = sup.goal(&id).unwrap();
    assert_eq!(d.summary.state, LifecycleState::InReview);
    assert_ne!(d.pin.as_deref(), Some(pin.as_str()), "the edit moved the pin");
    assert_eq!(d.summary.progress.verified, 0, "{:#?}", d.summary);
    assert!(!shown_verified(&d.summary), "an unverified snapshot drawn as verified: {:#?}", d.summary);
    assert!(!d.criteria[1].human_checked, "H1 was checked on the snapshot before");
    sup.human_check(&id, "H1", true).unwrap();
    let err = sup.accept(&id).await.expect_err("the snapshot was not verified");
    assert!(err.to_string().contains("verify again"), "{err}");

    // Verified again, it is drawn as verified on its own pin.
    sup.retry_verify(&id).await.unwrap();
    wait_for(&sup, &id, |g| settled(g) && verifications(&sup, &g.id) >= 2).await;
    let g = summary(&sup, &id);
    assert!(shown_verified(&g), "{g:#?}");
    assert_eq!(g.verified_pin, sup.goal(&id).unwrap().pin);
    sup.shutdown().await;
}
