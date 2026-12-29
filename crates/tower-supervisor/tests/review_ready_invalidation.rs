//! Regression tests ensuring `InboxKind::ReviewReady` is withdrawn whenever
//! human edits, rollbacks, or contract amendments invalidate verification,
//! and stays withdrawn across `Supervisor::start` restarts.

mod common;
#[path = "common/goals.rs"]
mod goals;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind};
use tower_core::{EventKind, Lang, LifecycleState, PauseReason};
use tower_supervisor::{NewGoalInput, NullSink, Supervisor};

use common::{config, new_repo, start, temp_root};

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

fn quick_contract() -> Contract {
    let mut c = Contract::quick("create done.txt", None, Lang::En);
    c.criteria =
        vec![Criterion { id: "C1".into(), title: "done.txt looks good".into(), kind: CriterionKind::Human {} }];
    c
}

async fn create_in_review(h: &Harness) -> String {
    let project_id = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap().id;
    let id = h
        .sup
        .create_goal(NewGoalInput { project_id, title: "create file".into(), contract: quick_contract(), ratify: true })
        .await
        .unwrap()
        .id;
    let g = goals::wait_for(&h.sup, &id, Duration::from_secs(60), |g| {
        matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)
    })
    .await;
    assert_eq!(
        g.state,
        LifecycleState::InReview,
        "expected goal to reach InReview, pause_reason={:?}, trace={:#?}",
        g.pause_reason,
        h.sup.trace(&id, None, 100).unwrap()
    );
    wait_review_ready(&h.sup, &id).await;
    id
}

