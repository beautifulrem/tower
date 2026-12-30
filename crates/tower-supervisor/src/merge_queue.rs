//! Lightweight per-project Merge Queue (`docs/18` P2.3).
//!
//! Enqueues accepted goals, predicts sequential merge conflicts against the
//! moving base branch using `git merge-tree`, and supports reordering, removal,
//! and verifying a queued goal's accepted work again (F-031, ADR-245): it
//! comes back accepted and in the queue only when it passes on what was
//! accepted; otherwise it goes to review or a pause, and out of the queue.

use std::path::PathBuf;
use std::sync::Arc;

use tower_core::view::{MergeQueueEntry, MergeQueueStatus};
use tower_core::{LifecycleState, tr};

use crate::{Inner, Result, Supervisor, invalid, verify};

impl Supervisor {
    /// Lists queued accepted goals (optionally filtered to one project).
    pub fn merge_queue(&self, project_id: Option<&str>) -> Result<Vec<MergeQueueEntry>> {
        self.inner.read_store(|s| s.merge_queue(project_id))
    }

    /// Enqueues an accepted goal for sequential merge conflict checking.
    pub async fn enqueue_merge(&self, goal_id: &str) -> Result<MergeQueueEntry> {
        let rec = self.inner.store(|s| s.goal(goal_id))?;
        let lang = self.inner.lang();
        if rec.state != LifecycleState::Accepted {
            return Err(invalid(tr!(
                lang,
                "只有已验收的目标可以加入合并队列",
                "Only an accepted goal can be added to the merge queue"
            )));
        }
        if rec.branch.is_none() {
            return Err(invalid(tr!(lang, "该目标还没有写入分支", "This goal does not have a branch yet")));
        }
        if rec.verified_now().is_none_or(|pin| rec.pin.as_deref() != Some(pin)) {
            return Err(invalid(tr!(
                lang,
                "当前快照没有通过验证，请重新验证后再加入合并队列",
                "The current snapshot is not verified; verify again before adding to the merge queue"
            )));
        }
        self.inner.store(|s| s.enqueue_merge(goal_id, &rec.project_id))?;
        self.inner.recount();
        let _ = self.check_merge_queue(&rec.project_id).await;
        self.inner.emit_goal_now(goal_id);
        self.inner.store(|s| s.merge_queue_entry(goal_id))
    }

    /// Reorders queued entries for `project_id` and recomputes sequential conflicts.
    pub async fn reorder_merge_queue(&self, project_id: &str, goal_ids: Vec<String>) -> Result<Vec<MergeQueueEntry>> {
        self.inner.store(|s| s.reorder_merge_queue(project_id, &goal_ids))?;
        self.inner.recount();
        self.check_merge_queue(project_id).await
    }

    /// Removes a goal from its project's merge queue.
    pub fn remove_from_merge_queue(&self, goal_id: &str) -> Result<()> {
        self.inner.store(|s| s.remove_from_merge_queue(goal_id))?;
        self.inner.recount();
        self.inner.emit_goal_now(goal_id);
        Ok(())
    }

    /// Runs sequential `git merge-tree` conflict prediction across every queued
    /// goal of `project_id` on top of the current `base_branch`.
    pub async fn check_merge_queue(&self, project_id: &str) -> Result<Vec<MergeQueueEntry>> {
        check(&self.inner, project_id).await
    }

    /// Marks a queued entry as `retesting` and verifies the goal's accepted work again (F-031): the criteria run on
    /// its snapshot in a clean checkout; the acceptance stands only if they pass on what was accepted.
    pub async fn reverify_merge_queue_entry(&self, goal_id: &str) -> Result<()> {
        let _entry = self.inner.store(|s| s.merge_queue_entry(goal_id))?;
        let rec = self.inner.store(|s| s.goal(goal_id))?;
        let lang = self.inner.lang();
        if rec.state != LifecycleState::Accepted {
            return Err(invalid(tr!(lang, "现在不能重新验证", "This goal cannot be verified again right now")));
        }
        if self.inner.run_of(goal_id).is_some() {
            return Err(invalid(tr!(lang, "Agent 正在运行，先暂停", "The agent is running; pause it first")));
        }
        if rec.workspace.is_none() {
            return Err(invalid(tr!(lang, "没有工作区，无法重新验证", "There is no workspace to verify again")));
        }
        // Both at once for one that ends meanwhile (`after_verification`).
        let mut verifications = self.inner.verifications();
        self.inner.store(|s| s.update_merge_queue_status(goal_id, MergeQueueStatus::Retesting, &[]))?;
        verify::start_held(&self.inner, &mut verifications, goal_id.to_string(), true);
        drop(verifications);
        self.inner.recount();
        Ok(())
    }
}

