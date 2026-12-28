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
use tower_core::{Lang, LifecycleState};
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

fn has_review_ready(sup: &Supervisor, id: &str) -> bool {
    sup.inbox().unwrap().iter().any(|i| i.goal_id == id && i.kind == InboxKind::ReviewReady)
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

    // Re-verify to get a fresh ReviewReady card, roll back, re-verify again, then undo_rollback.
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

/// Scenario E: `amend_contract` on an `InReview` goal withdraws `ReviewReady` immediately and across restart.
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
    assert!(h.sup.accept(&id).await.is_err());

    let (_tmp, restarted) = restart(h, "pass").await;
    assert!(!has_review_ready(&restarted, &id));
    assert_eq!(summary(&restarted, &id).needs_you, 0);
    assert!(restarted.accept(&id).await.is_err());
    restarted.shutdown().await;
}

/// Non-`ReviewReady` inbox cards (such as `Paused`) remain open when editing or amending a paused goal.
#[tokio::test(flavor = "multi_thread")]
async fn paused_inbox_card_survives_write_file_and_amend_contract() {
    let h = harness("hold").await;
    let project_id = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap().id;
    let id = h
        .sup
        .create_goal(NewGoalInput { project_id, title: "paused goal".into(), contract: quick_contract(), ratify: true })
        .await
        .unwrap()
        .id;
    goals::wait_for(&h.sup, &id, Duration::from_secs(60), |g| g.state == LifecycleState::Running && g.needs_you > 0)
        .await;
    h.sup.pause(&id).await.unwrap();
    let g = goals::wait_for(&h.sup, &id, Duration::from_secs(60), |g| g.state == LifecycleState::Paused).await;
    assert_eq!(g.state, LifecycleState::Paused);
    let open_before: Vec<_> = h.sup.inbox().unwrap().into_iter().filter(|i| i.goal_id == id).collect();
    assert!(!open_before.iter().any(|i| i.kind == InboxKind::ReviewReady));

    h.sup.write_file(&id, "notes.txt", "human note\n").await.unwrap();
    let mut amended = h.sup.goal(&id).unwrap().contract;
    amended.criteria[0].title = "done.txt looks good (paused amend)".into();
    h.sup.amend_contract(&id, amended).await.unwrap();

    let open_after: Vec<_> = h.sup.inbox().unwrap().into_iter().filter(|i| i.goal_id == id).collect();
    assert_eq!(open_after.len(), open_before.len());
    assert_eq!(summary(&h.sup, &id).needs_you, open_before.len() as u32);
    h.sup.shutdown().await;
}
