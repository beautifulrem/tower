//! Store and infrastructure (backend evolution WP6b): one Tower per data folder (F-036), phone actions that finish
//! once started (F-038), and the merge queue's re-verification (F-031).

mod common;
#[path = "common/goals.rs"]
mod goals;
#[path = "common/phone.rs"]
mod phone;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, MergeQueueStatus, Settings};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
use tower_supervisor::{NewGoalInput, NullSink, Paths, Supervisor};

use common::{config, git, new_repo, start, temp_root};

struct Harness {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    repo: PathBuf,
    sup: Supervisor,
}

async fn harness(scenario: &str) -> Harness {
    let (tmp, root) = temp_root();
    let repo = new_repo(&root, &[]);
    let sup = start(&root, "fake_pi.py", &[("PI_FAKE_SCENARIO", scenario)], Arc::new(NullSink)).await;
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
    goals::summary(&h.sup, id)
}

async fn wait_for(h: &Harness, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    goals::wait_for(&h.sup, id, Duration::from_secs(60), pred).await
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

    let second = Supervisor::start(config(&h.root, &[("PI_FAKE_SCENARIO", "hold")]), Arc::new(NullSink)).await;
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

    let sup = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "hold")]), Arc::new(NullSink)).await.unwrap();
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

    let held = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "pass")]), Arc::new(NullSink)).await;
    if let Ok(s) = &held {
        s.shutdown().await;
    }
    let refused = held.is_err();
    drop(held);
    // The other process dies without letting go.
    let _ = child.0.kill();
    let _ = child.0.wait();
    let after = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "pass")]), Arc::new(NullSink)).await;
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
    let port = phone::page_on(&h.sup);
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

/// A goal ratified while the accepted goal it depends on is being verified again waits, and starts once the
/// acceptance is carried over.
#[tokio::test(flavor = "multi_thread")]
async fn a_carried_acceptance_starts_the_goal_that_waited_for_it() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt && sleep 2")).await;
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    let waits = Contract { depends_on: vec![id.clone()], ..contract_with("test -f done.txt") };
    let second = create_with(&h, waits).await;
    wait_reverified(&h, &id).await;
    assert_eq!(summary(&h, &id).state, LifecycleState::Accepted);
    wait_for(&h, &second, |g| g.state == LifecycleState::InReview).await;
    let trace = |id: &str| h.sup.trace(id, None, 2000).unwrap();
    let at = |id: &str, kind: &str| trace(id).iter().filter(|e| e.event.name() == kind).map(|e| e.at).max().unwrap();
    assert!(at(&second, "run_started") >= at(&id, "verify_finished"), "it waited");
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

/// The events after the first `from`, once the preflight still running then has ended and anything queued behind it
/// has had time to start. A preflight cut off records nothing about your code (F-093), so its end is not in the log:
/// this waits for its `baseline_result` (a stop that did not reach it, so it ran its 20 s criterion out) or for longer
/// than that criterion can run, then for what waited behind it, which starts within moments of its end.
async fn after_the_preflight(h: &Harness, id: &str, from: usize) -> Vec<EventKind> {
    let deadline = std::time::Instant::now() + Duration::from_secs(25);
    while std::time::Instant::now() < deadline && !events(h, id)[from..].iter().any(|e| e.name() == "baseline_result") {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_secs(5)).await;
    events(h, id).split_off(from)
}

/// A verification asked for while another (the agent's first-run preflight) was still running waits for it; a pause
/// cancels both. The paused goal stays paused: nothing verifies it once the cancelled one has wound down.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_drops_the_verification_queued_behind_the_one_it_cancels() {
    let h = harness("pass").await;
    // Long, so the preflight is still running when the agent has submitted and when you pause (asserted below).
    let id = create_with(&h, contract_with("sleep 20; test -f done.txt")).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Claimed).await;
    h.sup.retry_verify(&id).await.unwrap();
    let before = events(&h, &id);
    h.sup.pause(&id).await.unwrap();
    // The case this is about: the preflight was still running at the pause (no result yet), and no verification had
    // begun (the agent's and yours waited behind it).
    assert!(!before.iter().any(|e| e.name() == "baseline_result"), "the preflight was still running: {before:#?}");
    assert!(!before.iter().any(|e| e.name() == "pinned"), "nothing had begun verifying it: {before:#?}");

    let later = after_the_preflight(&h, &id, before.len()).await;
    let g = summary(&h, &id);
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
/// start runs the re-verification you asked for, which settles the entry as any would, so it is never stuck there and
/// never called ready on git's word alone (F-031).
#[tokio::test(flavor = "multi_thread")]
async fn a_queue_entry_a_quit_left_retesting_is_checked_again_at_start() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let started = count(&h, &id, "verify_started");
    h.sup.shutdown().await;
    let Harness { _tmp, root, repo, sup } = h;
    drop(sup);
    tower_store::Store::open(&root.join("tower/tower.db"))
        .unwrap()
        .update_merge_queue_status(&id, MergeQueueStatus::Retesting, &[])
        .unwrap();

    let sup = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "pass")]), Arc::new(NullSink)).await.unwrap();
    let h = Harness { _tmp, root, repo, sup };
    wait_reverified(&h, &id).await;

    let ran = count(&h, &id, "verify_started");
    let status = queue_entry(&h, &id).map(|e| e.status);
    let state = summary(&h, &id).state;
    h.sup.shutdown().await;
    assert_eq!(ran, started + 1, "the re-verification you asked for ran: {:#?}", events(&h, &id));
    assert_eq!(status, Some(MergeQueueStatus::Ready));
    assert_eq!(state, LifecycleState::Accepted);
}

