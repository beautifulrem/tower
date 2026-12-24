//! What a run's engine session already knows, and the goal brief for what it
//! does not (ADR-243). A session handle belongs to the engine that wrote it;
//! a run's first message carries the brief whenever its session is new, its
//! engine never took a brief (it refused the message, or Tower could not
//! tell), or it was briefed on another version of the contract. The goal,
//! not the engine's transcript, is what the agent works from.

use tower_core::Contract;
use tower_core::i18n::pause_label;
use tower_pi::ImageAttachment;
use tower_store::GoalRecord;

use super::*;

/// The engine a run starts and the session file it was asked to resume.
#[derive(Debug, Clone)]
pub(super) struct Session {
    pub engine: String,
    pub resume: Option<PathBuf>,
}

/// The session file `engine` may resume: the goal's latest, when that engine
/// wrote it and it is still there. A handle recorded before engines were
/// (no engine) is resumed by none: that run starts a new session, briefed.
pub(super) fn resumable(inner: &Inner, goal: &GoalRecord, engine: &str) -> Option<PathBuf> {
    let file = goal.session_file.as_deref()?;
    (session_engine(inner, &goal.id).as_deref() == Some(engine)).then(|| PathBuf::from(file)).filter(|p| p.exists())
}

/// The engine of the goal's latest session handle, when it was recorded.
fn session_engine(inner: &Inner, goal: &str) -> Option<String> {
    match inner.store(|s| s.last_event(goal, "session_attached")).ok()??.event {
        EventKind::SessionAttached { engine, .. } => engine,
        _ => None,
    }
}

/// Records the session the engine reports when it is not the goal's latest
/// handle, or that handle is not this engine's. Returns whether the engine
/// resumed the session it was asked to: it reports the same file.
pub(super) fn attach(inner: &Inner, goal: &GoalRecord, session: &Session, reported: Option<&str>) -> Result<bool> {
    if let Some(file) = reported
        && (goal.session_file.as_deref() != Some(file)
            || session_engine(inner, &goal.id).as_deref() != Some(session.engine.as_str()))
    {
        let engine = Some(session.engine.clone());
        inner.append(&goal.id, EventKind::SessionAttached { session_file: file.into(), engine })?;
    }
    Ok(session.resume.as_deref().is_some_and(|r| reported.is_some_and(|f| Path::new(f) == r)))
}

/// What the human did since the last first message an engine took, for the
/// run that has just begun: the files they edited, and the notes they wrote
/// while no run went on or sent into the last one, which an engine only says
/// it queued. A run whose first message was refused, or never sent, used up
/// none of it.
fn from_human(inner: &Inner, goal: &str) -> Result<(Vec<String>, Vec<String>)> {
    // How many of these events the current run opens with, and how many of
    // them its first message carried.
    let (mut theirs, mut opens_with, mut told) = (Vec::new(), 0, 0);
    let mut just_ended = false;
    let kinds = ["steered", "human_edited", "run_started", "injected", "run_ended", "state_changed"];
    for e in inner.store(|s| s.events_of(goal, &kinds))? {
        match e {
            event @ (EventKind::Steered { .. } | EventKind::HumanEdited { .. }) => theirs.push(event),
            EventKind::RunStarted { .. } => {
                theirs.drain(..told);
                (opens_with, told) = (theirs.len(), 0);
            }
            EventKind::Injected { channel, .. } if channel == "prompt" => told = opens_with,
            EventKind::RunEnded { .. } => just_ended = true,
            EventKind::StateChanged { reason, .. } => {
                if just_ended && reason == Some(PauseReason::PrepareFailed) {
                    told = 0;
                }
                just_ended = false;
            }
            _ => {}
        }
    }
    let (mut edits, mut notes) = (Vec::new(), Vec::new());
    for event in theirs.into_iter().take(opens_with) {
        match event {
            EventKind::HumanEdited { files } => edits.extend(files),
            EventKind::Steered { text, .. } => notes.push(text),
            _ => {}
        }
    }
    edits.sort();
    edits.dedup();
    Ok((edits, notes))
}

/// A run's first message: `message`, after the goal brief when the session
/// does not know the current contract (the first run, a new session, one
/// whose engine never took a brief, a contract amended since its last brief),
/// and with what the human wrote and edited meanwhile.
/// Returns the text, the images to send with it and the contract version it
/// briefs, if it does.
pub(super) fn opening(
    inner: &Inner,
    goal: &GoalRecord,
    resumed: bool,
    message: String,
) -> Result<(String, Vec<ImageAttachment>, Option<u32>)> {
    // Changes you ask for are recorded as a note too: the message itself.
    let (edits, mut notes) = from_human(inner, &goal.id)?;
    notes.retain(|n| *n != message);
    let message = prompts::with_human(message, &edits, &notes);
    let visible = agent_contract(inner, goal);
    let taken = inner.store(|s| s.last_brief(&goal.id)).ok().flatten();
    // This session's: taken after its handle was recorded. A brief another
    // session took, or one sent and not taken, is not this session's.
    let since = inner.store(|s| s.last_event(&goal.id, "session_attached")).ok().flatten().map(|e| e.seq);
    let known = taken.filter(|(seq, _)| since.is_some_and(|s| *seq > s)).map(|(_, v)| v);
    if goal.run_no > 0 && resumed && known == Some(visible.version) {
        return Ok((message, Vec::new(), None));
    }
    let facts = facts(inner, goal, &visible, taken.map(|(_, v)| v));
    let text = prompts::with_brief(&prompts::brief(&goal.title, &visible, &facts), &message);
    // A new session gets the contract's images too; a resumed one has them.
    let images = if resumed { Vec::new() } else { contract_images(inner, goal, &visible) };
    Ok((text, images, Some(visible.version)))
}

/// What Tower recorded about the goal, for its brief: results of Tower's
/// verification on the current snapshot, for the criteria the agent may see,
/// and the pause the goal is leaving. Nothing the agent said.
fn facts(inner: &Inner, goal: &GoalRecord, visible: &Contract, briefed: Option<u32>) -> prompts::BriefFacts {
    let mut facts = prompts::BriefFacts {
        amended_from: briefed.filter(|v| *v != visible.version),
        last_stop: goal
            .pause_reason
            .filter(|_| goal.state == LifecycleState::Paused)
            .map(|r| pause_label(r, tower_core::Lang::En).to_string()),
        ..Default::default()
    };
    let criteria = inner.read_store(|s| s.detail(&goal.id)).map(|d| d.criteria).unwrap_or_default();
    for c in &visible.criteria {
        let result = criteria.iter().find(|v| v.criterion.id == c.id).and_then(|v| v.verified.as_ref());
        let Some(r) = result.filter(|r| !r.stale && goal.pin.as_deref() == Some(r.pin.as_str())) else { continue };
        if r.passed { &mut facts.passed } else { &mut facts.failed }.push(c.id.clone());
    }
    facts
}

/// The contract's images, loaded only from the goal's own folders.
fn contract_images(inner: &Inner, goal: &GoalRecord, c: &Contract) -> Vec<ImageAttachment> {
    let goal_dir = inner.paths.goal_dir(&goal.id);
    let att_dir = goal_dir.join("attachments");
    prompts::load_image_attachments(&prompts::contract_attachments(c), &[&att_dir, &goal_dir])
}