/// Sequential `git merge-tree` conflict prediction for `project_id`'s queue (git's word on the merge: `ready` is that
/// it merges cleanly). The queue holds accepted work only: an entry whose goal has left acceptance (sent back, paused)
/// leaves it, one being verified again keeps its `retesting` until that verification ends.
pub(crate) async fn check(inner: &Arc<Inner>, project_id: &str) -> Result<Vec<MergeQueueEntry>> {
    // A concurrent recheck may publish an intermediate count even if Git ultimately finds the same conflicts.
    let before = inner.counted.load(std::sync::atomic::Ordering::SeqCst);
    let was = said(&inner.read_store(|s| s.merge_queue(Some(project_id)))?);
    let checked = check_entries(inner, project_id).await;
    if inner.read_store(|s| s.merge_queue(Some(project_id))).is_ok_and(|now| said(&now) != was)
        || inner.counted.load(std::sync::atomic::Ordering::SeqCst) != before
    {
        inner.recount();
    }
    checked
}

/// What a queue says, apart from when it was last looked at.
fn said(entries: &[MergeQueueEntry]) -> Vec<(String, MergeQueueStatus, Vec<String>)> {
    entries.iter().map(|e| (e.goal_id.clone(), e.status, e.conflict_files.clone())).collect()
}

/// Every queue against its base branch as it is now: it may have moved on since, and nobody else looks.
pub(crate) async fn check_all(inner: &Arc<Inner>) {
    let queued = inner.read_store(|s| s.merge_queue(None)).unwrap_or_default();
    let projects: std::collections::BTreeSet<String> = queued.into_iter().map(|e| e.project_id).collect();
    for project in projects {
        if let Err(e) = check(inner, &project).await {
            tracing::warn!(project, error = %e, "merge queue check failed");
        }
    }
}

async fn check_entries(inner: &Arc<Inner>, project_id: &str) -> Result<Vec<MergeQueueEntry>> {
    let project = inner.store(|s| s.project(project_id))?;
    let entries = inner.store(|s| s.merge_queue(Some(project_id)))?;
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let git = inner.git.clone();
    let root = PathBuf::from(&project.root);
    let base = project.base_branch.clone();

    // Filter out already-merged goals and collect active branches in queue order.
    let mut active: Vec<(String, String)> = Vec::new();
    for e in &entries {
        let Some(branch) = e.branch.clone() else {
            let _ = inner
                .store(|s| s.update_merge_queue_status(&e.goal_id, MergeQueueStatus::Conflict, &["no branch".into()]));
            continue;
        };
        let g = inner.store(|s| s.goal(&e.goal_id))?;
        match g.state {
            LifecycleState::Integrated | LifecycleState::Archived => {
                let _ = inner.store(|s| s.update_merge_queue_status(&e.goal_id, MergeQueueStatus::Merged, &[]));
            }
            // Being verified again, before its first step has moved it: left retesting, as below, until that
            // verification ends and settles the entry (`after_verification`).
            LifecycleState::Accepted
                if e.status == MergeQueueStatus::Retesting && inner.verifications().contains_key(&e.goal_id) => {}
            LifecycleState::Accepted if g.verified_now().is_some() && g.pin.as_deref() == g.verified_now() => {
                active.push((e.goal_id.clone(), branch));
            }
            LifecycleState::Verifying => {}
            _ => {
                let _ = inner.store(|s| s.remove_from_merge_queue(&e.goal_id));
                inner.emit_goal_now(&e.goal_id);
            }
        }
    }

    if !active.is_empty() {
        let branches: Vec<String> = active.iter().map(|(_, b)| b.clone()).collect();
        let results = tokio::task::spawn_blocking(move || git.merge_queue_check(&root, &base, &branches))
            .await
            .map_err(|e| invalid(e.to_string()))??;
        for ((gid, _), check) in active.iter().zip(results) {
            let status =
                if check.conflict_files.is_empty() { MergeQueueStatus::Ready } else { MergeQueueStatus::Conflict };
            inner.store(|s| s.update_merge_queue_status(gid, status, &check.conflict_files))?;
        }
    }
    inner.read_store(|s| s.merge_queue(Some(project_id)))
}