/// Startup recovery must register pending merge-queue re-verifications before the integration watcher runs its initial
/// `merge_queue::check_all` tick; otherwise the watcher overwrites `Retesting` to `Ready` and recovery skips the
/// re-verification. Leaving a second goal in `Running` forces `recover()` to await `end_run()` before inspecting the
/// merge queue, reliably exposing the race if background loops start too early. Uses a human-only criterion so it runs
/// everywhere without requiring a platform sandbox.
#[tokio::test(flavor = "multi_thread")]
async fn a_retesting_queue_entry_is_never_overwritten_before_recovery_runs() {
    let human_contract = || {
        let mut contract = Contract::quick("Create done.txt", None, Lang::En);
        contract.criteria =
            vec![Criterion { id: "C1".into(), title: "Human check".into(), kind: CriterionKind::Human }];
        contract
    };
    let mut h = harness("pass").await;
    let id = create_with(&h, human_contract()).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    h.sup.human_check(&id, "C1", true).unwrap();
    h.sup.accept(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Accepted).await;
    h.sup.enqueue_merge(&id).await.unwrap();

    let other = create_with(&h, human_contract()).await;
    wait_for(&h, &other, |g| g.state == LifecycleState::InReview).await;

    for iteration in 0..5 {
        let started = count(&h, &id, "verify_started");
        h.sup.shutdown().await;
        let Harness { _tmp, root, repo, sup } = h;
        drop(sup);
        {
            let mut store = tower_store::Store::open(&root.join("tower/tower.db")).unwrap();
            store.update_merge_queue_status(&id, MergeQueueStatus::Retesting, &[]).unwrap();
            store
                .transition(
                    &other,
                    tower_core::lifecycle::Transition::RequestChanges,
                    None,
                    "left running before restart",
                )
                .unwrap();
        }

        let sup = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "pass")]), Arc::new(NullSink)).await.unwrap();
        h = Harness { _tmp, root, repo, sup };
        wait_reverified(&h, &id).await;
        wait_for(&h, &other, |g| g.state == LifecycleState::InReview).await;

        let ran = count(&h, &id, "verify_started");
        let status = queue_entry(&h, &id).map(|e| e.status);
        let state = summary(&h, &id).state;
        assert_eq!(
            ran,
            started + 1,
            "iteration {iteration}: startup recovery must run the re-verification before the watcher checks the queue: {:#?}",
            events(&h, &id)
        );
        assert_eq!(status, Some(MergeQueueStatus::Ready));
        assert_eq!(state, LifecycleState::Accepted);
    }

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

    let sup = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "pass")]), Arc::new(NullSink)).await.unwrap();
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

/// What keeps an accept from writing its branch is said in words with a way on, and a branch you changed is never
/// moved.
#[tokio::test(flavor = "multi_thread")]
async fn an_accept_your_branches_stop_says_which_and_leaves_them_alone() {
    let h = harness("pass").await;
    let id = create(&h).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    git(&h.repo, &["branch", "tower"]);
    let blocked = h.sup.accept(&id).await.unwrap_err().to_string();
    git(&h.repo, &["branch", "-m", "tower", "mine"]);
    let branch = h.sup.accept(&id).await.unwrap();
    assert!(blocked.starts_with("Your repository has a branch named tower,"), "{blocked}");

    h.sup.request_changes(&id, "One more thing", Vec::new()).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview && g.run_no >= 2).await;
    git(&h.repo, &["checkout", "--quiet", &branch]);
    let checked_out = h.sup.accept(&id).await.unwrap_err().to_string();
    assert!(checked_out.starts_with(&format!("{branch} is checked out in ")), "{checked_out}");

    git(&h.repo, &["commit", "--quiet", "--amend", "-m", "my words"]);
    let yours = git(&h.repo, &["rev-parse", "HEAD"]);
    git(&h.repo, &["checkout", "--quiet", "main"]);
    let changed = h.sup.accept(&id).await.unwrap_err().to_string();
    assert!(changed.starts_with(&format!("{branch} is not where Tower left it")), "{changed}");
    assert_eq!(git(&h.repo, &["rev-parse", &branch]), yours);

    git(&h.repo, &["branch", "-m", &branch, "kept"]);
    assert_eq!(h.sup.accept(&id).await.unwrap(), branch, "written anew");
    h.sup.shutdown().await;
}

