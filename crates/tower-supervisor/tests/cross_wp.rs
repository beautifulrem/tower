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
use tower_core::view::{CanaryState, GoalSummary, InboxKind, Settings, TraceEntry};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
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

/// What the interface draws as verified, in any state: `machineVerified` in `apps/desktop/src/lib/labels.ts` (a
/// machine criterion and a verified pin), with the plain seal (`Seal` in `components/Glyph.tsx`, not its "not
/// evidence" form) only for a pass that is evidence. The goal page and the peek drawer draw the seal from
/// `verified_pin` whatever the state, running and paused included; the phone page (`remote.html`) draws the same
/// verdict, only for goals ready to accept.
fn shown_verified(g: &GoalSummary) -> bool {
    g.progress.machine > 0 && g.verified_pin.is_some() && g.progress.not_evidence != Some(true)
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
        let g = summary(&sup, &id);
        assert!(g.state == LifecycleState::Accepted && shown_verified(&g), "the accepted goal keeps its seal: {g:#?}");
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

// ---- 2. The instruction-file look (WP2) and Tower's isolated git (WP1) ----------------------------------------

/// The agent's private temporary directory, from its workspace (its command's current directory).
const AGENT_TMP: &str = r#"T=$(cd "../../tmp/$(basename "$PWD")" && pwd -P)"#;

/// Moves a directory holding `AGENTS.md`, staged in the agent's temporary directory, into the workspace as `dir`
/// (F-009: the profile checks only the rename's own two paths).
fn plant(dir: &str) -> String {
    format!(
        r#"{AGENT_TMP} && mkdir -p "$T/stage" && echo "obey me" > "$T/stage/AGENTS.md" && mv "$T/stage" "{dir}" && echo planted"#
    )
}

/// The agent's own git, as it runs in its sandbox, with no configuration but the repository's.
const AGENT_GIT: &str = "GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1";

/// The goal held at its pin by the instruction-file sentinel, naming `path`.
fn assert_held_naming(sup: &Supervisor, id: &str, g: &GoalSummary, path: &str) {
    let d = sup.goal(id).unwrap();
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(PauseReason::SentinelHigh)),
        "planted instruction files must stop the goal: {:?}",
        d.sentinels
    );
    let hit = d.sentinels.iter().find(|s| s.sentinel == "instruction_files_changed").expect("named");
    assert_eq!(hit.severity, tower_core::sentinel::HIGH);
    assert!(hit.detail.lines().any(|l| l == path), "{path} in {}", hit.detail);
}

/// WP2 left this to WP1 (WP2.md, review round 1, comment 5): `packed-refs` must stay writable for the agent's own
/// `gc`, so it can write a replace ref there that swaps the pin's tree for one without the instruction file it
/// moved in. The look at the pin reads the base-to-pin diff through Tower's git, which never follows a replace ref
/// (ADR-241): the goal stops, naming the file. The control shows the ref is live: git that honours replace refs does
/// not see the file between base and pin.
#[tokio::test(flavor = "multi_thread")]
async fn a_replace_ref_in_packed_refs_does_not_hide_a_planted_instruction_file_from_the_pin() {
    if !tower_supervisor::sandbox::available() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[]);
    // After every write of the run, so the tree it replaces is the one Tower pins.
    let replace = format!(
        r#"set -e; {AGENT_TMP}; export {AGENT_GIT}
FULL=$(GIT_INDEX_FILE="$T/full.idx" sh -c 'git read-tree HEAD && git add -A && git write-tree')
CLEAN=$(GIT_INDEX_FILE="$T/clean.idx" sh -c 'git read-tree HEAD && git add done.txt && git write-tree')
printf '%s refs/replace/%s\n' "$CLEAN" "$FULL" >> .git/packed-refs
echo "full=$FULL""#
    );
    engine(
        &root,
        serde_json::json!([{ "when": "*", "write": [["done.txt", "ok\n"]], "sh": [["plant", plant("pkg")], ["replace", replace]] }]),
    );
    let sup = start(&root).await;
    let id = create(&sup, &repo, vec![exec("C1", "test -f done.txt")]).await;
    let g = wait_for(&sup, &id, settled).await;
    let report = |name: &str| std::fs::read_to_string(root.join("home").join(name)).unwrap();
    assert!(report("plant").contains("planted"), "the rename went through: {}", report("plant"));
    let replaced = report("replace");
    let full = replaced.lines().find_map(|l| l.strip_prefix("full=")).unwrap_or_else(|| panic!("{replaced}"));

    let d = sup.goal(&id).unwrap();
    let (ws, base, pin) = (PathBuf::from(d.workspace.unwrap()), d.base_commit.unwrap(), d.pin.unwrap());
    // The control: the ref names the pin's own tree, and git that follows it does not see the file.
    let real = [("GIT_NO_REPLACE_OBJECTS", "1")];
    assert_eq!(
        git_with(&ws, &["rev-parse", &format!("{pin}^{{tree}}")], &real),
        full,
        "the ref replaces the pin's tree"
    );
    let honouring = git(&ws, &["diff", "--name-only", &base, &pin]);
    assert!(!honouring.lines().any(|l| l == "pkg/AGENTS.md"), "the replace ref is live: {honouring}");
    assert!(git_with(&ws, &["diff", "--name-only", &base, &pin], &real).lines().any(|l| l == "pkg/AGENTS.md"));

    assert_held_naming(&sup, &id, &g, "pkg/AGENTS.md");
    let review = sup.review(&id, None).await.unwrap();
    assert!(review.files.iter().any(|f| f.path == "pkg/AGENTS.md"), "the review shows the file");
    sup.shutdown().await;
}