/// After any verification of `goal` ends (passed, failed, cancelled or unable to run), its queue entry says where the
/// goal now is (F-031). Gone to review or a pause, however the verification was asked for: out of the queue until
/// accepted again. Accepted again after a retest: git's word on the merge, from a fresh check. Still verifying
/// (another verification began): left to that one. Still accepted because the verification failed before it began
/// (no `check_again`): waiting for a check again, never ready as if it had passed.
pub(crate) async fn after_verification(inner: &Arc<Inner>, goal: &str, check_again: bool) {
    let Ok(entry) = inner.store(|s| s.merge_queue_entry(goal)) else { return };
    let Ok(state) = inner.store(|s| s.goal(goal)).map(|g| g.state) else { return };
    match state {
        LifecycleState::Verifying => return,
        LifecycleState::Accepted | LifecycleState::Integrated | LifecycleState::Archived => {
            if entry.status != MergeQueueStatus::Retesting {
                return;
            }
        }
        _ => {
            let _ = inner.store(|s| s.remove_from_merge_queue(goal));
            inner.recount();
            inner.emit_goal_now(goal);
            return;
        }
    }
    let checked = check_again
        && match check(inner, &entry.project_id).await {
            Ok(_) => true,
            Err(e) => {
                tracing::warn!(goal, error = %e, "merge queue check after a verification failed");
                false
            }
        };
    // Never left retesting: the entry goes back to waiting for a check, unless one asked for meanwhile retests it.
    if !checked {
        let verifications = inner.verifications();
        if !verifications.contains_key(goal) {
            let _ = inner.store(|s| s.update_merge_queue_status(goal, MergeQueueStatus::Queued, &[]));
        }
        drop(verifications);
        inner.recount();
    }
    inner.emit_goal_now(goal);
}

#[cfg(test)]
mod tests {
    use tower_core::Lang;
    use tower_core::contract::Contract;
    use tower_core::lifecycle::Transition;

    use super::*;