/// A repository on no branch says so, instead of claiming that it has no commits.
#[tokio::test(flavor = "multi_thread")]
async fn a_detached_repository_without_main_asks_for_a_branch() {
    let h = harness("pass").await;
    git(&h.repo, &["branch", "-m", "main", "trunk"]);
    git(&h.repo, &["checkout", "--quiet", "--detach"]);
    let err = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap_err().to_string();
    assert!(err.contains("on no branch"), "{err}");
    git(&h.repo, &["checkout", "--quiet", "trunk"]);
    assert_eq!(h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap().base_branch, "trunk");
    h.sup.shutdown().await;
}

// ---- Review round 1 ---------------------------------------------------------------------------------------------

/// Waits until a verification begun after `finished` verifications has recorded its result and moved the goal on.
async fn wait_verified_after(h: &Harness, id: &str, finished: usize) {
    for _ in 0..1200 {
        if count(h, id, "verify_finished") > finished && summary(h, id).state != LifecycleState::Verifying {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never verified again: {:#?}", h.sup.trace(id, None, 40).unwrap());
}

/// Accepted work stays accepted work until you hand it back (ADR-245): a re-verification that could not run (the
/// project's setup failed) pauses the goal, and verifying it again from that card still judges accepted work. Its
/// criterion fails, so it is paused with the reason; Tower never hands it to the agent on its own.
#[tokio::test(flavor = "multi_thread")]
async fn accepted_work_verified_again_from_a_pause_is_never_reworked_on_towers_own() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let runs = summary(&h, &id).run_no;
    let project = summary(&h, &id).project_id;
    h.sup.update_project(&project, &patch("main", "exit 3")).unwrap();
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;
    let g = summary(&h, &id);
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::VerifyEnvError)));
    let card = wait_inbox(&h, &id, InboxKind::Paused).await;
    // The setup works again; the work no longer passes.
    h.sup.update_project(&project, &patch("main", "")).unwrap();
    std::fs::remove_file(workspace(&h, &id).join("done.txt")).unwrap();
    let finished = count(&h, &id, "verify_finished");

    // "Verify again", the card's first way out.
    h.sup.answer(&card.id, card.options.first().unwrap()).await.unwrap();
    wait_verified_after(&h, &id, finished).await;

    let g = summary(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(PauseReason::VerifyFailedLimit)),
        "{:#?}",
        events(&h, &id)
    );
    assert_eq!(g.run_no, runs, "no automatic rework of accepted work");
}

/// You changed a file of accepted work yourself: the branch holds what you accepted, not your change, so deleting the
/// workspace has to be said, and "Clean all" leaves it out.
#[tokio::test(flavor = "multi_thread")]
async fn your_own_change_after_you_accepted_is_not_cleaned_up_unsaid() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    h.sup.update_project(&summary(&h, &id).project_id, &patch("main", "exit 3")).unwrap();
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;
    h.sup.write_file(&id, "done.txt", "mine\n").await.unwrap();
    h.sup.abandon(&id).await.unwrap();

    let listed = h.sup.storage_inventory().await.unwrap();
    let shown: Vec<_> = listed.goals.iter().map(|g| (g.reclaimable, g.unaccepted)).collect();
    assert_eq!(shown, [(false, true)]);
    let refused = h.sup.remove_workspace(&id, false).await.unwrap_err().to_string();
    assert!(refused.contains("since you last accepted are in no branch"), "{refused}");
    assert_eq!(std::fs::read_to_string(workspace(&h, &id).join("done.txt")).unwrap(), "mine\n");
}

/// Honest use: work you hand back to the agent after accepting it is the agent's again; a verification of it that
/// fails is reworked automatically, as for any goal.
#[tokio::test(flavor = "multi_thread")]
async fn work_sent_back_after_acceptance_is_reworked_as_before() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt && test ! -f later.txt")).await;
    let runs = summary(&h, &id).run_no;
    // What the agent's next snapshot will hold, so its verification fails.
    std::fs::write(workspace(&h, &id).join("later.txt"), "not wanted\n").unwrap();

    h.sup.request_changes(&id, "One more thing", Vec::new()).await.unwrap();
    // The run you asked for, then the rework Tower started on its own once its verification failed.
    let g = wait_for(&h, &id, |g| g.run_no >= runs + 2).await;

    h.sup.shutdown().await;
    assert!(g.run_no >= runs + 2, "{g:#?}");
}

