//! The human's and Tower's controls over a goal outside the engine's event
//! stream: pausing, resuming, abandoning, steering, and reporting failures
//! of background work.

use std::path::Path;
use std::sync::{Arc, PoisonError};

use serde_json::Value;
use tower_core::i18n::{Choice, pause_label, state_label};
use tower_core::lifecycle::Transition;
use tower_core::view::InboxKind;
use tower_core::{EventKind, Lang, LifecycleState, Mode, PauseReason, tr};
use tower_pi::UiAnswer;
use tower_store::NewInboxItem;

use crate::api::ToastLevel;
use crate::inner::Unclaimed;
use crate::run::{Starting, Stop, already_starting, human_notes_since_last_run, schedule, start_claimed, stop_engine};
use crate::{Error, Inner, Result, actions, invalid, prompts, verify};

/// The cards about a live run: its end, however it comes, withdraws them.
pub(crate) const RUN_CARDS: [InboxKind; 3] = [InboxKind::Question, InboxKind::Approval, InboxKind::Stalled];

/// What a run's cards are withdrawn with when it stopped.
pub(crate) fn run_stopped(lang: Lang) -> String {
    tr!(lang, "运行已停止", "The run stopped")
}

/// Moves a goal whose engine is not running into `paused`, and raises a
/// Needs-You item when leaving the pause needs a decision. A goal already
/// paused stays as it is: a pause you made stands.
pub(crate) fn pause_after_stop(inner: &Arc<Inner>, goal: &str, reason: PauseReason, detail: &str) -> Result<()> {
    record_pause(inner, goal, reason, detail, false)
}

/// A start that failed. Recorded even when the goal was already paused (a
/// retry from its card, a continue at launch): the pause then carries the
/// new failure, and there is a card to answer.
pub(crate) fn pause_failed_start(inner: &Arc<Inner>, goal: &str, reason: PauseReason, detail: &str) -> Result<()> {
    record_pause(inner, goal, reason, detail, true)
}

fn record_pause(inner: &Arc<Inner>, goal: &str, reason: PauseReason, detail: &str, again: bool) -> Result<()> {
    let rec = inner.store(|s| s.goal(goal))?;
    let lang = inner.lang();
    let mut withdraw = Vec::new();
    if rec.state == LifecycleState::Paused {
        if !again {
            return Ok(());
        }
        // A card still open is for the earlier reason.
        withdraw.push((&[InboxKind::Paused][..], tr!(lang, "又暂停了一次", "Paused again")));
    }
    withdraw.push((&RUN_CARDS, run_stopped(lang)));
    // The trace keeps the words of the moment; the card is worded on read.
    let note = tower_core::i18n::PauseNote::render(detail, lang);
    let item = reason.needs_human().then(|| {
        let allow_text = matches!(reason, PauseReason::IdleWithoutSubmit | PauseReason::AgentReportedBlocked);
        paused_item(&rec, reason, detail, lang, allow_text)
    });
    settle(inner, goal, &withdraw, Transition::Pause { reason }, &note, item)?;
    if reason == PauseReason::AgentReportedBlocked {
        let _ = crate::learning::record_calibration(inner, goal);
    }
    Ok(())
}

/// Withdraws a goal's cards, idles it, applies the transition and opens
/// the card it raises, in one store transaction: a transition the
/// lifecycle refuses leaves the cards and the mode as they were, and no one
/// (the interface, the phone page) sees half of it.
pub(crate) fn settle(
    inner: &Inner,
    goal: &str,
    withdraw: &[(&[InboxKind], String)],
    t: Transition,
    note: &str,
    item: Option<NewInboxItem>,
) -> Result<()> {
    let (entries, withdrawn, opened) = inner.store(|s| {
        s.atomically(|s| {
            let mut withdrawn = 0;
            for (kinds, why) in withdraw {
                withdrawn += s.withdraw_inbox(goal, kinds, why)?;
            }
            let mut entries = Vec::new();
            if s.goal(goal)?.mode != Mode::Idle {
                entries.push(s.append(goal, EventKind::ModeChanged { mode: Mode::Idle })?);
            }
            entries.push(s.transition(goal, t, None, note)?);
            Ok((entries, withdrawn, item.map(|i| s.open_inbox(i)).transpose()?))
        })
    })?;
    inner.traces.lock().unwrap_or_else(PoisonError::into_inner).extend(entries);
    inner.flush_traces();
    inner.emit_goal_now(goal);
    if withdrawn > 0 || opened.is_some() {
        inner.emit_inbox();
    }
    if let Some(opened) = opened {
        inner.push(&opened);
    }
    Ok(())
}