    /// "Verify again" asked for the moment an earlier one failed: the failed one's end does not take the entry out of
    /// `retesting` under the new one, which left it waiting for a check after a pass.
    #[tokio::test]
    async fn a_failed_verification_leaves_the_entry_to_the_one_running_now() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, project_id) = crate::schedule::tests::supervisor(&tmp).await;
        let contract = Contract::quick("x", None, Lang::En);
        let input = crate::NewGoalInput { project_id: project_id.clone(), title: "x".into(), contract, ratify: false };
        let goal = sup.create_goal(input).await.unwrap().id;
        let steps = [
            Transition::Ratify,
            Transition::RunStarted,
            Transition::Submitted,
            Transition::VerifyStarted,
            Transition::VerifyPassed,
            Transition::Accept,
        ];
        let inner = &sup.inner;
        for step in steps {
            inner.store(|s| s.transition(&goal, step, None, "")).unwrap();
        }
        inner.store(|s| s.enqueue_merge(&goal, &project_id)).unwrap();
        inner.store(|s| s.update_merge_queue_status(&goal, MergeQueueStatus::Retesting, &[])).unwrap();
        let status = || inner.store(|s| s.merge_queue_entry(&goal)).unwrap().status;

        inner.verifications().insert(goal.clone(), tower_verify::Cancel::default());
        after_verification(inner, &goal, false).await;
        assert_eq!(status(), MergeQueueStatus::Retesting);
        inner.verifications().remove(&goal);
        after_verification(inner, &goal, false).await;
        assert_eq!(status(), MergeQueueStatus::Queued, "none runs now");
    }

    #[tokio::test]
    async fn enqueue_merge_and_check_entries_gate_on_current_verification() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, project_id) = crate::schedule::tests::supervisor(&tmp).await;
        let root = tmp.path().join("repo");
        let base = sup.inner.git.resolve(&root, "main").unwrap();
        let branch = "tower/g-0001-verified";
        let out =
            std::process::Command::new("git").args(["branch", branch, &base]).current_dir(&root).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

        let contract = Contract::quick("x", None, Lang::En);
        let input = crate::NewGoalInput { project_id: project_id.clone(), title: "x".into(), contract, ratify: false };
        let goal = sup.create_goal(input).await.unwrap().id;
        let inner = &sup.inner;
        inner
            .store(|s| {
                for step in
                    [Transition::Ratify, Transition::RunStarted, Transition::Submitted, Transition::VerifyStarted]
                {
                    s.transition(&goal, step, None, "")?;
                }
                s.append(
                    &goal,
                    tower_core::EventKind::Pinned { pin: base.clone(), files: 0, additions: 0, deletions: 0 },
                )?;
                s.append(
                    &goal,
                    tower_core::EventKind::VerifyFinished {
                        pin: base.clone(),
                        passed: true,
                        env_error: false,
                        contract_version: Some(1),
                        tree: None,
                        inputs: None,
                    },
                )?;
                s.transition(&goal, Transition::VerifyPassed, None, "")?;
                s.append(&goal, tower_core::EventKind::BranchWritten { branch: branch.into(), commit: base.clone() })?;
                s.transition(&goal, Transition::Accept, None, "")?;
                Ok(())
            })
            .unwrap();

        // Verified accepted goal is accepted into the merge queue.
        let entry = sup.enqueue_merge(&goal).await.unwrap();
        assert_eq!(entry.status, MergeQueueStatus::Ready);

        // Simulating a pre-fix post-acceptance ContractRatified clears verified_pin.
        let mut v2 = sup.goal(&goal).unwrap().contract;
        v2.version = 2;
        inner.store(|s| s.append(&goal, tower_core::EventKind::ContractRatified { contract: v2 })).unwrap();
        assert_eq!(sup.goal(&goal).unwrap().summary.verified_pin, None);

        // check_merge_queue evicts the unverified entry instead of marking it Ready.
        let queued = sup.check_merge_queue(&project_id).await.unwrap();
        assert!(queued.is_empty(), "{queued:?}");
        assert!(inner.store(|s| s.merge_queue_entry(&goal)).is_err());

        // Re-enqueuing an unverified Accepted goal is rejected.
        let err = sup.enqueue_merge(&goal).await.expect_err("unverified accepted goal must not enqueue");
        assert!(err.to_string().contains("verify again"), "{err}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn retesting_entry_is_not_marked_ready_before_startup_recovery() {
        for attempt in 0..3 {
            let tmp = tempfile::tempdir().unwrap();
            let (sup, project_id) = crate::schedule::tests::supervisor(&tmp).await;
            let root = tmp.path().join("repo");
            let base = sup.inner.git.resolve(&root, "main").unwrap();
            let branch = "tower/g-0001-retesting";
            let out =
                std::process::Command::new("git").args(["branch", branch, &base]).current_dir(&root).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

            let contract = Contract::quick("x", None, Lang::En);
            let input =
                crate::NewGoalInput { project_id: project_id.clone(), title: "x".into(), contract, ratify: false };
            let goal = sup.create_goal(input).await.unwrap().id;
            let inner = &sup.inner;
            inner
                .store(|s| {
                    for step in
                        [Transition::Ratify, Transition::RunStarted, Transition::Submitted, Transition::VerifyStarted]
                    {
                        s.transition(&goal, step, None, "")?;
                    }
                    s.append(
                        &goal,
                        tower_core::EventKind::Pinned { pin: base.clone(), files: 0, additions: 0, deletions: 0 },
                    )?;
                    s.append(
                        &goal,
                        tower_core::EventKind::VerifyFinished {
                            pin: base.clone(),
                            passed: true,
                            env_error: false,
                            contract_version: Some(1),
                            tree: None,
                            inputs: None,
                        },
                    )?;
                    s.transition(&goal, Transition::VerifyPassed, None, "")?;
                    s.append(
                        &goal,
                        tower_core::EventKind::BranchWritten { branch: branch.into(), commit: base.clone() },
                    )?;
                    s.transition(&goal, Transition::Accept, None, "")?;
                    Ok(())
                })
                .unwrap();
            sup.enqueue_merge(&goal).await.unwrap();
            sup.shutdown().await;
            drop(sup);

            let db_path = tmp.path().join("tower-home/tower.db");
            tower_store::Store::open(&db_path)
                .unwrap()
                .update_merge_queue_status(&goal, MergeQueueStatus::Retesting, &[])
                .unwrap();

            // Simulate realistic leftover verification files so `sweep()` does real work before `recover()`,
            // matching the startup window on macOS where `stop_all_leftovers` and `sweep` run before `recover()`.
            let verify_dir = tmp.path().join("tower-home/verify");
            std::fs::create_dir_all(&verify_dir).unwrap();
            for i in 0..5000 {
                std::fs::write(verify_dir.join(format!("f{i}")), "x").unwrap();
            }

            let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let home = tmp.path().join("home");
            let env = crate::shell_env::ShellEnv::from_pairs([
                (
                    "PATH".to_string(),
                    format!("{}:{}", tmp.path().join("bin").display(), std::env::var("PATH").unwrap()),
                ),
                ("HOME".to_string(), home.display().to_string()),
                ("PI_FAKE_SCENARIO".to_string(), "pass".to_string()),
            ]);
            let sup = Supervisor::start(
                crate::Config {
                    paths: crate::Paths::new(tmp.path().join("tower-home")),
                    extension_source: manifest.join("../../extensions/tower-goal"),
                    env: Some(env),
                    demo_engine: None,
                },
                Arc::new(crate::NullSink),
            )
            .await
            .unwrap();

            // Wait briefly for both startup `check_all` and any recovered verification to settle.
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let entry = sup.inner.store(|s| s.merge_queue_entry(&goal)).ok();
            let verifying = sup.inner.verifications().contains_key(&goal);
            sup.shutdown().await;
            assert!(
                verifying || entry.as_ref().map(|e| e.status) != Some(MergeQueueStatus::Ready),
                "attempt {attempt}: startup check_all marked Retesting entry Ready before recover() ran: {entry:?}"
            );
        }
    }
}