/// The contract was amended while accepted work was being verified again: the pass verified the contract as it was,
/// not the one that now stands, so the acceptance does not carry over and the goal goes to review (ADR-242/245).
#[tokio::test(flavor = "multi_thread")]
async fn an_amendment_while_accepted_work_is_verified_again_sends_it_to_review() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("sleep 5; test -f done.txt")).await;
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria[0].title = "done.txt exists (amended)".into();
    h.sup.amend_contract(&id, amended).await.unwrap();

    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", events(&h, &id));
    assert!(queued.is_none(), "{queued:?}");
}

/// Tower stopped between recording that changed work passed and moving the goal on (a crash in that moment): at the
/// next start the work is still not what you accepted, so it goes to review. What you accepted is read from your
/// acceptance, never from the last verification's record.
#[tokio::test(flavor = "multi_thread")]
async fn a_re_verification_cut_off_after_its_record_does_not_carry_changed_work() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("sleep 5; test -f done.txt")).await;
    std::fs::write(workspace(&h, &id).join("later.txt"), "changed after acceptance\n").unwrap();
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Verifying).await;
    let detail = h.sup.goal(&id).unwrap();
    let (pin, version) = (detail.pin.clone().unwrap(), detail.contract.version);
    h.sup.shutdown().await;
    let Harness { _tmp, root, repo, sup } = h;
    drop(sup);
    // What the quit cut off winds down (a real quit ends the process).
    tokio::time::sleep(Duration::from_secs(3)).await;
    // What it had recorded before the crash: the changed work passed.
    tower_store::Store::open(&root.join("tower/tower.db"))
        .unwrap()
        .append(
            &id,
            EventKind::VerifyFinished {
                pin,
                passed: true,
                env_error: false,
                contract_version: Some(version),
                tree: None,
                inputs: None,
            },
        )
        .unwrap();

    let sup = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "pass")]), Arc::new(NullSink)).await.unwrap();
    let h = Harness { _tmp, root, repo, sup };
    wait_reverified(&h, &id).await;

    let g = summary(&h, &id);
    let queued = queue_entry(&h, &id);
    h.sup.shutdown().await;
    assert_eq!(g.state, LifecycleState::InReview, "{:#?}", events(&h, &id));
    assert!(queued.is_none(), "{queued:?}");
}

/// Tower quits while the agent's first-run preflight runs and the verification of its submitted work waits behind it:
/// nothing starts that verification in the Tower that quit (the next start verifies the goal).
#[tokio::test(flavor = "multi_thread")]
async fn a_verification_queued_behind_a_preflight_does_not_start_after_quit() {
    let h = harness("pass").await;
    let id = create_with(&h, contract_with("sleep 20; test -f done.txt")).await;
    // Submitted, and its run is over (a quit pauses a run still going, which drops what waits behind the preflight).
    wait_for(&h, &id, |g| g.state == LifecycleState::Claimed).await;
    assert!(count(&h, &id, "run_ended") >= 1, "{:#?}", events(&h, &id));
    let before = events(&h, &id);
    h.sup.shutdown().await;
    // The preflight was still running at the quit, and the agent's verification waited behind it.
    assert!(!before.iter().any(|e| e.name() == "baseline_result"), "the preflight was still running: {before:#?}");
    assert!(!before.iter().any(|e| e.name() == "pinned"), "nothing had begun verifying it: {before:#?}");

    let later = after_the_preflight(&h, &id, before.len()).await;
    // Stops whatever a failure of this test started.
    h.sup.shutdown().await;
    assert!(
        !later.iter().any(|e| e.name() == "pinned" || e.name() == "verify_started"),
        "nothing verified it after the quit: {later:#?}"
    );
}

/// A queue check while a goal is being verified again (another goal added, a reorder, another retest ending) leaves
/// its entry retesting: it is called ready only once that verification has ended (F-031).
#[tokio::test(flavor = "multi_thread")]
async fn a_queue_check_while_a_goal_is_verified_again_leaves_it_retesting() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let project = summary(&h, &id).project_id;

    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    let queue = h.sup.check_merge_queue(&project).await.unwrap();
    let during = queue.iter().find(|e| e.goal_id == id).map(|e| e.status);
    wait_reverified(&h, &id).await;

    let after = queue_entry(&h, &id).map(|e| e.status);
    h.sup.shutdown().await;
    assert_eq!(during, Some(MergeQueueStatus::Retesting), "{queue:?}");
    assert_eq!(after, Some(MergeQueueStatus::Ready));
}

/// Runs `sql` on Tower's store from outside, as a full disk or a damaged file would get in its way.
fn meddle(h: &Harness, sql: &str) {
    let db = Paths::new(h.root.join("tower")).db();
    let run = "import sqlite3, sys\ndb = sqlite3.connect(sys.argv[1], timeout=20)\ndb.executescript(sys.argv[2])\n";
    assert!(Command::new("python3").args(["-c", run]).arg(db).arg(sql).status().unwrap().success());
}