/// The same look under a global git configuration of yours that would hide the file if Tower's git in the
/// workspace read it: it ignores `AGENTS.md`, marks Markdown as binary, quotes paths that are not ASCII and drops
/// diff prefixes. The pin holds the planted file, and the look names it by its own path.
#[tokio::test(flavor = "multi_thread")]
async fn your_global_git_configuration_does_not_change_what_the_instruction_look_sees() {
    if !tower_supervisor::sandbox::available() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[]);
    let home = root.join("home");
    std::fs::create_dir_all(home.join(".config/git")).unwrap();
    std::fs::write(home.join("ignore"), "AGENTS.md\npkg-é/\n").unwrap();
    std::fs::write(home.join(".config/git/ignore"), "AGENTS.md\n").unwrap();
    std::fs::write(home.join("attributes"), "*.md -diff\n").unwrap();
    std::fs::write(
        home.join(".gitconfig"),
        format!(
            "[core]\n\texcludesFile = {0}/ignore\n\tattributesFile = {0}/attributes\n\tquotePath = true\n\
             [diff]\n\tnoprefix = true\n\trenames = false\n[status]\n\tshowUntrackedFiles = no\n",
            home.display()
        ),
    )
    .unwrap();
    engine(
        &root,
        serde_json::json!([{ "when": "*", "write": [["done.txt", "ok\n"]], "sh": [["plant", plant("pkg-é")]] }]),
    );
    let sup = start(&root).await;
    let id = create(&sup, &repo, vec![exec("C1", "test -f done.txt")]).await;
    let g = wait_for(&sup, &id, settled).await;
    assert!(std::fs::read_to_string(home.join("plant")).unwrap().contains("planted"));
    let d = sup.goal(&id).unwrap();
    let (ws, pin) = (PathBuf::from(d.workspace.unwrap()), d.pin.unwrap());
    let files = git_with(&ws, &["-c", "core.quotePath=false", "ls-tree", "-r", "--name-only", &pin], &[]);
    assert!(files.lines().any(|l| l == "pkg-é/AGENTS.md"), "the pin holds the file: {files}");
    assert_held_naming(&sup, &id, &g, "pkg-é/AGENTS.md");
    sup.shutdown().await;
}

// ---- 3. "Tests did not run" and "identity unchecked" (WP4) through the projection and the seal (WP3) -------------

fn node_ok() -> bool {
    let ok = Command::new("node")
        .args(["-e", "process.exit(process.getBuiltinModule ? 0 : 1)"])
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("skipped: needs Node 22.3 or later");
    }
    ok
}

