//! Store and infrastructure (backend evolution WP6b): one Tower per data folder (F-036), phone actions that finish
//! once started (F-038), and the merge queue's re-verification (F-031).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, MergeQueueStatus, Settings};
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

struct Harness {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    repo: PathBuf,
    sup: Supervisor,
}

fn config(root: &Path, scenario: &str) -> Config {
    let env = ShellEnv::from_pairs([
        ("PATH".to_string(), std::env::var("PATH").unwrap()),
        ("HOME".to_string(), root.join("home").display().to_string()),
        ("PI_FAKE_SCENARIO".to_string(), scenario.to_string()),
    ]);
    Config {
        paths: Paths::new(root.join("tower")),
        extension_source: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
        env: Some(env),
        demo_engine: None,
    }
}

async fn harness(scenario: &str) -> Harness {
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
    let sup = Supervisor::start(config(&root, scenario), Arc::new(Collect::default())).await.unwrap();
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_pi.py");
    // English, so the flows do not depend on the machine's language.
    sup.save_settings(Settings { pi_path: fake.display().to_string(), language: "en".into(), ..Settings::default() })
        .unwrap();
    Harness { _tmp: tmp, root, repo, sup }
}

fn contract_with(command: &str) -> Contract {
    let mut c = Contract::quick("Create done.txt", None, Lang::En);
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "done.txt exists".into(),
        kind: CriterionKind::Exec { command: command.into(), timeout_secs: 60 },
    }];
    c
}

async fn create_with(h: &Harness, contract: Contract) -> String {
    let p = match h.sup.projects().unwrap().into_iter().next() {
        Some(p) => p,
        None => h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap(),
    };
    h.sup
        .create_goal(NewGoalInput { project_id: p.id, title: "Create a file".into(), contract, ratify: true })
        .await
        .unwrap()
        .id
}

async fn create(h: &Harness) -> String {
    create_with(h, contract_with("test -f done.txt")).await
}

fn summary(h: &Harness, id: &str) -> GoalSummary {
    h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap()
}