/// The state of `id` can no longer be changed.
fn freeze(h: &Harness, id: &str) {
    meddle(
        h,
        &format!(
            "CREATE TRIGGER frozen BEFORE INSERT ON events WHEN NEW.kind = 'state_changed' AND NEW.goal_id = '{id}'
             BEGIN SELECT RAISE(ABORT, 'frozen'); END;"
        ),
    );
}

/// A run whose first message cannot be recorded stops there: the goal pauses with a card you can retry from. It stayed
/// "running" with an engine nobody had spoken to.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_first_message_cannot_be_recorded_pauses_the_goal() {
    let h = harness("pass").await;
    meddle(
        &h,
        "CREATE TRIGGER mute BEFORE INSERT ON events WHEN NEW.kind = 'injected'
         BEGIN SELECT RAISE(ABORT, 'mute'); END;",
    );
    let id = create_with(&h, contract_with("test -f done.txt")).await;
    wait_inbox(&h, &id, InboxKind::Paused).await;
    assert_eq!(summary(&h, &id).pause_reason, Some(PauseReason::PrepareFailed));
    assert_eq!(count(&h, &id, "run_ended"), 1, "its engine was stopped");

    meddle(&h, "DROP TRIGGER mute;");
    h.sup.resume(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
}

/// "Verify again" that fails before anything is verified does not leave the entry ready, as if it had passed: it waits
/// for a check again (F-031).
#[tokio::test(flavor = "multi_thread")]
async fn a_re_verification_that_never_began_does_not_read_as_ready() {
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let started = count(&h, &id, "verify_started");
    freeze(&h, &id);
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;

    assert_eq!(count(&h, &id, "verify_started"), started, "nothing was verified");
    assert_eq!(summary(&h, &id).state, LifecycleState::Accepted);
    assert_eq!(queue_entry(&h, &id).map(|e| e.status), Some(MergeQueueStatus::Queued));
}

/// One goal whose merge cannot be recorded does not keep the others waiting (F-061).
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_that_cannot_be_recorded_does_not_stop_the_round() {
    let h = harness("pass").await;
    let mut ids = Vec::new();
    for _ in 0..2 {
        let id = create_with(&h, contract_with("test -f done.txt")).await;
        wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
        let branch = h.sup.accept(&id).await.unwrap();
        git(&h.repo, &["merge", "-q", "--no-edit", "-X", "ours", &branch]);
        ids.push(id);
    }
    freeze(&h, &ids[0]);
    assert!(h.sup.check_integration().await.is_err(), "the failure is still told");
    let first = summary(&h, &ids[0]).state;
    let second = summary(&h, &ids[1]).state;
    assert_eq!((first, second), (LifecycleState::Accepted, LifecycleState::Integrated));
}

/// Whether another process can take `lock` now.
fn free_to_another_process(lock: &Path) -> bool {
    let probe = "import fcntl, sys\nf = open(sys.argv[1], 'a')\ntry:\n    fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)\n    \
                 print('free')\nexcept OSError:\n    print('taken')\n";
    let out = Command::new("python3").args(["-c", probe]).arg(lock).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(said == "free" || said == "taken", "{said} {}", String::from_utf8_lossy(&out.stderr));
    said == "free"
}

/// A Tower that has quit keeps its data folder until its process ends: what it is still winding down (a cut-off
/// verification, a phone action carried out) may write there, and an update's restart starts the next Tower a moment
/// before this process exits (F-036).
#[tokio::test(flavor = "multi_thread")]
async fn a_tower_that_has_quit_keeps_its_folder_until_its_process_ends() {
    let h = harness("pass").await;
    h.sup.shutdown().await;
    assert!(!free_to_another_process(&h.root.join("tower/tower.lock")), "taken while this process lives");
}

/// Honest use: a Tower started while the last one's process is still ending (an update's restart) waits a moment for
/// it instead of refusing.
#[tokio::test(flavor = "multi_thread")]
async fn a_tower_started_while_the_last_one_ends_waits_for_it() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    std::fs::create_dir_all(root.join("tower")).unwrap();
    let lock = root.join("tower/tower.lock");
    let script = "import fcntl, sys, time\nf = open(sys.argv[1], 'a')\nfcntl.flock(f, fcntl.LOCK_EX)\n\
                  print('locked', flush=True)\ntime.sleep(1.5)\n";
    let mut child = Child(
        Command::new("python3").args(["-c", script]).arg(&lock).stdout(std::process::Stdio::piped()).spawn().unwrap(),
    );
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(child.0.stdout.take().unwrap()), &mut line).unwrap();
    assert_eq!(line.trim(), "locked");

    let started = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "pass")]), Arc::new(NullSink)).await;
    if let Ok(s) = &started {
        s.shutdown().await;
    }
    assert!(started.is_ok(), "{:?}", started.err());
}

