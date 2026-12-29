//! Lightweight per-project Merge Queue (`docs/18` P2.3).
//!
//! Enqueues accepted goals, predicts sequential merge conflicts against the
//! moving base branch using `git merge-tree`, and supports reordering, removal,
//! and verifying a queued goal's accepted work again (F-031, ADR-245): it
//! comes back accepted and in the queue only when it passes on what was
//! accepted; otherwise it goes to review or a pause, and out of the queue.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use tower_core::view::{MergeQueueCheckError, MergeQueueCheckResult, MergeQueueEntry, MergeQueueStatus};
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
        self.inner.store(|s| s.enqueue_merge(goal_id, &rec.project_id))?;
        self.inner.recount();
        let _ = check(&self.inner, &rec.project_id).await;
        self.inner.emit_goal_now(goal_id);
        self.inner.store(|s| s.merge_queue_entry(goal_id))
    }

    /// Reorders queued entries for `project_id` and recomputes sequential conflicts.
    pub async fn reorder_merge_queue(&self, project_id: &str, goal_ids: Vec<String>) -> Result<Vec<MergeQueueEntry>> {
        self.inner.store(|s| s.reorder_merge_queue(project_id, &goal_ids))?;
        self.inner.recount();
        check(&self.inner, project_id).await
    }

    /// Removes a goal from its project's merge queue.
    pub fn remove_from_merge_queue(&self, goal_id: &str) -> Result<()> {
        self.inner.store(|s| s.remove_from_merge_queue(goal_id))?;
        self.inner.recount();
        self.inner.emit_goal_now(goal_id);
        Ok(())
    }

    /// Runs sequential `git merge-tree` conflict prediction across every queued
    /// goal of `project_id`, or across every project that currently has queued
    /// entries when `project_id` is `None`.
    pub async fn check_merge_queue(&self, project_id: Option<&str>) -> Result<MergeQueueCheckResult> {
        if let Some(pid) = project_id {
            let entries = check(&self.inner, pid).await?;
            return Ok(MergeQueueCheckResult { entries, checked_projects: 1, errors: Vec::new() });
        }
        let existing = self.inner.read_store(|s| s.merge_queue(None))?;
        let project_ids: Vec<String> =
            existing.into_iter().map(|e| e.project_id).collect::<BTreeSet<_>>().into_iter().collect();
        if project_ids.is_empty() {
            return Ok(MergeQueueCheckResult { entries: Vec::new(), checked_projects: 0, errors: Vec::new() });
        }
        let mut checked_projects = 0u32;
        let mut errors = Vec::new();
        for pid in project_ids {
            match check(&self.inner, &pid).await {
                Ok(_) => checked_projects += 1,
                Err(e) => {
                    let project_name =
                        self.inner.read_store(|s| s.project(&pid)).ok().map(|p| p.name).unwrap_or_else(|| pid.clone());
                    errors.push(MergeQueueCheckError { project_id: pid, project_name, error: e.to_string() });
                }
            }
        }
        let entries = self.inner.read_store(|s| s.merge_queue(None))?;
        Ok(MergeQueueCheckResult { entries, checked_projects, errors })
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
            LifecycleState::Accepted => active.push((e.goal_id.clone(), branch)),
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

    async fn accepted_goal_with_branch(
        sup: &Supervisor,
        project_id: &str,
        repo: &std::path::Path,
        branch: &str,
        file: &str,
        body: &str,
    ) -> String {
        let git = &sup.inner.git;
        let base = git.resolve(repo, "HEAD").unwrap();
        std::process::Command::new("git").args(["checkout", "-b", branch]).current_dir(repo).status().unwrap();
        std::fs::write(repo.join(file), body).unwrap();
        std::process::Command::new("git").args(["add", file]).current_dir(repo).status().unwrap();
        std::process::Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-m", branch])
            .current_dir(repo)
            .status()
            .unwrap();
        std::process::Command::new("git").args(["checkout", &base]).current_dir(repo).status().unwrap();
        std::process::Command::new("git").args(["checkout", "-"]).current_dir(repo).status().unwrap();
        // Ensure we are back on main
        let main_branch = sup.inner.read_store(|s| s.project(project_id)).unwrap().base_branch;
        std::process::Command::new("git").args(["checkout", &main_branch]).current_dir(repo).status().unwrap();

        let contract = Contract::quick(branch, None, Lang::En);
        let input =
            crate::NewGoalInput { project_id: project_id.into(), title: branch.into(), contract, ratify: false };
        let goal = sup.create_goal(input).await.unwrap().id;
        let steps = [
            Transition::Ratify,
            Transition::RunStarted,
            Transition::Submitted,
            Transition::VerifyStarted,
            Transition::VerifyPassed,
            Transition::Accept,
        ];
        for step in steps {
            sup.inner.store(|s| s.transition(&goal, step, None, "")).unwrap();
        }
        let commit = sup.inner.git.resolve(repo, branch).unwrap();
        sup.inner
            .store(|s| s.append(&goal, tower_core::EventKind::BranchWritten { branch: branch.into(), commit }))
            .unwrap();
        sup.inner.store(|s| s.enqueue_merge(&goal, project_id)).unwrap();
        goal
    }

    #[tokio::test]
    async fn check_merge_queue_none_checks_every_queued_project_and_reports_partial_failures() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, p1) = crate::schedule::tests::supervisor(&tmp).await;
        let repo1 = tmp.path().join("repo");

        // Second project with its own git repo.
        let repo2 = tmp.path().join("repo2");
        std::fs::create_dir_all(&repo2).unwrap();
        std::fs::write(repo2.join("README.md"), "repo2\n").unwrap();
        tower_git::Git::default().init_with_commit(&repo2, "init").unwrap();
        let p2 = sup.add_project(repo2.to_str().unwrap()).await.unwrap().id;

        // Empty queue returns 0 checked projects and no errors.
        let empty = sup.check_merge_queue(None).await.unwrap();
        assert_eq!(empty.checked_projects, 0);
        assert!(empty.entries.is_empty());
        assert!(empty.errors.is_empty());

        let g1 = accepted_goal_with_branch(&sup, &p1, &repo1, "tower/g1", "a.txt", "one\n").await;
        let g2 = accepted_goal_with_branch(&sup, &p2, &repo2, "tower/g2", "b.txt", "two\n").await;

        // Checking with None checks both projects and marks both entries Ready.
        let all = sup.check_merge_queue(None).await.unwrap();
        assert_eq!(all.checked_projects, 2);
        assert!(all.errors.is_empty(), "{:?}", all.errors);
        assert_eq!(all.entries.len(), 2);
        assert_eq!(all.entries.iter().find(|e| e.goal_id == g1).map(|e| e.status), Some(MergeQueueStatus::Ready));
        assert_eq!(all.entries.iter().find(|e| e.goal_id == g2).map(|e| e.status), Some(MergeQueueStatus::Ready));

        // Break repo2 so its check fails while repo1 still succeeds.
        std::fs::remove_dir_all(&repo2).unwrap();
        let partial = sup.check_merge_queue(None).await.unwrap();
        assert_eq!(partial.checked_projects, 1);
        assert_eq!(partial.errors.len(), 1);
        assert_eq!(partial.errors[0].project_id, p2);
        assert_eq!(partial.errors[0].project_name, "repo2");
        assert!(!partial.errors[0].error.is_empty());
    }
}
