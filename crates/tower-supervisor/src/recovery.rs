//! Start-up recovery: goals left mid-flight by the previous exit.

use tower_core::lifecycle::Transition;
use tower_core::view::{InboxKind, MergeQueueStatus};
use tower_core::{EventKind, LifecycleState, PauseReason, tr};

use crate::{Supervisor, control, run, verify};

impl Supervisor {
    /// Brings goals left mid-flight by the previous exit back to a defined
    /// state (`docs/06` §6.1.6).
    pub(crate) async fn recover(&self) {
        let inner = &self.inner;
        // Port blocks left to goals that have ended or are gone.
        if let Ok(goals) = inner.store(|s| s.summaries()) {
            let active: Vec<String> = goals.into_iter().filter(|g| !g.state.is_terminal()).map(|g| g.id).collect();
            if let Err(e) = crate::ports_pool::shared_for_root(&inner.paths.root).retain_active(&active) {
                tracing::warn!("could not release the ports of ended goals: {e}");
            }
        }
        let running = inner.store(|s| s.goals_in_state(LifecycleState::Running)).unwrap_or_default();
        let lang = inner.lang();
        for g in running {
            // The process that ran it is gone (crash or forced quit), and so is
            // everything it started (`procs::stop_all_leftovers` at start):
            // close the run with what it left pinned, so that continuing it
            // does not take the agent's edits for the human's (F-030).
            // Whether its engine took a brief is not known: the next session
            // that resumes it is briefed again (ADR-243). How long it ran
            // counts towards the goal's wall clock (F-039).
            let ran_ms = run::ran_ms_from_trace(inner, &g.id);
            if let Err(e) = control::end_run(inner, &g.id, g.run_no, "interrupted", None, ran_ms).await {
                tracing::warn!(goal = %g.id, "could not close a run left running: {e}");
            }
            // Nothing read what its engine spent after the last count, and the
            // engine is gone: that spend is unknown, not none (F-039).
            if !g.cost_unmeasured {
                let unknown = EventKind::CostUpdated { total_usd: g.cost_usd, unmeasured: Some(true) };
                if let Err(e) = inner.append(&g.id, unknown) {
                    tracing::warn!(goal = %g.id, "could not mark a cut-short run's spend unknown: {e}");
                }
            }
            // Cards, mode and the pause in one write: a refused transition
            // leaves the goal as it was, for the next start to recover.
            let cards: &[InboxKind] = &[InboxKind::Question, InboxKind::Approval];
            let why = tr!(lang, "Tower 重新启动", "Tower restarted");
            let note = tr!(lang, "上次退出时仍在运行", "Still running when Tower last quit");
            let pause = Transition::Pause { reason: PauseReason::AppQuit };
            if let Err(e) = control::settle(inner, &g.id, &[(cards, why)], pause, &note, None) {
                tracing::warn!(goal = %g.id, "could not pause a goal left running: {e}");
            }
        }
        // What verifications cut short by the last quit left: their guard
        // transcripts stay undeletable until their flag is cleared.
        verify::remove_guard_leftovers(&inner.paths.root);
        for state in [LifecycleState::Claimed, LifecycleState::Verifying] {
            for g in inner.store(|s| s.goals_in_state(state)).unwrap_or_default() {
                verify::spawn(inner.clone(), g.id);
            }
        }
        // A merge-queue entry left retesting by a "verify again" the quit cut off before it began (F-031): it runs now,
        // and its end settles the entry. One still verifying (above) settles its own when it ends; one whose goal has
        // left acceptance leaves the queue.
        let queue = inner.store(|s| s.merge_queue(None)).unwrap_or_default();
        for e in queue.into_iter().filter(|e| e.status == MergeQueueStatus::Retesting) {
            match inner.store(|s| s.goal(&e.goal_id)).map(|g| g.state) {
                Ok(LifecycleState::Accepted) => verify::spawn_asked(inner.clone(), e.goal_id),
                _ => crate::merge_queue::after_verification(inner, &e.goal_id).await,
            }
        }
        let quit: Vec<_> = inner
            .store(|s| s.goals_in_state(LifecycleState::Paused))
            .unwrap_or_default()
            .into_iter()
            .filter(|g| g.pause_reason == Some(PauseReason::AppQuit))
            .collect();
        for g in quit {
            let r = run::resume(inner, &g.id).await;
            run::report(inner, &g.id, r).await;
        }
        run::schedule(inner).await;
    }
}