// ---- F-060: a goal's port block goes back when the goal ends ------------------------------------------------------

fn port_block(h: &Harness, goal: &str) -> Option<tower_supervisor::ports_pool::PortAllocation> {
    tower_supervisor::ports_pool::get_for_root(&h.root.join("tower"), goal)
}

/// A merged goal archived by Tower a day later gives back what an archive of yours does: its port block.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_archived_a_day_after_merging_gives_its_ports_back() {
    let h = harness("pass").await;
    let id = create(&h).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    let branch = h.sup.accept(&id).await.unwrap();
    git(&h.repo, &["merge", "--quiet", "--ff-only", &branch]);
    h.sup.check_integration().await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Integrated).await;
    assert!(port_block(&h, &id).is_some(), "still the goal's while it is not archived");
    // A day passes.
    let day_ago = format!("UPDATE events SET at = at - 90000000 WHERE goal_id = '{id}'");
    let aged = Command::new("sqlite3").arg(h.root.join("tower/tower.db")).arg(day_ago).status().unwrap();
    assert!(aged.success());
    h.sup.check_integration().await.unwrap();
    wait_for(&h, &id, |g| g.state == LifecycleState::Archived).await;
    assert_eq!(port_block(&h, &id), None);
}

/// Blocks an older Tower never gave back are released at start; a goal that has not ended keeps its own.
#[tokio::test(flavor = "multi_thread")]
async fn starting_tower_releases_the_ports_of_goals_that_ended() {
    let h = harness("hold").await;
    let (ended, held) = (create(&h).await, create(&h).await);
    for id in [&ended, &held] {
        wait_for(&h, id, |g| g.state == LifecycleState::Running && g.needs_you > 0).await;
    }
    h.sup.abandon(&ended).await.unwrap();
    let block = port_block(&h, &held).expect("a running goal has a block");
    h.sup.shutdown().await;
    for leaked in [ended.as_str(), "G-9999"] {
        tower_supervisor::ports_pool::allocate_for_root(&h.root.join("tower"), leaked).unwrap();
    }
    let Harness { _tmp, root, repo, sup } = h;
    drop(sup);

    let sup = Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", "hold")]), Arc::new(NullSink)).await.unwrap();
    let h = Harness { _tmp, root, repo, sup };
    assert_eq!((port_block(&h, &ended), port_block(&h, "G-9999")), (None, None));
    assert_eq!(port_block(&h, &held), Some(block));
    h.sup.shutdown().await;
}

/// A goal that can be given no ports runs without them and says so, instead of naming a block it does not have. The
/// list of blocks cannot be written here, which ends as a range with none left does.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_that_gets_no_ports_says_so() {
    let h = harness("pass").await;
    std::fs::create_dir(h.root.join("tower/port-pool.json")).unwrap();
    let id = create(&h).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    assert_eq!(port_block(&h, &id), None);
    assert_eq!(count(&h, &id, "port_block_allocated"), 0);
    let said = |e: &EventKind| matches!(e, EventKind::Note { text, tower: true, .. } if text.contains("TOWER_PORT_"));
    assert_eq!(events(&h, &id).iter().filter(|e| said(e)).count(), 1, "{:#?}", events(&h, &id));
}

/// Goals an older Tower let wait for each other: one of them pauses with a card that names the circle, and starting
/// it from there is what lets the others start in turn.
#[tokio::test(flavor = "multi_thread")]
async fn goals_that_already_wait_for_each_other_ask_you() {
    let h = harness("pass").await;
    h.sup.save_settings(Settings { max_concurrent: 1, ..h.sup.settings() }).unwrap();
    let after = |id: &str| Contract { depends_on: vec![id.into()], ..contract_with("test -f done.txt") };
    let holds = create_with(&h, contract_with("sleep 5; test -f done.txt")).await;
    let first = create_with(&h, after(&holds)).await;
    let second = create_with(&h, after(&first)).await;
    meddle(
        &h,
        &format!("UPDATE goals SET contract = json_set(contract, '$.depends_on[0]', '{second}') WHERE id = '{first}'"),
    );
    // Saving the settings schedules.
    h.sup.save_settings(h.sup.settings()).unwrap();
    let card = wait_inbox(&h, &first, InboxKind::Paused).await;
    assert!(card.body.contains(&format!("{first} → {second} → {first}")), "{card:?}");
    h.sup.save_settings(h.sup.settings()).unwrap();
    assert_eq!(summary(&h, &second).state, LifecycleState::Ready, "one card is enough");

    h.sup.answer(&card.id, "Retry").await.unwrap();
    wait_for(&h, &first, |g| g.state == LifecycleState::InReview).await;
    h.sup.accept(&first).await.unwrap();
    wait_for(&h, &second, |g| g.state == LifecycleState::InReview).await;
}