/// The Needs-You card for a pause that needs a way out.
pub(crate) fn paused_item(
    rec: &tower_store::GoalRecord,
    reason: PauseReason,
    detail: &str,
    lang: Lang,
    allow_text: bool,
) -> NewInboxItem {
    let why = pause_label(reason, lang);
    NewInboxItem {
        goal_id: rec.id.clone(),
        kind: InboxKind::Paused,
        title: tr!(lang, "已暂停：{why}", "Paused: {why}"),
        subject: why.into(),
        body: detail.into(),
        options: Choice::labels(&actions::pause_options(reason, rec), lang),
        // A held-out failure or blocked report is answered with a hint in your own words.
        allow_text: allow_text || matches!(reason, PauseReason::HeldOutFailed | PauseReason::AgentReportedBlocked),
        urgency: 2,
        engine_ref: None,
    }
}

/// Pauses a goal: stops its engine or verification, then records the pause.
pub(crate) async fn pause(inner: &Arc<Inner>, goal: &str, reason: PauseReason, detail: &str) -> Result<()> {
    let rec = inner.store(|s| s.goal(goal))?;
    // Paused with a run still the goal's (one whose end is being recorded): its end is waited for below.
    if rec.state == LifecycleState::Paused && inner.run_of(goal).is_none() {
        return Ok(());
    }
    if !matches!(
        rec.state,
        LifecycleState::Ready
            | LifecycleState::Running
            | LifecycleState::Claimed
            | LifecycleState::Verifying
            | LifecycleState::Paused
    ) {
        let lang = inner.lang();
        let state = state_label(rec.state, lang);
        return Err(invalid(tr!(lang, "{state}状态下不能暂停", "A goal that is {state} cannot be paused")));
    }
    if let Some(run) = inner.run_of(goal) {
        // Pins the agent's last state as the run ends (`end_run`), so edits
        // made while paused are the human's.
        stop_engine(inner, &run, Stop::Pause(reason)).await;
    }
    {
        // Under the verifications' lock: none starts between this cancel and the pause (one waiting on another that
        // ended meanwhile, F-094); one that starts after it finds the goal paused (`verify::claim`).
        let mut verifications = inner.verifications.lock().unwrap_or_else(PoisonError::into_inner);
        verify::cancel_held(inner, &mut verifications, goal);
        pause_after_stop(inner, goal, reason, detail)?;
    }
    // A start that began its run just before this pause was recorded.
    if let Some(run) = inner.run_of(goal) {
        stop_engine(inner, &run, Stop::Pause(reason)).await;
    }
    schedule(inner).await;
    Ok(())
}

/// Background work must never fail silently and leave a goal stuck: the
/// failure becomes an error in the trace, a toast, and — when the goal can
/// still be paused — a Needs-You card with a way out.
pub(crate) async fn report(inner: &Arc<Inner>, goal: &str, result: Result<()>) {
    let Err(e) = result else { return };
    let lang = inner.lang();
    let detail = tr!(lang, "Tower 内部错误：{e}", "Tower internal error: {e}");
    tracing::error!(goal, error = %e, "background step failed");
    let _ = inner.append(goal, EventKind::EngineError { message: detail.clone() });
    inner.toast(goal, ToastLevel::Error, detail.clone());
    if let Err(again) = Box::pin(pause(inner, goal, PauseReason::Internal, &detail)).await {
        tracing::error!(goal, error = %again, "could not pause after an internal error");
    }
}