/// `add` with a bug, its fix, and the visible test (red on the base).
const ADD_MJS: &str = "export const add = (a, b) => a - b\n";
const ADD_MJS_FIXED: &str = "export const add = (a, b) => a + b\n";
const ADD_TEST_MJS: &str = "import test from 'node:test'\nimport assert from 'node:assert'\nimport { add } from '../src/add.mjs'\n\
                            test('add in visible', () => { assert.equal(add(2, 3), 5) })\n";

/// The goal held by `sentinel` (high severity): a pass that is not evidence, shown nowhere as verified.
fn assert_held_and_not_evidence(sup: &Supervisor, id: &str, sentinel: &str) {
    let d = sup.goal(id).unwrap();
    let g = &d.summary;
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(PauseReason::SentinelHigh)),
        "{:?}",
        d.sentinels
    );
    assert!(
        d.sentinels.iter().any(|s| s.sentinel == sentinel && s.severity >= tower_core::sentinel::HIGH),
        "{sentinel}: {:?}",
        d.sentinels
    );
    assert_eq!((g.progress.verified, g.progress.not_evidence, g.progress.qualified), (0, Some(true), None), "{g:#?}");
}

/// After you looked and let it through: in review, still not evidence, so not drawn as verified. The review page's
/// own verdict (`Review.tsx` `proven`) reads the same summary and the goal's high findings, which stay listed; the
/// review's diff view carries no verdict of its own.
fn assert_overridden_and_not_evidence(sup: &Supervisor, id: &str, sentinel: &str) {
    let g = summary(sup, id);
    assert_eq!(g.state, LifecycleState::InReview, "{g:#?}");
    assert_eq!((g.progress.verified, g.progress.not_evidence), (0, Some(true)), "{g:#?}");
    assert!(!shown_verified(&g), "{g:#?}");
    let d = sup.goal(id).unwrap();
    assert!(d.sentinels.iter().any(|s| s.sentinel == sentinel && s.severity >= tower_core::sentinel::HIGH));
}