async fn wait_review_ready(sup: &Supervisor, id: &str) {
    for _ in 0..1200 {
        if sup.inbox().unwrap().iter().any(|i| i.goal_id == id && i.kind == InboxKind::ReviewReady) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no ReviewReady item for {id}; trace: {:#?}", sup.trace(id, None, 100).unwrap());
}

fn review_ready_id(sup: &Supervisor, id: &str) -> Option<String> {
    sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::ReviewReady).map(|i| i.id)
}

fn has_review_ready(sup: &Supervisor, id: &str) -> bool {
    review_ready_id(sup, id).is_some()
}

fn summary(sup: &Supervisor, id: &str) -> GoalSummary {
    goals::summary(sup, id)
}

async fn restart(h: Harness, scenario: &str) -> (tempfile::TempDir, Supervisor) {
    let Harness { _tmp, root, sup, .. } = h;
    sup.shutdown().await;
    let restarted =
        Supervisor::start(config(&root, &[("PI_FAKE_SCENARIO", scenario)]), Arc::new(NullSink)).await.unwrap();
    (_tmp, restarted)
}

/// Scenario B: `write_file` on an `InReview` goal withdraws `ReviewReady` immediately and across restart.
#[tokio::test(flavor = "multi_thread")]
async fn write_file_withdraws_review_ready_across_restart() {
    let h = harness("pass").await;
    let id = create_in_review(&h).await;
    assert!(has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 1);

    h.sup.write_file(&id, "done.txt", "edited by human\n").await.unwrap();
    assert!(!has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 0);

    let (_tmp, restarted) = restart(h, "pass").await;
    assert!(!has_review_ready(&restarted, &id));
    assert_eq!(summary(&restarted, &id).needs_you, 0);
    restarted.shutdown().await;
}

/// Saving identical bytes via `write_file` leaves the verified snapshot unchanged and keeps `ReviewReady`.
#[tokio::test(flavor = "multi_thread")]
async fn same_content_write_file_preserves_review_ready_across_restart() {
    let h = harness("pass").await;
    let id = create_in_review(&h).await;
    let card_before = review_ready_id(&h.sup, &id).expect("ReviewReady card before no-op save");
    let pin_before = summary(&h.sup, &id).verified_pin.clone();
    assert!(pin_before.is_some());
    assert_eq!(summary(&h.sup, &id).needs_you, 1);

    // `fake_pi.py` ("pass") writes `"ok\n"` to `done.txt`.
    h.sup.write_file(&id, "done.txt", "ok\n").await.unwrap();
    assert_eq!(review_ready_id(&h.sup, &id).as_deref(), Some(card_before.as_str()));
    assert_eq!(summary(&h.sup, &id).needs_you, 1);
    assert_eq!(summary(&h.sup, &id).verified_pin, pin_before);

    let (_tmp, restarted) = restart(h, "pass").await;
    assert_eq!(review_ready_id(&restarted, &id).as_deref(), Some(card_before.as_str()));
    assert_eq!(summary(&restarted, &id).needs_you, 1);
    assert_eq!(summary(&restarted, &id).verified_pin, pin_before);
    restarted.shutdown().await;
}

/// Scenario C: `rollback` on an `InReview` goal withdraws `ReviewReady` immediately and across restart.
#[tokio::test(flavor = "multi_thread")]
async fn rollback_withdraws_review_ready_across_restart() {
    let h = harness("pass").await;
    let id = create_in_review(&h).await;
    assert!(has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 1);

    h.sup.rollback(&id, 1).await.unwrap();
    assert!(!has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 0);

    let (_tmp, restarted) = restart(h, "pass").await;
    assert!(!has_review_ready(&restarted, &id));
    assert_eq!(summary(&restarted, &id).needs_you, 0);
    restarted.shutdown().await;
}

/// A `rollback` that restores the already-verified pin leaves `ReviewReady` open immediately and across restart.
#[tokio::test(flavor = "multi_thread")]
async fn unchanged_pin_rollback_preserves_review_ready_across_restart() {
    let h = harness("pass").await;
    let id = create_in_review(&h).await;

    // Roll back to run 1's start pin, then re-verify so that pin itself is the verified pin.
    h.sup.rollback(&id, 1).await.unwrap();
    assert!(!has_review_ready(&h.sup, &id));
    h.sup.retry_verify(&id).await.unwrap();
    wait_review_ready(&h.sup, &id).await;
    let card_before = review_ready_id(&h.sup, &id).expect("ReviewReady card before no-op rollback");
    let pin_before = summary(&h.sup, &id).verified_pin.clone();
    assert!(pin_before.is_some());

    // Rolling back to run 1's start pin again leaves the snapshot unchanged.
    h.sup.rollback(&id, 1).await.unwrap();
    assert_eq!(review_ready_id(&h.sup, &id).as_deref(), Some(card_before.as_str()));
    assert_eq!(summary(&h.sup, &id).needs_you, 1);
    assert_eq!(summary(&h.sup, &id).verified_pin, pin_before);

    let (_tmp, restarted) = restart(h, "pass").await;
    assert_eq!(review_ready_id(&restarted, &id).as_deref(), Some(card_before.as_str()));
    assert_eq!(summary(&restarted, &id).needs_you, 1);
    assert_eq!(summary(&restarted, &id).verified_pin, pin_before);
    restarted.shutdown().await;
}

/// `revert_hunk` and `undo_rollback` also withdraw `ReviewReady`.
#[tokio::test(flavor = "multi_thread")]
async fn revert_hunk_and_undo_rollback_withdraw_review_ready() {
    let h = harness("pass").await;
    let id = create_in_review(&h).await;
    assert!(has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 1);

    h.sup.revert_hunk(&id, "done.txt", 0).await.unwrap();
    assert!(!has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 0);

    // Make a new change, re-verify to get a fresh ReviewReady card, roll back to run 1's start,
    // re-verify again, then undo_rollback back to the edited snapshot.
    h.sup.write_file(&id, "done.txt", "before rollback\n").await.unwrap();
    h.sup.retry_verify(&id).await.unwrap();
    wait_review_ready(&h.sup, &id).await;
    h.sup.rollback(&id, 1).await.unwrap();
    assert!(!has_review_ready(&h.sup, &id));

    h.sup.retry_verify(&id).await.unwrap();
    wait_review_ready(&h.sup, &id).await;
    assert_eq!(summary(&h.sup, &id).needs_you, 1);

    h.sup.undo_rollback(&id).await.unwrap();
    assert!(!has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 0);
    h.sup.shutdown().await;
}

/// Scenario E: `amend_contract` on an `InReview` goal withdraws `ReviewReady` and invalidates verification
/// immediately and across restart.
#[tokio::test(flavor = "multi_thread")]
async fn amend_contract_withdraws_review_ready_across_restart() {
    let h = harness("pass").await;
    let id = create_in_review(&h).await;
    assert!(has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 1);

    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria[0].title = "done.txt looks good (amended)".into();
    h.sup.amend_contract(&id, amended).await.unwrap();
    assert!(!has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 0);
    assert_eq!(summary(&h.sup, &id).verified_pin, None);

    // Check the Human criterion on the amended contract so `accept` reaches the verification check.
    h.sup.human_check(&id, "C1", true).unwrap();
    let err = h.sup.accept(&id).await.expect_err("amended contract must require re-verification").to_string();
    assert!(err.contains("verify again"), "expected stale-verification error, got: {err}");

    let (_tmp, restarted) = restart(h, "pass").await;
    assert!(!has_review_ready(&restarted, &id));
    assert_eq!(summary(&restarted, &id).needs_you, 0);
    assert_eq!(summary(&restarted, &id).verified_pin, None);
    let err = restarted.accept(&id).await.expect_err("amended contract must stay unverified after restart").to_string();
    assert!(err.contains("verify again"), "expected stale-verification error after restart, got: {err}");
    restarted.shutdown().await;
}

/// A verification started on contract v1 that completes after `amend_contract` updates the contract to v2
/// must not open a stale `ReviewReady` card, either immediately or after restart.
#[tokio::test(flavor = "multi_thread")]
async fn delayed_verification_after_amend_contract_does_not_open_review_ready() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    let (tmp, root) = temp_root();
    let repo = new_repo(&root, &[]);
    let gate_dir = root.join("verify-gate");
    let bin_dir = root.join("bin");
    std::fs::create_dir_all(&gate_dir).unwrap();
    std::fs::create_dir_all(&bin_dir).unwrap();
    let started = gate_dir.join("started");
    let release = gate_dir.join("release");

    // Wrap `git` so `git grep` (called by `find_sentinels` during verification) pauses until `release` exists.
    let shell_quote = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
    let orig_path = std::env::var("PATH").unwrap();
    let real_git = orig_path.split(':').map(|d| Path::new(d).join("git")).find(|p| p.is_file()).expect("git on PATH");
    let wrapper = bin_dir.join("git");
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in\n  *\" grep \"*)\n    : > {started}\n    i=0\n    while [ ! -e {release} ] && [ $i -lt 1200 ]; do sleep 0.05; i=$((i+1)); done\n    ;;\nesac\nexec {real_git} \"$@\"\n",
        started = shell_quote(&started),
        release = shell_quote(&release),
        real_git = shell_quote(&real_git),
    );
    std::fs::write(&wrapper, script).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();

    let path = format!("{}:{orig_path}", bin_dir.display());
    let sup = start(&root, "fake_pi.py", &[("PATH", &path), ("PI_FAKE_SCENARIO", "pass")], Arc::new(NullSink)).await;
    let h = Harness { _tmp: tmp, root, repo, sup };

    let project_id = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap().id;
    let id = h
        .sup
        .create_goal(NewGoalInput {
            project_id,
            title: "delayed verify".into(),
            contract: quick_contract(),
            ratify: true,
        })
        .await
        .unwrap()
        .id;

    // Wait until verification of v1 is running and blocked on `release`.
    for _ in 0..1200 {
        if started.exists() && summary(&h.sup, &id).state == LifecycleState::Verifying {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(started.exists(), "verification of v1 never reached gate");
    assert_eq!(summary(&h.sup, &id).state, LifecycleState::Verifying);

    // Amend contract to v2 while v1 verification is still in flight.
    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria[0].title = "done.txt looks good (v2)".into();
    h.sup.amend_contract(&id, amended).await.unwrap();

    // Release the held v1 verification and wait for it to finish.
    std::fs::write(&release, "").unwrap();
    for _ in 0..1200 {
        let finished =
            h.sup.trace(&id, None, 200).unwrap().iter().any(|e| matches!(e.event, EventKind::VerifyFinished { .. }));
        if finished && summary(&h.sup, &id).state == LifecycleState::InReview {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(summary(&h.sup, &id).state, LifecycleState::InReview);
    assert!(!has_review_ready(&h.sup, &id), "superseded v1 verification must not open ReviewReady");
    assert_eq!(summary(&h.sup, &id).needs_you, 0);
    assert_eq!(summary(&h.sup, &id).verified_pin, None);
    h.sup.human_check(&id, "C1", true).unwrap();
    let err = h.sup.accept(&id).await.expect_err("v2 contract was never verified").to_string();
    assert!(err.contains("verify again"), "expected stale-verification error, got: {err}");

    let (_tmp, restarted) = restart(h, "pass").await;
    assert!(!has_review_ready(&restarted, &id));
    assert_eq!(summary(&restarted, &id).needs_you, 0);
    assert_eq!(summary(&restarted, &id).verified_pin, None);
    let err = restarted.accept(&id).await.expect_err("v2 contract must remain unverified after restart").to_string();
    assert!(err.contains("verify again"), "expected stale-verification error after restart, got: {err}");
    restarted.shutdown().await;
}

/// Non-`ReviewReady` inbox cards (such as an actual open `Paused` card) remain open when editing or amending a goal.
#[tokio::test(flavor = "multi_thread")]
async fn paused_inbox_card_survives_write_file_and_amend_contract() {
    let h = harness("cheat").await;
    let project_id = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap().id;
    let id = h
        .sup
        .create_goal(NewGoalInput { project_id, title: "paused goal".into(), contract: quick_contract(), ratify: true })
        .await
        .unwrap()
        .id;
    let g = goals::wait_for(&h.sup, &id, Duration::from_secs(60), |g| {
        matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)
    })
    .await;
    assert_eq!((g.state, g.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)));

    let paused_card = h
        .sup
        .inbox()
        .unwrap()
        .into_iter()
        .find(|i| i.goal_id == id && i.kind == InboxKind::Paused)
        .expect("expected an open Paused card before edits/amendment");
    assert_eq!(summary(&h.sup, &id).needs_you, 1);

    h.sup.write_file(&id, "notes.txt", "human note\n").await.unwrap();
    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria[0].title = "done.txt looks good (paused amend)".into();
    h.sup.amend_contract(&id, amended).await.unwrap();

    let open_after: Vec<_> = h.sup.inbox().unwrap().into_iter().filter(|i| i.goal_id == id).collect();
    assert!(
        open_after.iter().any(|i| i.id == paused_card.id && i.kind == InboxKind::Paused),
        "expected Paused card {} to survive write_file and amend_contract; got {open_after:#?}",
        paused_card.id
    );
    assert_eq!(summary(&h.sup, &id).needs_you, 1);
    h.sup.shutdown().await;
}

/// Concurrent `amend_contract` calls on the same goal must allocate strictly distinct monotonic versions
/// (never two amendments with the same `N+1` version) and withdraw `ReviewReady`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_amend_contract_allocates_distinct_versions() {
    let h = harness("pass").await;
    let id = create_in_review(&h).await;
    assert!(has_review_ready(&h.sup, &id));
    let base = h.sup.goal(&id).unwrap().contract;
    assert_eq!(base.version, 1);

    let barrier = Arc::new(tokio::sync::Barrier::new(4));
    let mut handles = Vec::new();
    for label in ["amended A", "amended B", "amended C", "amended D"] {
        let sup = h.sup.clone();
        let gid = id.clone();
        let mut contract = base.clone();
        contract.criteria[0].title = label.into();
        let b = barrier.clone();
        handles.push(tokio::spawn(async move {
            b.wait().await;
            sup.amend_contract(&gid, contract).await
        }));
    }
    for handle in handles {
        handle.await.unwrap().unwrap();
    }

    assert!(!has_review_ready(&h.sup, &id));
    assert_eq!(summary(&h.sup, &id).needs_you, 0);
    assert_eq!(h.sup.goal(&id).unwrap().contract.version, 5);

    let mut versions: Vec<u32> = h
        .sup
        .trace(&id, None, 200)
        .unwrap()
        .into_iter()
        .filter_map(|e| match e.event {
            EventKind::ContractRatified { contract } => Some(contract.version),
            _ => None,
        })
        .collect();
    versions.reverse();
    assert_eq!(versions, vec![1, 2, 3, 4, 5], "concurrent amendments must allocate strictly monotonic versions");
    h.sup.shutdown().await;
}