// ---- A card goes when its cause is gone ---------------------------------------------------------------------------

/// A harness whose repository has a remote, and whose `gh` opens one pull request and answers what `github_reports` says.
async fn harness_with_github() -> Harness {
    use std::os::unix::fs::PermissionsExt;
    let (tmp, root) = temp_root();
    let repo = new_repo(&root, &[]);
    git(&root, &["init", "--quiet", "--bare", "origin.git"]);
    git(&repo, &["remote", "add", "origin", root.join("origin.git").to_str().unwrap()]);
    let gh = root.join("bin/gh");
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let script = "#!/bin/sh\n[ \"$1 $2\" = \"pr create\" ] && exec echo https://example.com/o/r/pull/1\nexec cat ";
    std::fs::write(&gh, format!("{script}'{}'\n", root.join("pr.json").display())).unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", root.join("bin").display(), std::env::var("PATH").unwrap());
    let env = [("PI_FAKE_SCENARIO", "pass"), ("PATH", path.as_str())];
    let sup = start(&root, "fake_pi.py", &env, Arc::new(NullSink)).await;
    Harness { _tmp: tmp, root, repo, sup }
}

async fn github_reports(h: &Harness, state: &str, checks: &[(&str, &str)]) {
    let checks: Vec<_> = checks
        .iter()
        .map(|(name, end)| serde_json::json!({"name": name, "status": "COMPLETED", "conclusion": end}))
        .collect();
    let known = serde_json::json!({"state": state, "statusCheckRollup": checks});
    std::fs::write(h.root.join("pr.json"), known.to_string()).unwrap();
    h.sup.check_integration().await.unwrap();
}

/// "CI failed" is withdrawn once the checks no longer fail, and when the goal is merged or archived with it open.
#[tokio::test(flavor = "multi_thread")]
async fn a_ci_card_goes_once_the_checks_pass_or_the_goal_is_done() {
    let h = harness_with_github().await;
    let github_reports = async |state: &str, checks: &[(&str, &str)]| github_reports(&h, state, checks).await;
    let github_says = async |state: &str, check: &str| github_reports(state, &[("test", check)]).await;
    let open = |id: &str| h.sup.inbox().unwrap().iter().any(|i| i.goal_id == id && i.kind == InboxKind::CiFailed);

    for archive in [true, false] {
        let id = create(&h).await;
        wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
        h.sup.accept(&id).await.unwrap();
        h.sup.push(&id, true).await.unwrap();
        github_says("OPEN", "FAILURE").await;
        assert!(open(&id), "the failure is shown");
        github_says("OPEN", "SUCCESS").await;
        assert!(!open(&id), "the checks pass now");
        github_says("OPEN", "FAILURE").await;
        assert!(open(&id), "they fail again");
        // Another check fails instead, then both, then one is fixed: the card names what fails now.
        for failing in [vec!["lint"], vec!["test", "lint"], vec!["lint"]] {
            let checks: Vec<_> = failing.iter().map(|name| (*name, "FAILURE")).collect();
            github_reports("OPEN", &checks).await;
            let cards: Vec<_> = h.sup.inbox().unwrap().into_iter().filter(|i| i.goal_id == id).collect();
            assert_eq!(cards.len(), 1, "{cards:?}");
            assert_eq!(cards[0].title, format!("CI failed: {}", failing.join(", ")));
        }
        if archive {
            h.sup.archive(&id, false).await.unwrap();
        } else {
            github_says("MERGED", "FAILURE").await;
            assert_eq!(summary(&h, &id).state, LifecycleState::Integrated);
        }
        assert!(!open(&id), "archived: {archive}");
    }
}

// ---- What you write beside an option reaches the agent, or is refused ----------------------------------------------