async fn wait_for(h: &Harness, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    // Generous: a busy machine (parallel builds) slows every flow down.
    for _ in 0..1200 {
        let g = summary(h, id);
        if pred(&g) {
            return g;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let g = summary(h, id);
    let trace = h.sup.trace(id, None, 60).unwrap();
    panic!("goal never reached the expected state: {g:#?}\ntrace: {trace:#?}");
}

async fn wait_inbox(h: &Harness, id: &str, kind: InboxKind) -> tower_core::view::InboxItem {
    for _ in 0..1200 {
        if let Some(i) = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == kind) {
            return i;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no {kind:?} item for {id}");
}

fn events(h: &Harness, id: &str) -> Vec<EventKind> {
    let mut trace = h.sup.trace(id, None, 2000).unwrap();
    trace.sort_by_key(|e| e.seq);
    trace.into_iter().map(|e| e.event).collect()
}

fn count(h: &Harness, id: &str, kind: &str) -> usize {
    events(h, id).iter().filter(|e| e.name() == kind).count()
}

// ---- F-036: one Tower per data folder ---------------------------------------------------------------------------

/// A second Tower on the same data folder (a `pnpm dev` beside the installed app) does not start: it does not stop
/// the first one's agents, remove the checkouts its verifications use, or recover the goals it is running.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_tower_on_the_same_data_folder_is_refused_and_touches_nothing() {
    let h = harness("hold").await;
    let id = create(&h).await;
    let g = wait_for(&h, &id, |g| g.state == LifecycleState::Running && g.needs_you > 0).await;
    // A verification checkout of the first Tower's, in use.
    let checkout = h.root.join("tower/verify").join(&id).join("in-use");
    std::fs::create_dir_all(&checkout).unwrap();

    let second = Supervisor::start(config(&h.root, "hold"), Arc::new(Collect::default())).await;
    // Whatever it started is stopped before anything is asserted.
    if let Ok(s) = &second {
        s.shutdown().await;
    }
    let after = summary(&h, &id);
    let interrupted = events(&h, &id)
        .iter()
        .any(|e| matches!(e, EventKind::RunEnded { outcome, .. } if outcome.as_str() == "interrupted"));
    let checkout_kept = checkout.is_dir();
    h.sup.shutdown().await;

    let err = second.expect_err("the second Tower must not start on a data folder in use");
    assert!(err.to_string().contains("Another Tower"), "{err}");
    assert_eq!((after.state, after.run_no), (LifecycleState::Running, g.run_no), "the first Tower's run goes on");
    assert!(!interrupted, "the run was not recovered as interrupted");
    assert!(checkout_kept, "the verification checkout was not removed");
}

/// Honest use: once Tower has quit, the data folder is free for the next start, which recovers as before.
#[tokio::test(flavor = "multi_thread")]
async fn the_data_folder_is_free_again_once_tower_has_quit() {
    let h = harness("hold").await;
    let id = create(&h).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Running && g.needs_you > 0).await;
    h.sup.shutdown().await;
    let Harness { _tmp, root, repo, sup } = h;
    drop(sup);

    let sup = Supervisor::start(config(&root, "hold"), Arc::new(Collect::default())).await.unwrap();
    let h = Harness { _tmp, root, repo, sup };
    let g = wait_for(&h, &id, |g| g.state == LifecycleState::Running).await;
    assert!(g.run_no >= 1);
    h.sup.shutdown().await;
}

/// Kills the child (and waits for it) however the test ends.
struct Child(std::process::Child);

impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The lock is the operating system's, held for the life of the process: another process holding it keeps Tower
/// out, and a process that dies (a crash, a forced quit) leaves the folder free without anything to clean up.
#[tokio::test(flavor = "multi_thread")]
async fn a_tower_that_died_leaves_the_data_folder_free() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    std::fs::create_dir_all(root.join("tower")).unwrap();
    let lock = root.join("tower/tower.lock");
    let script = "import fcntl, sys, time\nf = open(sys.argv[1], 'a')\nfcntl.flock(f, fcntl.LOCK_EX)\n\
                  print('locked', flush=True)\ntime.sleep(120)\n";
    let mut child = Child(
        Command::new("python3").args(["-c", script]).arg(&lock).stdout(std::process::Stdio::piped()).spawn().unwrap(),
    );
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(child.0.stdout.take().unwrap()), &mut line).unwrap();
    assert_eq!(line.trim(), "locked");

    let held = Supervisor::start(config(&root, "pass"), Arc::new(Collect::default())).await;
    if let Ok(s) = &held {
        s.shutdown().await;
    }
    let refused = held.is_err();
    drop(held);
    // The other process dies without letting go.
    let _ = child.0.kill();
    let _ = child.0.wait();
    let after = Supervisor::start(config(&root, "pass"), Arc::new(Collect::default())).await;
    if let Ok(s) = &after {
        s.shutdown().await;
    }

    assert!(refused, "refused while another process holds the folder");
    assert!(after.is_ok(), "free once it died: {:?}", after.err());
}

// ---- F-038: a phone action runs to its end ----------------------------------------------------------------------

fn http(port: u16, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: x\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status = out.split_whitespace().nth(1).unwrap_or("0").parse().unwrap_or(0);
    (status, out.split("\r\n\r\n").nth(1).unwrap_or_default().to_string())
}

fn patch(base_branch: &str, setup: &str) -> tower_store::ProjectPatch {
    tower_store::ProjectPatch {
        base_branch: base_branch.into(),
        test_command: None,
        local_files: vec![],
        memory: String::new(),
        setup_command: setup.into(),
        holdout_files: vec![],
    }
}

/// An answer from the phone that takes longer than the page waits for its reply (here a retried start whose setup
/// runs 20 s) is carried out to its end: the card it closed does not leave the goal paused with nothing happening
/// (F-038). The page hears that it is under way.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_answer_that_outlasts_its_reply_is_carried_out() {
    let h = harness("pass").await;
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    // The first start fails: there is no such branch.
    h.sup.update_project(&p.id, &patch("no-such-branch", "")).unwrap();
    let id = create(&h).await;
    let card = wait_inbox(&h, &id, InboxKind::Paused).await;
    assert_eq!(summary(&h, &id).pause_reason, Some(PauseReason::PrepareFailed));
    let retry = card.options.first().cloned().unwrap();
    h.sup.update_project(&p.id, &patch("main", "sleep 20")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    h.sup
        .save_settings(Settings {
            remote_enabled: true,
            remote_port: port,
            remote_local_network: true,
            ..h.sup.settings()
        })
        .unwrap();
    let token = h.sup.settings().remote_token;

    let body = serde_json::json!({"inbox_id": card.id, "response": retry}).to_string();
    let (status, reply) =
        tokio::task::spawn_blocking(move || http(port, "POST", "/api/answer", Some(&token), &body)).await.unwrap();

    // The retried start ran: the goal left its pause and its run began (the state turns Running a moment before the
    // run is counted, so wait for both).
    let g = wait_for(&h, &id, |g| g.state != LifecycleState::Paused && g.run_no >= 1).await;
    h.sup.save_settings(Settings { remote_enabled: false, ..h.sup.settings() }).unwrap();
    h.sup.shutdown().await;
    assert!((200..300).contains(&status), "the page hears the answer was taken: {status} {reply}");
    assert!(g.run_no >= 1, "the retried start ran: {g:#?}");
}