/// Continues a paused goal. Each pause reason has one way out
/// (`docs/03` §3.2.1); this is the default "continue" for all of them.
pub(crate) async fn resume(inner: &Arc<Inner>, goal: &str) -> Result<()> {
    let rec = inner.store(|s| s.goal(goal))?;
    let lang = inner.lang();
    if rec.state != LifecycleState::Paused {
        return Err(invalid(tr!(lang, "只有已暂停的目标可以继续", "Only a paused goal can be resumed")));
    }
    inner.withdraw(goal, &[InboxKind::Paused], &tr!(lang, "已继续", "Resumed"));
    let reason = rec.pause_reason.unwrap_or(PauseReason::Human);
    if reason == PauseReason::VerifyEnvError {
        verify::spawn_asked(inner.clone(), goal.into());
        return Ok(());
    }
    // What you changed meanwhile is recorded as yours first.
    let edits = human_edits(inner, goal).await.unwrap_or_default();
    // Paused after the agent handed its work in and before a verification judged it (while the hand-in finished, or
    // during its verification): the submission stands and is verified, as it is now (docs/03 §3.2.1, F-094).
    if kept_submission(inner, goal)? {
        verify::spawn_asked(inner.clone(), goal.into());
        return Ok(());
    }
    let notes = human_notes_since_last_run(inner, goal);
    // The prompt is for the agent, so the reason is in English. A goal whose
    // agent never ran (its first start failed) starts as a first run: the
    // goal brief goes before this either way (`run::launch`).
    let message = if rec.run_no == 0 {
        prompts::first_run(&notes)
    } else {
        prompts::resume(pause_label(reason, Lang::En), &notes, &edits)
    };
    // The slot is claimed in the same step as the check, so a start the
    // scheduler makes meanwhile cannot take it too.
    let starting = match Starting::claim(inner, goal, Some(inner.settings().max_concurrent as usize)) {
        Ok(s) => s,
        Err(Unclaimed::Full) => {
            inner.transition(goal, Transition::Resume, None, &tr!(lang, "等待执行槽位", "Waiting for a free slot"))?;
            return Ok(());
        }
        Err(Unclaimed::Starting) => return Err(already_starting(inner)),
    };
    // Tower quitting is not a new attempt: the same run continues.
    let purpose = if reason == PauseReason::AppQuit { "continue" } else { "resume" };
    start_claimed(inner, goal, purpose, message, starting).await
}