/// The last first message an engine took for the goal (the trace comes newest first).
fn opening(h: &Harness, id: &str) -> String {
    let trace = h.sup.trace(id, None, 400).unwrap();
    let prompt = |e: tower_core::view::TraceEntry| match e.event {
        EventKind::Injected { channel, text, .. } if channel == "prompt" => Some(text),
        _ => None,
    };
    trace.into_iter().find_map(prompt).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_note_reaches_the_agent_or_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    const NOTE: &str = "Half-cents round up";
    // In the answer itself, which the agent reads before it goes on: a question, and a "Deny".
    for (scenario, kind, option) in [("ask", InboxKind::Question, "b"), ("approval", InboxKind::Approval, "Deny")] {
        let h = harness(scenario).await;
        let id = create(&h).await;
        let card = wait_inbox(&h, &id, kind).await;
        h.sup.answer_with_note(&card.id, option, NOTE).await.unwrap();
        wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
        let heard = std::fs::read_to_string(workspace(&h, &id).join("done.txt")).unwrap();
        assert_eq!(heard, format!("{option}\n{NOTE}\n"), "{scenario}");
    }

    // A pause: with the run that "Continue" starts. "Abandon" starts none, so the note is refused and the card stays.
    let h = harness("idle").await;
    let id = create(&h).await;
    let card = wait_inbox(&h, &id, InboxKind::Paused).await;
    let refused = h.sup.answer_with_note(&card.id, "Abandon this goal", NOTE).await.unwrap_err().to_string();
    assert!(refused.contains("does not start the agent"), "{refused}");
    assert_eq!(wait_inbox(&h, &id, InboxKind::Paused).await.id, card.id);
    h.sup.answer_with_note(&card.id, "Continue", NOTE).await.unwrap();
    wait_for(&h, &id, |_| opening(&h, &id).contains(NOTE)).await;

    // Failed checks: beside "Send the failures to the agent", and written alone, which means the same.
    let h = harness_with_github().await;
    for option in ["Send the failures to the agent", NOTE] {
        let id = create(&h).await;
        wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
        h.sup.accept(&id).await.unwrap();
        h.sup.push(&id, true).await.unwrap();
        github_reports(&h, "OPEN", &[("test", "FAILURE")]).await;
        let card = wait_inbox(&h, &id, InboxKind::CiFailed).await;
        let refused = h.sup.answer_with_note(&card.id, "Leave it", NOTE).await;
        assert!(refused.is_err(), "nothing reads a note left with \"Leave it\"");
        let note = if option == NOTE { "" } else { NOTE };
        // Without GitHub's answer there is nothing to send: the card stays, to try again with the same words.
        let gh = h.root.join("bin/gh");
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o644)).unwrap();
        h.sup.answer_with_note(&card.id, option, note).await.unwrap_err();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(wait_inbox(&h, &id, InboxKind::CiFailed).await.id, card.id);
        h.sup.answer_with_note(&card.id, option, note).await.unwrap();
        wait_for(&h, &id, |_| opening(&h, &id).contains(NOTE)).await;
        assert!(opening(&h, &id).contains("### test"), "{option}: the failures go with it");
    }

    // "Verify again" runs no agent: refused, and the card is still there.
    let h = harness("pass").await;
    let id = accepted_and_queued(&h, contract_with("test -f done.txt")).await;
    let project = summary(&h, &id).project_id;
    h.sup.update_project(&project, &patch("main", "exit 3")).unwrap();
    h.sup.reverify_merge_queue_entry(&id).await.unwrap();
    wait_reverified(&h, &id).await;
    let card = wait_inbox(&h, &id, InboxKind::Paused).await;
    for option in &card.options {
        assert!(h.sup.answer_with_note(&card.id, option, NOTE).await.is_err(), "{option}");
    }
    assert_eq!(wait_inbox(&h, &id, InboxKind::Paused).await.id, card.id);
}

// ---- Approving a held-out draft writes a new file, or nothing ---------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn approving_a_draft_never_overwrites() {
    let h = harness("pass").await;
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    std::fs::create_dir_all(h.repo.join("holdout")).unwrap();
    let mine = h.repo.join("holdout/boundary.test.js");
    std::fs::write(&mine, "// mine\n").unwrap();
    for name in ["boundary.test.js", "holdout/boundary.test.js", "./boundary.test.js"] {
        let refused = h.sup.ratify_holdout_draft(&p.id, name, "// the draft\n").await.unwrap_err().to_string();
        assert!(refused.contains("holdout/boundary.test.js"), "{refused}");
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "// mine\n");
    }
    assert_eq!(h.sup.ratify_holdout_draft(&p.id, "new.test.js", "// new\n").await.unwrap(), "holdout/new.test.js");
    assert_eq!(std::fs::read_to_string(h.repo.join("holdout/new.test.js")).unwrap(), "// new\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_holdout_registration_is_said() {
    let h = harness("pass").await;
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    let refuse =
        "CREATE TRIGGER refuse BEFORE UPDATE ON projects BEGIN SELECT RAISE(ABORT, 'projects are frozen'); END;";
    meddle(&h, refuse);
    let failed = h.sup.ratify_holdout_draft(&p.id, "new.test.js", "// new\n").await.unwrap_err().to_string();
    assert!(failed.contains("projects are frozen"), "{failed}");
    assert!(!h.repo.join("holdout/new.test.js").exists(), "a file no one registered would be shown to the agent");

    meddle(&h, "DROP TRIGGER refuse;");
    h.sup.ratify_holdout_draft(&p.id, "new.test.js", "// new\n").await.unwrap();
    assert!(h.repo.join("holdout/new.test.js").exists());
    assert!(h.sup.projects().unwrap()[0].holdout_files.contains(&"holdout/**".to_string()));
}