// ---- F-031: the merge queue verifies an accepted goal again -----------------------------------------------------

async fn accepted_and_queued(h: &Harness, contract: Contract) -> String {
    let id = create_with(h, contract).await;
    wait_for(h, &id, |g| g.state == LifecycleState::InReview).await;
    h.sup.accept(&id).await.unwrap();
    wait_for(h, &id, |g| g.state == LifecycleState::Accepted).await;
    h.sup.enqueue_merge(&id).await.unwrap();
    id
}

fn queue_entry(h: &Harness, id: &str) -> Option<tower_core::view::MergeQueueEntry> {
    h.sup.merge_queue(None).unwrap().into_iter().find(|e| e.goal_id == id)
}

/// Waits until the goal's re-verification has ended: its queue entry is no longer being retested.
async fn wait_reverified(h: &Harness, id: &str) {
    for _ in 0..1200 {
        let retesting = queue_entry(h, id).is_some_and(|e| e.status == MergeQueueStatus::Retesting);
        if !retesting && summary(h, id).state != LifecycleState::Verifying {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still retesting: {:?}\n{:#?}", queue_entry(h, id), h.sup.trace(id, None, 40).unwrap());
}

fn workspace(h: &Harness, id: &str) -> PathBuf {
    PathBuf::from(h.sup.goal(id).unwrap().workspace.unwrap())
}

/// "Verify again" on a queued goal re-runs its criteria on the accepted work; when they pass on that same work, the
/// goal stays accepted and the entry is ready to merge again, with no error in its record.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_goal_verified_again_is_ready_to_merge() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let started = count(&h, &id, "verify_started");
    let verified = summary(&h, &id).progress.verified;

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    assert_eq!(g.state, LifecycleState::Accepted, "the acceptance carries over");
    assert_eq!(queue_entry(&h, &id).map(|e| e.status), Some(MergeQueueStatus::Ready));
    assert_eq!(count(&h, &id, "verify_started"), started + 1, "the criteria ran again");
    let last = events(&h, &id).into_iter().rev().find(|e| e.name() == "verify_finished");
    assert!(matches!(last, Some(EventKind::VerifyFinished { passed: true, .. })), "{last:?}");
    assert_eq!(count(&h, &id, "engine_error"), 0, "{:#?}", events(&h, &id));
    assert_eq!(g.progress.verified, verified, "still verified on the accepted snapshot");
    assert!(h.sup.inbox().unwrap().iter().all(|i| i.goal_id != id), "nothing needs you");
}

/// The work in the goal's workspace changed after it was accepted: the new snapshot passes, but it is not what you
/// accepted, so it goes back to review and leaves the queue until you accept it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_goal_whose_work_changed_goes_back_to_review() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    std::fs::write(workspace(&h, &id).join("later.txt"), "changed after acceptance\n").unwrap();

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", events(&h, &id));
    assert!(queue_entry(&h, &id).is_none(), "not in the queue until accepted again");
    wait_inbox(&h, &id, InboxKind::ReviewReady).await;
    assert_eq!(count(&h, &id, "engine_error"), 0);
}

/// The criteria fail on re-verification: the goal is not merged (it leaves the queue and its acceptance), Tower does
/// not hand it back to the agent on its own, and a card says which criterion failed.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_goal_that_fails_again_is_paused_with_the_reason() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let runs = summary(&h, &id).run_no;
    std::fs::remove_file(workspace(&h, &id).join("done.txt")).unwrap();

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::VerifyFailedLimit)));
    assert_eq!(g.run_no, runs, "no automatic rework of accepted work");
    assert!(queue_entry(&h, &id).is_none(), "out of the queue");
    let card = wait_inbox(&h, &id, InboxKind::Paused).await;
    assert!(card.body.contains("C1"), "the card names the failing criterion: {card:#?}");
    assert_eq!(count(&h, &id, "engine_error"), 0);
}

// ---- RT-13 (F-031): a cancelled verification takes its queued successor with it ---------------------------------

