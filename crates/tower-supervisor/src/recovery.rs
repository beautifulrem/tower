//! Start-up recovery: goals left mid-flight by the previous exit.

use tower_core::lifecycle::Transition;
use tower_core::view::InboxKind;
use tower_core::{EventKind, LifecycleState, PauseReason, tr};

use crate::{Supervisor, control, run, verify};

impl Supervisor {
    /// Brings goals left mid-flight by the previous exit back to a defined
    /// state (`docs/06` §6.1.6).
    pub(crate) async fn recover(&self) {
        let inner = &self.inner;
        let running = inner.store(|s| s.goals_in_state(LifecycleState::Running)).unwrap_or_default();
        let lang = inner.lang();
        for g in running {
            // The process that ran it is gone (crash or forced quit): close the run.
            let _ = inner.append(&g.id, EventKind::RunEnded { run_no: g.run_no, outcome: "interrupted".into() });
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