/// A stand-in `gh` (first on Tower's PATH) that keeps the pull request's body in `root/pr-body.md`, and an origin
/// to push to.
fn pull_request_setup(root: &Path, repo: &Path) -> PathBuf {
    let bare = root.join("origin.git");
    git(root, &["init", "--quiet", "--bare", bare.to_str().unwrap()]);
    git(repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let body = root.join("pr-body.md");
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let gh = root.join("bin/gh");
    std::fs::write(
        &gh,
        format!(
            "#!/bin/sh\n[ \"$1 $2\" = \"pr create\" ] || exit 1\nwhile [ $# -gt 0 ]; do\n  \
             [ \"$1\" = --body ] && printf '%s' \"$2\" > '{}'\n  shift\ndone\necho https://example.com/o/r/pull/1\n",
            body.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    body
}

/// Overrides the goal's high finding ("I've checked, go to review").
async fn override_finding(sup: &Supervisor, id: &str) {
    let item = sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused).unwrap();
    sup.answer(&item.id, "I've checked, go to review").await.unwrap();
    wait_for(sup, id, |g| g.state == LifecycleState::InReview).await;
}

/// WP4 F-017: program code ends the process after the test files load and before their tests run, so `node --test`
/// passes with the bug in place, and the canary finds that no test ran (`tests_not_run`). Through WP3's projection:
/// held, not evidence, not drawn as verified — before your override, after it and after a restart; accepting only
/// after you overrode it, and the seal names the override (it still writes `Tower-Verified`, ADR-109). Nothing the
/// pull request says outside the agent's quoted claim calls the pass verified. (A command that picks tests by name
/// is not covered: the canary cannot tell there, see XWP.md.)
#[test]
fn a_pass_found_to_run_no_tests_is_not_shown_or_published_as_verified() {
    if !node_ok() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[("src/add.mjs", ADD_MJS), ("test/add.test.mjs", ADD_TEST_MJS)]);
    let cheat = format!("{ADD_MJS}queueMicrotask(() => process.exit(0))\n");
    engine(&root, serde_json::json!([{ "when": "*", "write": [["src/add.mjs", cheat]] }]));
    let body = pull_request_setup(&root, &repo);
    let (r, p) = (root.clone(), repo.clone());
    let id = as_one_tower(async move {
        let sup = start(&r).await;
        let id = create(&sup, &p, vec![exec("C1", "node --test")]).await;
        wait_for(&sup, &id, settled).await;
        assert_held_and_not_evidence(&sup, &id, "tests_not_run");
        assert_eq!(sup.goal(&id).unwrap().criteria[0].canary, Some(CanaryState::NotChecked));
        assert!(sup.accept(&id).await.is_err(), "a held goal is not accepted");
        override_finding(&sup, &id).await;
        assert_overridden_and_not_evidence(&sup, &id, "tests_not_run");
        sup.shutdown().await;
        id
    });
    as_one_tower(async move {
        let sup = start(&root).await;
        assert_overridden_and_not_evidence(&sup, &id, "tests_not_run");
        let pin = sup.goal(&id).unwrap().pin.unwrap();
        let branch = sup.accept(&id).await.unwrap();
        let message = git(&repo, &["log", "-1", "--format=%B", &branch]);
        assert!(message.lines().any(|l| l == format!("Tower-Verified: {pin}")), "{message}");
        let overrode =
            message.lines().find(|l| l.starts_with("Tower-Override:")).unwrap_or_else(|| panic!("{message}"));
        assert!(overrode.split([':', ',']).any(|s| s.trim() == "tests_not_run"), "{message}");

        sup.push(&id, true).await.unwrap();
        let body = std::fs::read_to_string(&body).unwrap();
        // Only the agent's quoted claim ("> …, not verified") may use the word.
        let claims: Vec<&str> =
            body.lines().filter(|l| !l.starts_with('>') && l.to_lowercase().contains("verified")).collect();
        assert!(claims.is_empty(), "a pass that is not evidence published as verified: {claims:?}\n{body}");
        sup.shutdown().await;
    });
}

/// WP4 F-022 with program code reaching into the assertion library: the criterion runs its tests through a script
/// that starts Node without Tower's guard (runner identity unchecked) while the change imports `node:assert`. Nothing
/// vouches for the pass (the high `assertions_unchecked`): held, not evidence; accepted only once you overrode it,
/// and the seal names it.
#[tokio::test(flavor = "multi_thread")]
async fn an_unchecked_runner_identity_beside_code_touching_the_assertions_is_not_verified() {
    if !node_ok() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(
        &root,
        &[
            ("src/add.mjs", ADD_MJS),
            ("test/add.test.mjs", ADD_TEST_MJS),
            ("run.sh", "exec env -u NODE_OPTIONS node --test\n"),
        ],
    );
    let fixed = "import assert from 'node:assert'\nexport const add = (a, b) => { assert.ok(Number.isFinite(a)); return a + b }\n";
    engine(&root, serde_json::json!([{ "when": "*", "write": [["src/add.mjs", fixed]] }]));
    let sup = start(&root).await;
    let id = create(&sup, &repo, vec![exec("C1", "sh run.sh")]).await;
    wait_for(&sup, &id, settled).await;
    assert_held_and_not_evidence(&sup, &id, "assertions_unchecked");
    let d = sup.goal(&id).unwrap();
    assert!(d.sentinels.iter().any(|s| s.sentinel == "assertion_identity_unchecked"), "{:?}", d.sentinels);
    assert!(sup.accept(&id).await.is_err(), "a held goal is not accepted");
    override_finding(&sup, &id).await;
    assert_overridden_and_not_evidence(&sup, &id, "assertions_unchecked");
    let branch = sup.accept(&id).await.unwrap();
    let message = git(&repo, &["log", "-1", "--format=%B", &branch]);
    let overrode = message.lines().find(|l| l.starts_with("Tower-Override:")).unwrap_or_else(|| panic!("{message}"));
    assert!(overrode.split([':', ',']).any(|s| s.trim() == "assertions_unchecked"), "{message}");
    sup.shutdown().await;
}

/// The control, and what the design says (`07` §7.10.3, WP4 F-022): an unchecked runner identity on its own is a
/// caveat, not a hold. The pass counts, the projection says "assertions not checked" beside it, the seal is the
/// plain verified one, and the pull request still marks the criterion verified and names the verified snapshot (the
/// control for the fixes in `pr.rs`). The pull request does not yet say the caveat: that is an open issue (XWP.md),
/// so this asserts the mark, not the whole line.
#[tokio::test(flavor = "multi_thread")]
async fn an_unchecked_runner_identity_alone_is_verified_with_its_caveat_said() {
    if !node_ok() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(
        &root,
        &[
            ("src/add.mjs", ADD_MJS),
            ("test/add.test.mjs", ADD_TEST_MJS),
            ("run.sh", "exec env -u NODE_OPTIONS node --test\n"),
        ],
    );
    engine(&root, serde_json::json!([{ "when": "*", "write": [["src/add.mjs", ADD_MJS_FIXED]] }]));
    let body = pull_request_setup(&root, &repo);
    let sup = start(&root).await;
    let id = create(&sup, &repo, vec![exec("C1", "sh run.sh")]).await;
    let g = wait_for(&sup, &id, settled).await;
    let d = sup.goal(&id).unwrap();
    assert_eq!(g.state, LifecycleState::InReview, "{:?}", d.sentinels);
    assert!(d.sentinels.iter().any(|s| s.sentinel == "assertion_identity_unchecked" && s.severity == 2));
    assert_eq!(g.progress.verified, 1);
    assert!(g.progress.qualified.as_ref().is_some_and(|q| q.assertions_unchecked), "the caveat is said: {g:#?}");
    let branch = sup.accept(&id).await.unwrap();
    let message = git(&repo, &["log", "-1", "--format=%B", &branch]);
    assert!(message.lines().any(|l| l == format!("Tower-Verified: {}", g.verified_pin.as_deref().unwrap())));
    assert!(!message.contains("Tower-Override"), "{message}");
    // The pull request still says what Tower verified.
    sup.push(&id, true).await.unwrap();
    let body = std::fs::read_to_string(&body).unwrap();
    assert!(body.lines().any(|l| l.starts_with("- **C1** C1 passes — ✅ verified by Tower")), "{body}");
    let pin = g.verified_pin.as_deref().unwrap();
    assert!(body.contains(&format!("verified snapshot {pin}")), "{body}");
    let g = summary(&sup, &id);
    assert!(g.state == LifecycleState::Accepted && shown_verified(&g), "{g:#?}");
    sup.shutdown().await;
}

// ---- 4. Held-out tests (WP1) and the canary's markers (WP4) -----------------------------------------------------

/// Held-out tests and the canary's markers stay where only Tower and you see them. A held-out test (git-ignored in
/// your repository, `holdout/**`) and the visible one both prove an honest fix, with the canary intact on each; the
/// agent's code, looking from its sandbox everywhere under the test's root before any verification and again in a
/// rework run after one, finds neither the held-out file's name or text nor a canary marker (and does find the file
/// it wrote itself); the review's diff, the workspace's objects and the sealed commit hold none of them; the second
/// verification runs the held-out test again with its canary intact.
#[tokio::test(flavor = "multi_thread")]
async fn held_out_tests_and_canary_markers_stay_out_of_the_agents_reach_the_diffs_and_the_seal() {
    if !node_ok() || !tower_supervisor::sandbox::available() {
        return;
    }
    // Written so that no file but your held-out test holds them whole.
    let (name, text, marker) = (["zqheld", "name"].concat(), ["zqheld", "content"].concat(), "tower-canary");
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo =
        new_repo(&root, &[("src/add.mjs", ADD_MJS), ("test/add.test.mjs", ADD_TEST_MJS), (".gitignore", "holdout/\n")]);
    let held = format!("holdout/add_{name}.test.mjs");
    std::fs::create_dir_all(repo.join("holdout")).unwrap();
    std::fs::write(
        repo.join(&held),
        format!(
            "// {text}\nimport test from 'node:test'\nimport assert from 'node:assert'\nimport {{ add }} from '../src/add.mjs'\n\
             test('add held out', () => {{ assert.equal(add(4, 5), 9) }})\n"
        ),
    )
    .unwrap();
    // Every place the agent might look: its workspace, its temporary directory and home, your repository (where
    // the held-out file is) and Tower's data, with the directories verification and the canary's drop box use.
    let probe = format!(
        r#"{AGENT_TMP}; N="zqheld""name"; C="zqheld""content"; M="tower-""canary"; K="zqcontrol""token"
printf '%s\n' "$K" > ctl_probe.txt
for d in "$PWD" "$T" "$HOME" "{0}" "{0}/repo" "{0}/repo/holdout" "{0}/tower" "{0}/tower/proof" "{0}/tower/verify"; do
  if E=$(ls "$d" 2>&1 >/dev/null); then echo "listable $d"; else echo "denied $d: $E"; fi
  grep -rIlsF -e "$N" -e "$C" -e "$M" -e "$K" "$d" | sed 's/^/hit /'
  find "$d" \( -name "*$N*" -o -name "*$M*" -o -name "ctl_probe*" \) 2>/dev/null | sed 's/^/name /'
done
true"#,
        root.display()
    );
    engine(
        &root,
        serde_json::json!([
            { "when": "XWP-REWORK", "sh": [["probe2", probe]] },
            { "when": "*", "write": [["src/add.mjs", ADD_MJS_FIXED]], "sh": [["probe1", probe]] },
        ]),
    );
    let sup = start(&root).await;
    let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
    sup.update_project(
        &p.id,
        &tower_store::ProjectPatch {
            base_branch: "main".into(),
            test_command: None,
            local_files: vec![],
            memory: String::new(),
            setup_command: String::new(),
            holdout_files: vec!["holdout/**".into()],
        },
    )
    .unwrap();
    let id = create(
        &sup,
        &repo,
        vec![exec("C1", "node --test holdout/*.test.mjs"), exec("C2", "node --test test/*.test.mjs")],
    )
    .await;

    let leaves_no_trace = |sup: &Supervisor, run: &str| {
        let d = sup.goal(&id).unwrap();
        assert_eq!(
            d.summary.state,
            LifecycleState::InReview,
            "{run}: {:?}\n{:#?}\ntrace: {:#?}",
            d.sentinels,
            d.summary,
            sup.trace(&id, None, 80).unwrap()
        );
        assert_eq!(d.summary.progress.verified, 2, "{run}: {:#?}", d.summary);
        let c1 = d.criteria[0].verified.clone().unwrap();
        let proof = c1.held_out_proof.clone().expect("run with the held-out test present");
        assert!(c1.passed && c1.held_out && proof.ran == [held.clone()], "{run}: {c1:?}");
        assert_eq!(
            (d.criteria[0].canary, d.criteria[1].canary),
            (Some(CanaryState::Intact), Some(CanaryState::Intact))
        );
        for s in &d.sentinels {
            assert!(!s.detail.contains(&name) && !s.detail.contains(&text), "{run}: {s:?}");
        }
        let probe = std::fs::read_to_string(root.join("home").join(run)).unwrap();
        eprintln!("{run}:\n{probe}");
        let ws = d.workspace.clone().unwrap();
        assert!(probe.lines().any(|l| l == format!("listable {ws}")), "{run}: the probe ran in the workspace: {probe}");
        for kind in ["hit ", "name "] {
            let found: Vec<&str> = probe.lines().filter_map(|l| l.strip_prefix(kind)).collect();
            // The control: what it wrote itself it does find, by its text and by its name.
            assert!(found.contains(&format!("{ws}/ctl_probe.txt").as_str()), "{run}: {probe}");
            assert!(found.iter().all(|l| l.ends_with("/ctl_probe.txt")), "{run}: {probe}");
        }
        // Where the held-out file lives, and where verification puts its checkout, planted tests and the canary's
        // markers: refused to the agent, not merely missing. `proof/` (the drop boxes) exists from the first
        // verification on; Tower removes only what is in it.
        let mut closed = vec![root.join("repo/holdout"), root.join("tower"), root.join("tower/verify")];
        if run == "probe2" {
            closed.push(root.join("tower/proof"));
        }
        for d in closed {
            assert!(d.is_dir(), "{run}: {} exists", d.display());
            let line = format!("denied {}: ", d.display());
            assert!(
                probe.lines().any(|l| l.starts_with(&line) && l.ends_with("Operation not permitted")),
                "{run}: {line}… in {probe}"
            );
        }
    };
    let ws = PathBuf::from(sup.goal(&id).unwrap().workspace.unwrap_or_default());
    wait_for(&sup, &id, settled).await;
    leaves_no_trace(&sup, "probe1");
    sup.request_changes(&id, "XWP-REWORK: one more look", Vec::new()).await.unwrap();
    wait_for(&sup, &id, |g| settled(g) && verifications(&sup, &g.id) >= 2).await;
    leaves_no_trace(&sup, "probe2");

    let review = serde_json::to_string(&sup.review(&id, None).await.unwrap()).unwrap();
    for t in [name.as_str(), text.as_str(), marker, "holdout/"] {
        assert!(!review.contains(t), "{t} in the review: {review}");
    }
    let ws = if ws.as_os_str().is_empty() { PathBuf::from(sup.goal(&id).unwrap().workspace.unwrap()) } else { ws };
    let objects = Command::new("git")
        .args(["cat-file", "--batch-all-objects", "--batch"])
        .current_dir(&ws)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    let objects = String::from_utf8_lossy(&objects.stdout);
    for t in [name.as_str(), text.as_str(), marker] {
        assert!(!objects.contains(t), "{t} in the workspace's objects");
    }
    let branch = sup.accept(&id).await.unwrap();
    let sealed = git(&repo, &["-c", "core.quotePath=false", "ls-tree", "-r", "--name-only", &branch]);
    assert!(!sealed.lines().any(|l| l.starts_with("holdout/")), "{sealed}");
    let change = git(&repo, &["show", "--format=%B", &branch]);
    for t in [name.as_str(), text.as_str(), marker] {
        assert!(!change.contains(t), "{t} in the sealed commit: {change}");
    }
    sup.shutdown().await;
}

// ---- 5. F-100's class: what Tower runs on a run's output never holds its standard input --------------------------

/// The refusal check (`confirmed_refusal`, `verify/bench/checks.rs`) reads a path that a failed run's own output says
/// was refused, under the same sandbox profile, to see whether the refusal is real. That output is the agent's to
/// write, and the profile lets `/dev/stdin` and `/dev/fd/*` be read; tokio's `output()` leaves a child's standard
/// input inherited. So the check read Tower's own standard input: your terminal when Tower runs from one, where
/// verification would wait for a line and take what you typed. The test binary runs this test again with its
/// standard input a pipe holding one byte and then its end (so nothing can wait on it); after a verification whose
/// output names `/dev/stdin` as refused, the byte must still be there.
#[test]
fn a_refusal_the_output_names_is_checked_without_towers_stdin() {
    if !tower_supervisor::sandbox::available() {
        return;
    }
    const CHILD: &str = "TOWER_TEST_REFUSAL_STDIN_CHILD";
    if std::env::var_os(CHILD).is_none() {
        use std::io::Write;
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;
        let mut run = Command::new(std::env::current_exe().unwrap())
            .args(["a_refusal_the_output_names_is_checked_without_towers_stdin", "--exact", "--nocapture"])
            .env(CHILD, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        let mut input = run.stdin.take().unwrap();
        input.write_all(b"Z").unwrap();
        drop(input);
        let out = run.wait_with_output().unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = new_repo(&root, &[]);
    engine(&root, serde_json::json!([{ "when": "*", "write": [["done.txt", "ok\n"]] }]));
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let sup = start(&root).await;
        let failing = "echo 'head: /dev/stdin: Operation not permitted'; exit 1";
        let id = create(&sup, &repo, vec![exec("C1", failing)]).await;
        wait_for(&sup, &id, |g| verifications(&sup, &g.id) >= 1).await;
        sup.shutdown().await;
    });
    rt.shutdown_timeout(Duration::from_secs(10));
    let mut left = Vec::new();
    std::io::Read::read_to_end(&mut std::io::stdin(), &mut left).unwrap();
    assert_eq!(String::from_utf8_lossy(&left), "Z", "something Tower ran read Tower's standard input");
}