/// Whether the goal's last run ended handing its work in, and since the agent handed it in no verification has
/// finished, you wrote nothing to the agent and changed none of its files. A note or an edit is for the agent to
/// hear: the resume then starts it with them, as for any pause, since a verification's automatic rework would carry
/// neither. A note sent while the hand-in's engine was closing counts too: that engine is gone.
fn kept_submission(inner: &Inner, goal: &str) -> Result<bool> {
    let Some(ended) = inner.store(|s| s.last_event(goal, "run_ended"))? else { return Ok(false) };
    if !matches!(&ended.event, EventKind::RunEnded { outcome, .. } if outcome == "submitted") {
        return Ok(false);
    }
    let handed_in = inner.store(|s| s.last_event(goal, "submitted"))?.map_or(ended.seq, |e| e.seq.min(ended.seq));
    for kind in ["verify_finished", "steered", "human_edited"] {
        if inner.store(|s| s.last_event(goal, kind))?.is_some_and(|e| e.seq > handed_in) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Snapshots the workspace; returns the new pin when it changed.
pub(crate) async fn repin(inner: &Arc<Inner>, goal: &str) -> Result<Option<(String, Option<String>)>> {
    Ok(pin_now(inner, goal).await?.filter(|(new, old)| old.as_deref() != Some(new.as_str())))
}

/// Snapshots the workspace and records the pin when it changed; returns the
/// pin now and the one before (none without a workspace).
async fn pin_now(inner: &Arc<Inner>, goal: &str) -> Result<Option<(String, Option<String>)>> {
    snapshot(inner, goal, true).await
}

/// Snapshots the workspace, recording the pin when `record` and it changed;
/// returns the pin now and the goal's pin before (none without a workspace).
async fn snapshot(inner: &Arc<Inner>, goal: &str, record: bool) -> Result<Option<(String, Option<String>)>> {
    let rec = inner.store(|s| s.goal(goal))?;
    let (Some(ws), Some(base)) = (rec.workspace.clone(), rec.base_commit.clone()) else { return Ok(None) };
    let git = inner.git.clone();
    let snap = tokio::task::spawn_blocking(move || git.snapshot(Path::new(&ws), &base))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    if record && rec.pin.as_deref() != Some(snap.pin.as_str()) {
        inner.append(
            goal,
            EventKind::Pinned {
                pin: snap.pin.clone(),
                files: snap.stat.files,
                additions: snap.stat.additions,
                deletions: snap.stat.deletions,
            },
        )?;
    }
    Ok(Some((snap.pin, rec.pin)))
}

/// Records the end of a run with the snapshot of what it left (`end_pin`),
/// taken now that Tower knows it stopped: its engine is gone and nothing it
/// started still runs. Edits after this pin are the human's; the run's own
/// are before it (ADR-243). A snapshot that fails leaves no end pin, and
/// then no edit is said to be the human's. A submission's snapshot is not
/// recorded as the goal's pin: its verification records that, first thing,
/// and may wait (for a preflight still running); the end pin covers a pause
/// before it. `brief` is the contract version of the brief the run's engine
/// took, if it took one; `ran_ms` how long it ran (the goal's wall clock adds it).
pub(crate) async fn end_run(
    inner: &Arc<Inner>,
    goal: &str,
    run_no: u32,
    outcome: &str,
    brief: Option<u32>,
    ran_ms: Option<u64>,
) -> Result<()> {
    let end_pin = match snapshot(inner, goal, outcome != "submitted").await {
        Ok(pinned) => pinned.map(|(pin, _)| pin),
        Err(e) => {
            tracing::warn!(goal, error = %e, "could not snapshot the workspace a run left");
            None
        }
    };
    inner.append(goal, EventKind::RunEnded { run_no, outcome: outcome.into(), end_pin, brief, ran_ms })?;
    Ok(())
}

/// The pin Tower took once it knew the goal's last run had stopped: a pin
/// after the run's end (a verification, the human's own edit in the review),
/// else that run's end pin. Before it the agent may have written anything,
/// so only a change after it is the human's. None when there is no such pin
/// (the run was cut short and its workspace could not be pinned).
fn pin_since_the_run_stopped(inner: &Inner, goal: &str) -> Result<Option<String>> {
    let pinned = inner.store(|s| s.last_event(goal, "pinned"))?;
    let pin_of = |e: tower_core::view::TraceEntry| match e.event {
        EventKind::Pinned { pin, .. } => Some(pin),
        _ => None,
    };
    let Some(ended) = inner.store(|s| s.last_event(goal, "run_ended"))? else { return Ok(pinned.and_then(pin_of)) };
    if let Some(p) = pinned.filter(|p| p.seq > ended.seq) {
        return Ok(pin_of(p));
    }
    Ok(match ended.event {
        EventKind::RunEnded { end_pin, .. } => end_pin,
        _ => None,
    })
}

/// Files the human changed in the workspace since the run stopped, recorded
/// as a fact and handed to the agent on resume ("I'll fix it"). None when
/// Tower has no pin from after the run stopped (it was cut short and its
/// workspace could not be pinned): the agent's edits are never the human's.
async fn human_edits(inner: &Arc<Inner>, goal: &str) -> Result<Vec<String>> {
    let since = pin_since_the_run_stopped(inner, goal)?;
    let Some((new, _)) = pin_now(inner, goal).await? else { return Ok(Vec::new()) };
    let Some(old) = since.filter(|old| *old != new) else { return Ok(Vec::new()) };
    let rec = inner.store(|s| s.goal(goal))?;
    let Some(ws) = rec.workspace else { return Ok(Vec::new()) };
    let git = inner.git.clone();
    let files = tokio::task::spawn_blocking(move || git.changed_between(Path::new(&ws), &old, &new))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    if !files.is_empty() {
        inner.append(goal, EventKind::HumanEdited { files: files.clone() })?;
    }
    Ok(files)
}

pub(crate) async fn abandon(inner: &Arc<Inner>, goal: &str) -> Result<()> {
    if let Some(run) = inner.run_of(goal) {
        stop_engine(inner, &run, Stop::Abandon).await;
    }
    let cards = [InboxKind::Assumption, InboxKind::Paused, InboxKind::ReviewReady, InboxKind::CiFailed];
    let why = tr!(inner.lang(), "目标已放弃", "The goal was abandoned");
    {
        // As in `pause`: no verification starts between the cancel and the abandon.
        let mut verifications = inner.verifications.lock().unwrap_or_else(PoisonError::into_inner);
        verify::cancel_held(inner, &mut verifications, goal);
        settle(inner, goal, &[(&RUN_CARDS, why.clone()), (&cards, why)], Transition::Abandon, "", None)?;
    }
    // A start that began its run just before the goal was abandoned.
    if let Some(run) = inner.run_of(goal) {
        stop_engine(inner, &run, Stop::Abandon).await;
    }
    let _ = crate::ports_pool::release_for_root(&inner.paths.root, goal);
    let _ = crate::learning::record_calibration(inner, goal);
    schedule(inner).await;
    Ok(())
}

/// Ends a goal that needs nothing more, by you or, a day after it was merged, by Tower.
pub(crate) async fn archive(inner: &Arc<Inner>, goal: &str, note: &str) -> Result<()> {
    inner.transition(goal, Transition::Archive, None, note)?;
    let _ = crate::ports_pool::release_for_root(&inner.paths.root, goal);
    let cards = [InboxKind::ReviewReady, InboxKind::Assumption, InboxKind::Paused, InboxKind::CiFailed];
    inner.withdraw(goal, &cards, &tr!(inner.lang(), "已归档", "Archived"));
    // A goal may have waited for this one.
    schedule(inner).await;
    Ok(())
}

pub(crate) async fn steer(inner: &Arc<Inner>, goal: &str, text: &str) -> Result<String> {
    steer_with_queue(inner, goal, text, None, false).await
}

/// Sends a steering directive to a goal. When `queue` is `true`, queues the
/// directive for the next turn (via `follow_up` when running) without
/// interrupting an in-flight tool turn. `said` is what the person wrote when
/// `text` is Tower's wording of it.
pub(crate) async fn steer_with_queue(
    inner: &Arc<Inner>,
    goal: &str,
    text: &str,
    said: Option<&str>,
    queue: bool,
) -> Result<String> {
    let text = text.trim();
    let lang = inner.lang();
    if text.is_empty() {
        return Err(invalid(tr!(lang, "转向内容不能为空", "The steer cannot be empty")));
    }
    inner.append(goal, EventKind::Steered { text: text.into(), said: said.map(Into::into) })?;
    let Some(run) = inner.run_of(goal) else {
        inner.toast(
            goal,
            ToastLevel::Info,
            tr!(
                lang,
                "目标没有在运行：这条批注会在下次运行开始时带给 Agent",
                "The goal is not running: the agent gets this note when the next run starts"
            ),
        );
        return Ok("queued_for_next_run".into());
    };
    if queue {
        inner.append(goal, EventKind::Injected { channel: "follow_up".into(), text: text.into(), brief: None })?;
        let resp = run.engine.follow_up(text).await.map_err(Error::from)?;
        return Ok(resp.data.get("disposition").and_then(Value::as_str).unwrap_or("queued_for_next_turn").to_string());
    }
    inner.append(goal, EventKind::Injected { channel: "steer".into(), text: text.into(), brief: None })?;
    let resp = run.engine.steer(text).await.map_err(Error::from)?;
    Ok(resp.data.get("disposition").and_then(Value::as_str).unwrap_or("queued").to_string())
}

/// Answers an engine dialog previously turned into an inbox item.
pub(crate) fn answer_dialog(inner: &Arc<Inner>, goal: &str, ui_id: &str, response: &str) -> Result<()> {
    let run = inner.run_of(goal).ok_or_else(|| {
        invalid(tr!(
            inner.lang(),
            "Agent 已不在运行，这个问题已失效",
            "The agent is no longer running; this question has expired"
        ))
    })?;
    // Under the mode's lock, which a question holds from its inbox item to its dialog: the dialog is found whenever the
    // question could be answered (review 20). One not found is not sent as text to a dialog the engine may never have
    // opened, or already let go.
    let mode = run.lock_mode();
    let Some((_, method)) = run.flags().dialogs.remove(ui_id) else {
        tracing::warn!(goal, ui_id, "an answer found no open dialog");
        return Err(invalid(tr!(
            inner.lang(),
            "Agent 已不再等这个问题的回答",
            "The agent is no longer waiting for an answer to this question"
        )));
    };
    let answer = match method.as_str() {
        "confirm" => UiAnswer::Confirmed(
            matches!(Choice::parse(response), Some(Choice::Yes | Choice::Allow)) || response.trim() == "true",
        ),
        _ if response.is_empty() => UiAnswer::Cancelled,
        _ => UiAnswer::Value(response.into()),
    };
    // Answered: back to the call still at work, if one runs beside the question (review 17), else thinking. Written
    // before the answer goes, so what the engine does with it (a call ending at once) is always recorded after it:
    // sent first, a call that ended in the meantime was skipped over (iteration 20, one flow run in ten). The lock is
    // held until the answer is sent, so a call that ends in between waits for both (review 20). The answer goes even
    // if the mode could not be written: Pi is waiting on it.
    let settled = if run.flags().dialogs.is_empty() { crate::run::settle_held(inner, &run, &mode) } else { Ok(()) };
    run.engine.answer(ui_id, &answer)?;
    crate::run::between(&run, "answer-sent");
    drop(mode);
    settled
}

#[cfg(test)]
mod tests {
    use tower_core::contract::Contract;
    use tower_store::NewGoal;

    use super::*;
    use crate::schedule::tests::supervisor;

    /// A goal with an open question and an agent mode, after `before` moved
    /// it through the lifecycle.
    fn thinking_goal_with_a_question(inner: &Inner, project: &str, before: &[Transition]) -> String {
        inner
            .store(|s| {
                let contract = Contract::quick("x", Some("true".into()), Lang::En);
                let g = s.create_goal(NewGoal { project_id: project.into(), title: "x".into(), contract })?.id;
                for t in before {
                    s.transition(&g, *t, None, "")?;
                }
                s.append(&g, EventKind::ModeChanged { mode: Mode::Thinking })?;
                s.open_inbox(NewInboxItem {
                    goal_id: g.clone(),
                    kind: InboxKind::Question,
                    title: "Which id?".into(),
                    subject: String::new(),
                    body: String::new(),
                    options: Vec::new(),
                    allow_text: true,
                    urgency: 2,
                    engine_ref: None,
                })?;
                Ok(g)
            })
            .unwrap()
    }

    /// What a refused step must leave as it was.
    fn state(inner: &Inner, goal: &str) -> (Mode, usize, usize) {
        inner
            .read_store(|s| {
                let open = s.open_inbox_items()?.iter().filter(|i| i.goal_id == goal).count();
                Ok((s.goal(goal)?.mode, open, s.trace(goal, None, 1000)?.len()))
            })
            .unwrap()
    }

    #[tokio::test]
    async fn an_abandon_the_lifecycle_refuses_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        let g = thinking_goal_with_a_question(&sup.inner, &pid, &[Transition::Abandon]);
        let before = state(&sup.inner, &g);

        assert!(abandon(&sup.inner, &g).await.is_err());

        assert_eq!(state(&sup.inner, &g), before, "(mode, open cards, trace length)");
    }

    #[tokio::test]
    async fn a_pause_the_lifecycle_refuses_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        // A draft cannot pause.
        let g = thinking_goal_with_a_question(&sup.inner, &pid, &[]);
        let before = state(&sup.inner, &g);

        assert!(pause_failed_start(&sup.inner, &g, PauseReason::EngineCrash, "crashed").is_err());

        assert_eq!(state(&sup.inner, &g), before, "(mode, open cards, trace length)");
    }
}
