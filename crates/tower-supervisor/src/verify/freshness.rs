//! Verification freshness checks (Invariant I2): a snapshot counts as verified
//! only for its exact git pin, current contract version, and verification inputs.

use std::path::Path;
use std::sync::{Arc, PoisonError};

use tower_core::lifecycle::Transition;
use tower_core::view::InboxKind;
use tower_core::{EventKind, Lang, LifecycleState, PauseReason, tr};
use tower_store::{GoalRecord, NewInboxItem};

use super::read_held_out_digest;
use crate::{Inner, Result, invalid};

pub(crate) fn not_verified(lang: Lang) -> crate::Error {
    invalid(tr!(
        lang,
        "当前快照没有通过验证，请重新验证",
        "The current snapshot has not passed verification; verify again"
    ))
}

pub(crate) fn workspace_changed(lang: Lang) -> crate::Error {
    invalid(tr!(
        lang,
        "工作区在验证之后发生了变化，请重新验证",
        "The workspace changed after verification; verify again"
    ))
}

/// Checks that `pin` is still the live workspace snapshot and was verified for
/// the current contract version and verification inputs (Invariant I2).
pub(crate) async fn ensure_verified(
    inner: &Inner,
    goal: &str,
    rec: GoalRecord,
    ws: &str,
    base: &str,
    pin: &str,
) -> Result<(GoalRecord, bool)> {
    let lang = inner.lang();
    let has_machine = rec.contract.machine_criteria().next().is_some();
    // The held-out tests as they are now, read where they live (F-092): a verification that ran with others has
    // not verified the snapshot for these.
    let rec = if has_machine {
        let holdout = inner.store(|s| s.project(&rec.project_id))?.holdout_files;
        read_held_out_digest(inner, &rec.project_id, &rec.project_root, &holdout).await?;
        inner.store(|s| s.goal(goal))?
    } else {
        rec
    };
    // Verified for this contract as it is now: an amendment since the verification (or a verification an older
    // Tower recorded, with no version) has verified nothing of it, criteria or not (ADR-242). The same for the
    // verification inputs: the setup in effect, the held-out patterns and the held-out tests (F-092).
    let this_contract = rec.verified_version == Some(rec.contract.version);
    let these_inputs = rec.of_these_inputs(rec.verified_inputs.as_deref());
    if !this_contract || !these_inputs || rec.pin.as_deref() != Some(pin) || rec.verified_now() != Some(pin) {
        return Err(not_verified(lang));
    }
    let git = inner.git.clone();
    let (ws2, base2) = (ws.to_string(), base.to_string());
    let now = tokio::task::spawn_blocking(move || git.snapshot(Path::new(&ws2), &base2))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    if now.pin != pin {
        return Err(workspace_changed(lang));
    }
    Ok((rec, has_machine))
}

/// Coordinates the `OverrideSentinel` freshness check and atomic inbox/lifecycle
/// commit under the goal's mutation lock, preventing workspace edits or contract
/// amendments from interleaving between snapshot verification and approval.
pub(crate) async fn override_sentinel(inner: &Arc<Inner>, inbox_id: &str, goal: &str, said: &str) -> Result<()> {
    override_sentinel_with_handoff(inner, inbox_id, goal, said, std::future::ready(())).await
}

pub(crate) async fn override_sentinel_with_handoff<F>(
    inner: &Arc<Inner>,
    inbox_id: &str,
    goal: &str,
    said: &str,
    before_commit: F,
) -> Result<()>
where
    F: std::future::Future<Output = ()>,
{
    let lang = inner.lang();
    let _guard = inner.lock_goal_mutation(goal).await;
    let rec = inner.store(|s| s.goal(goal))?;
    let (Some(ws), Some(base), Some(pin)) = (rec.workspace.clone(), rec.base_commit.clone(), rec.pin.clone()) else {
        return Err(not_verified(lang));
    };
    if rec.state != LifecycleState::Paused || rec.pause_reason != Some(PauseReason::SentinelHigh) {
        return Err(not_verified(lang));
    }
    ensure_verified(inner, goal, rec, &ws, &base, &pin).await?;
    before_commit.await;

    let committed = inner.store(|s| {
        s.atomically(|s| {
            let current = s.goal(goal)?;
            let this_contract = current.verified_version == Some(current.contract.version);
            let these_inputs = current.of_these_inputs(current.verified_inputs.as_deref());
            let still_fresh = current.state == LifecycleState::Paused
                && current.pause_reason == Some(PauseReason::SentinelHigh)
                && this_contract
                && these_inputs
                && current.pin.as_deref() == Some(pin.as_str())
                && current.verified_now() == Some(pin.as_str());
            if !still_fresh {
                return Ok(Err(not_verified(lang)));
            }
            let item = s.inbox_item(inbox_id)?;
            if item.goal_id != goal || item.kind != InboxKind::Paused {
                return Ok(Err(not_verified(lang)));
            }
            s.resolve_inbox(inbox_id, said)?;
            let text = tr!(
                lang,
                "你确认了哨兵命中的改动，目标进入评审",
                "You confirmed the changes the sentinels flagged; the goal goes to review"
            );
            let note_entry = s.append(goal, EventKind::tower_note(text))?;
            let t1 = s.transition(goal, Transition::VerifyStarted, None, "")?;
            let note = tr!(lang, "哨兵命中已由你确认", "Sentinel hits confirmed by you");
            let t2 = s.transition(goal, Transition::VerifyPassed, None, &note)?;
            let title = &current.title;
            let opened = s.open_inbox(NewInboxItem {
                goal_id: goal.into(),
                kind: InboxKind::ReviewReady,
                title: tr!(lang, "待验收：{title}", "Ready to accept: {title}"),
                subject: current.title.clone(),
                body: current.submit_summary.clone().unwrap_or_default(),
                options: Vec::new(),
                allow_text: false,
                urgency: 3,
                engine_ref: None,
            })?;
            Ok(Ok((note_entry, t1, t2, opened)))
        })
    })?;
    let (note_entry, t1, t2, opened) = committed?;
    {
        let mut traces = inner.traces.lock().unwrap_or_else(PoisonError::into_inner);
        traces.push(note_entry);
        traces.push(t1);
        traces.push(t2);
    }
    inner.flush_traces();
    inner.emit_inbox();
    inner.emit_goal_now(goal);
    inner.push(&opened);
    Ok(())
}
