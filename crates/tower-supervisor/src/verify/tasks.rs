//! Starting, queueing and cancelling a goal's verification task: one at a time per goal, a request made while one
//! runs waits behind it, and a stop (a pause, an abandon) cancels it and what waits behind it.

use std::sync::Arc;

use tower_core::{EventKind, LifecycleState, Mode, PauseReason, tr};
use tower_verify::Cancel;

use super::{to_paused, verify};
use crate::{Inner, run};

pub(crate) fn spawn(inner: Arc<Inner>, goal: String) {
    start(inner, goal, false);
}

/// A verification you asked for (an answer on a card, a resume, "verify
/// again"). If the last one is still winding down, yours runs when it is
/// done even though it left the goal paused: an answer given quickly is
/// never lost.
pub(crate) fn spawn_asked(inner: Arc<Inner>, goal: String) {
    start(inner, goal, true);
}

fn start(inner: Arc<Inner>, goal: String, asked: bool) {
    start_held(&inner, &mut inner.verifications(), goal, asked);
}

/// `start` for a caller that holds the verifications' lock, across a change of its own.
pub(crate) fn start_held(
    inner: &Arc<Inner>,
    verifications: &mut std::collections::HashMap<String, Cancel>,
    goal: String,
    asked: bool,
) {
    // Asked for after the quit: nothing starts in the Tower that quit (F-141).
    if inner.is_quitting() {
        return;
    }
    if verifications.contains_key(&goal) {
        // Run again once this one is done, never twice at once.
        let mut again = inner.verify_again.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = again.entry(goal).or_default();
        *e |= asked;
        return;
    }
    let cancel = Cancel::default();
    verifications.insert(goal.clone(), cancel.clone());
    let winding = live(inner, &goal);
    let inner = inner.clone();
    tokio::spawn(async move {
        let _winding = winding;
        let result = verify(&inner, &goal, &cancel, asked).await;
        forget(&inner.verifications, &goal, &cancel);
        if !cancel.is_cancelled() {
            run_again_if_asked(&inner, &goal);
        }
        let ran = result.is_ok();
        if let Err(e) = result
            && !cancel.is_cancelled()
        {
            tracing::warn!(goal = %goal, error = %e, "verification failed to run");
            let message = tr!(inner.lang(), "验证没能完成：{e}", "Verification could not finish: {e}");
            let r = inner
                .append(&goal, EventKind::EngineError { message: message.clone() })
                .and_then(|_| inner.set_mode(&goal, Mode::Idle))
                .and_then(|_| match inner.store(|s| s.goal(&goal))?.state {
                    // Accepted work whose verification never began stays accepted (it has no pause): said, not hidden.
                    LifecycleState::Accepted => {
                        inner.toast(&goal, crate::ToastLevel::Error, message);
                        Ok(())
                    }
                    _ => to_paused(&inner, &goal, PauseReason::VerifyEnvError, &e.to_string()),
                });
            run::report(&inner, &goal, r).await;
        }
        // A merge-queue entry this verification was retesting says how it ended (F-031).
        crate::merge_queue::after_verification(&inner, &goal, ran).await;
    });
}

/// Cancels `goal`'s verification or preflight and forgets any asked for
/// behind it (RT-13): a pause or an abandon stops those too, and what runs
/// next is decided afresh (a resume, "verify again"), never by a request
/// made before the stop.
///
/// The caller holds the verifications' lock across the cancel and its own transition (a pause, an abandon: F-094).
/// Lock order as in `start`: the verifications, then the ones asked for behind them.
pub(crate) fn cancel_held(inner: &Inner, verifications: &mut std::collections::HashMap<String, Cancel>, goal: &str) {
    if let Some(c) = verifications.remove(goal) {
        c.cancel();
    }
    inner.verify_again.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(goal);
}

/// Counts a verification or preflight task of `goal` as running until it is
/// dropped (the task's end, however it ends).
pub(crate) struct Live {
    inner: Arc<Inner>,
    goal: String,
}

pub(crate) fn live(inner: &Arc<Inner>, goal: &str) -> Live {
    *inner
        .live_verifications
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(goal.to_string())
        .or_default() += 1;
    Live { inner: inner.clone(), goal: goal.to_string() }
}

impl Drop for Live {
    fn drop(&mut self) {
        let mut live = self.inner.live_verifications.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(n) = live.get_mut(&self.goal) {
            *n -= 1;
            if *n == 0 {
                live.remove(&self.goal);
            }
        }
    }
}

/// Forgets a verification of `goal` once it is over, unless another took
/// its place: a pause cancels a verification and forgets it at once, and
/// "verify again" may start the next while this one winds down.
pub(super) fn forget(
    verifications: &std::sync::Mutex<std::collections::HashMap<String, Cancel>>,
    goal: &str,
    cancel: &Cancel,
) {
    let mut v = verifications.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if v.get(goal).is_some_and(|c| c.same(cancel)) {
        v.remove(goal);
    }
}

/// A verification asked for while the last one wound down: the agent's
/// (a submit) runs if the goal is still claimed; yours also when the last
/// one left it paused, in review, or accepted.
pub(super) fn run_again_if_asked(inner: &Arc<Inner>, goal: &str) {
    let Some(asked) = inner.verify_again.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(goal) else {
        return;
    };
    let state = inner.store(|s| s.goal(goal)).map(|g| g.state);
    let runs = match state {
        Ok(LifecycleState::Claimed) => true,
        Ok(LifecycleState::Paused | LifecycleState::InReview | LifecycleState::Accepted) => asked,
        _ => false,
    };
    if runs {
        start(inner.clone(), goal.into(), asked);
    }
}