/// A verification asked for while another (the agent's first-run preflight) was still running waits for it; a pause
/// cancels both. The paused goal stays paused: nothing verifies it once the cancelled one has wound down.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_drops_the_verification_queued_behind_the_one_it_cancels() {
    let h = harness("pass").await;
    // Slow on the base too, so the preflight outlasts the agent's quick submit.
    let id = create_with(&h, contract_with("sleep 6; test -f done.txt")).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Claimed).await;
    h.sup.retry_verify(&id).await.unwrap();
    h.sup.pause(&id).await.unwrap();
    let paused_at = events(&h, &id).len();

    // Long enough for the preflight (6 s and its checkout) to wind down and anything queued behind it to start.
    tokio::time::sleep(Duration::from_secs(12)).await;

    let g = summary(&h, &id);
    let later: Vec<EventKind> = events(&h, &id).into_iter().skip(paused_at).collect();
    h.sup.shutdown().await;
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::Human)), "{later:#?}");
    assert!(!later.iter().any(|e| e.name() == "verify_started"), "nothing verified it after the pause: {later:#?}");
}

/// Honest use: without a pause, a verification asked for while the preflight still runs is not lost; it runs once
/// the preflight is done and the goal reaches review.
#[tokio::test(flavor = "multi_thread")]
async fn a_verification_asked_for_while_another_runs_runs_after_it() {
    let h = harness("pass").await;
    let id = create_with(&h, contract_with("sleep 4; test -f done.txt")).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Claimed).await;
    h.sup.retry_verify(&id).await.unwrap();

    let g = wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;

    h.sup.shutdown().await;
    assert_eq!(g.progress.verified, 1);
    assert!(count(&h, &id, "verify_started") >= 1);
}

/// A quit can cut a re-verification off before it began, leaving its entry retesting with nothing running: the next
/// start checks it again, so it is never stuck there (F-031).
#[tokio::test(flavor = "multi_thread")]
async fn a_queue_entry_a_quit_left_retesting_is_checked_again_at_start() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    h.sup.shutdown().await;
    let Harness { _tmp, root, repo, sup } = h;
    drop(sup);
    tower_store::Store::open(&root.join("tower/tower.db"))
        .unwrap()
        .update_merge_queue_status(&id, MergeQueueStatus::Retesting, &[])
        .unwrap();

    let sup = Supervisor::start(config(&root, "pass"), Arc::new(Collect::default())).await.unwrap();
    let h = Harness { _tmp, root, repo, sup };

    assert_eq!(queue_entry(&h, &id).map(|e| e.status), Some(MergeQueueStatus::Ready));
    assert_eq!(summary(&h, &id).state, LifecycleState::Accepted);
    h.sup.shutdown().await;
}

/// A quit in the middle of "verify again": the next start verifies the goal again, still as accepted work. Its work
/// changed meanwhile and the criteria fail, so it is paused with the reason, never reworked by the agent on Tower's
/// own, and out of the queue (F-031: whether a verification judges accepted work is read back from the record).
#[tokio::test(flavor = "multi_thread")]
async fn a_re_verification_a_quit_cut_short_still_judges_accepted_work() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("sleep 5; test -f done.txt")).await;
    let runs = summary(&h, &id).run_no;
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    h.sup.shutdown().await;
    let ws = workspace(&h, &id);
    let Harness { _tmp, root, repo, sup } = h;
    drop(sup);
    // What the quit cut off winds down (a real quit ends the process).
    tokio::time::sleep(Duration::from_secs(3)).await;
    std::fs::remove_file(ws.join("done.txt")).unwrap();

    let sup = Supervisor::start(config(&root, "pass"), Arc::new(Collect::default())).await.unwrap();
    let h = Harness { _tmp, root, repo, sup };
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    h.sup.shutdown().await;
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::VerifyFailedLimit)));
    assert_eq!(g.run_no, runs, "no automatic rework of accepted work");
    assert!(queue_entry(&h, &id).is_none(), "out of the queue");
}

/// The queue holds accepted work only: a goal sent back to the agent after it was queued leaves the queue at the next
/// check instead of showing as ready to merge while the agent changes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_sent_back_leaves_the_queue_at_the_next_check() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let project = summary(&h, &id).project_id;

    h.sup.request_changes(&id, "One more thing", Vec::new()).await.unwrap();
    // Reworked and back in review: not accepted until you accept it again.
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview && g.run_no >= 2).await;
    let queue = h.sup.check_merge_queue(&project).await.unwrap();

    h.sup.shutdown().await;
    assert!(queue.iter().all(|e| e.goal_id != id), "{queue:?}");
    assert!(queue_entry(&h, &id).is_none());
}
