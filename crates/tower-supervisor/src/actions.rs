//! Human decisions: answering Needs-You items, reviewing, accepting.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use tower_core::i18n::Choice;
use tower_core::lifecycle::Transition;
use tower_core::view::{InboxItem, InboxKind, ModelInfo};
use tower_core::{EventKind, LifecycleState, PauseReason, tr};
use tower_pi::{Engine, EngineConfig};
use tower_store::GoalRecord;

use crate::api::{ReviewComment, ToastLevel};
use crate::{Inner, Result, control, invalid, prompts, run, verify};

/// The ways out of each pause reason, offered on its Needs-You card.
pub(crate) fn pause_options(reason: PauseReason) -> Vec<Choice> {
    use Choice::*;
    match reason {
        PauseReason::VerifyFailedLimit => vec![OneMoreRework, Abandon],
        PauseReason::VerifyEnvError => vec![Reverify, Abandon],
        PauseReason::BudgetSoftCap => vec![RaiseSoftCap, Abandon],
        PauseReason::BudgetHardCap => vec![DoubleBudget, Abandon],
        PauseReason::IdleWithoutSubmit => vec![Continue, Abandon],
        PauseReason::EngineCrash | PauseReason::ProviderError | PauseReason::PrepareFailed | PauseReason::Internal => {
            vec![Retry, Abandon]
        }
        PauseReason::SentinelHigh => vec![SentinelRework, OverrideSentinel, Abandon],
        PauseReason::WallClockCap => vec![MoreTime, Abandon],
        PauseReason::DependenciesChanged => vec![InstallWithNetwork, AnotherWay, Abandon],
        PauseReason::HeldOutFailed => vec![TellFailingNames, ShowHeldOutFailure, Abandon],
        PauseReason::CriteriaCannotRun => vec![Retry, RealTestFailure, Abandon],
        PauseReason::AgentReportedBlocked => vec![Continue, Abandon],
        PauseReason::Human | PauseReason::AppQuit => vec![Continue],
    }
}

/// The option `response` picks, as the item stores it: the same text, or
/// the same choice written in the other language. Items keep the language
/// they were created in; the interface may have switched since.
pub(crate) fn pick_option<'a>(options: &'a [String], response: &str) -> Option<&'a str> {
    let choice = Choice::parse(response);
    options
        .iter()
        .find(|o| *o == response)
        .or_else(|| options.iter().find(|o| choice.is_some() && Choice::parse(o) == choice))
        .map(String::as_str)
}

/// Confirms or rejects an assumption card, with an optional note to the
/// agent either way.
pub(crate) async fn answer_assumption(inner: &Arc<Inner>, inbox_id: &str, approved: bool, note: &str) -> Result<()> {
    let item = inner.store(|s| s.inbox_item(inbox_id))?;
    if item.kind != InboxKind::Assumption {
        return Err(invalid(tr!(inner.lang(), "这不是一条假设", "This is not an assumption")));
    }
    let label = if approved { Choice::Approve } else { Choice::Reject }.label(inner.lang());
    let resolved = inner.store(|s| s.resolve_inbox(inbox_id, label))?;
    inner.emit_inbox();
    inner.emit_goal_now(&item.goal_id);
    review_claim(inner, &item.goal_id, &resolved.engine_ref.unwrap_or_default(), approved, note.trim()).await
}

/// Whether an agent reads what you write beside this option. It is refused beside a choice that sets no agent to work,
/// and in a dialog of an extension of yours, which knows only the options it wrote.
fn takes_note(inner: &Inner, item: &InboxItem, choice: Option<Choice>) -> Result<bool> {
    use Choice::*;
    Ok(match item.kind {
        InboxKind::Question => item.allow_text,
        InboxKind::Approval | InboxKind::Assumption => true,
        // Every way on from here is a verification.
        InboxKind::Paused
            if inner.store(|s| s.goal(&item.goal_id))?.pause_reason == Some(PauseReason::VerifyEnvError) =>
        {
            false
        }
        _ => !matches!(
            choice,
            Some(Abandon | Reverify | InstallWithNetwork | OverrideSentinel | Dismiss | KeepWaiting | Pause)
        ),
    })
}

/// What an answer says: the option as the item stores it (so the engine, or the extension that offered it, sees the
/// label it wrote, whatever language was used), and what you wrote, beside it or alone.
fn read_answer<'a>(
    inner: &Inner,
    item: &'a InboxItem,
    response: &'a str,
    note: &'a str,
) -> Result<(Option<&'a str>, &'a str)> {
    let lang = inner.lang();
    let Some(option) = pick_option(&item.options, response) else {
        if item.options.is_empty() || item.allow_text {
            return Ok((None, response.trim()));
        }
        return Err(invalid(tr!(lang, "请选择一个选项", "Pick one of the options")));
    };
    if !note.trim().is_empty() && !takes_note(inner, item, Choice::parse(option))? {
        return Err(invalid(tr!(
            lang,
            "这一项不启动 Agent，写的字没有地方送；清空再选",
            "This choice does not start the agent, so nothing would read what you wrote; clear it, then choose"
        )));
    }
    Ok((Some(option), note.trim()))
}

/// Answers an open item with `response`, one of its options or your own words, and with `note`, what you wrote beside
/// the option for the agent.
pub(crate) async fn answer(inner: &Arc<Inner>, inbox_id: &str, response: &str, note: &str) -> Result<()> {
    let item = inner.store(|s| s.inbox_item(inbox_id))?;
    let lang = inner.lang();
    if item.kind == InboxKind::ReviewReady {
        return Err(invalid(tr!(
            lang,
            "待验收的目标请在评审中验收或要求修改",
            "Accept this goal or request changes in the review"
        )));
    }
    let (option, words) = read_answer(inner, &item, response, note)?;
    let choice = option.and_then(Choice::parse);
    // The agent hears a note on a question or a refusal in the answer itself: sent on its own, it would wait for the
    // turn to end, and be dropped if the agent hands its work in first.
    let allowed = item.kind == InboxKind::Approval && choice == Some(Choice::Allow);
    let said = match (option, item.kind) {
        (Some(o), InboxKind::Question | InboxKind::Approval) if !words.is_empty() && !allowed => {
            format!("{o}\n{words}")
        }
        _ => option.unwrap_or(words).to_string(),
    };
    // Fetched first: without GitHub's answer there is nothing to send, and the card stays to try again.
    let ci_failures = if item.kind == InboxKind::CiFailed && choice != Some(Choice::Dismiss) {
        Some(crate::pr::ci_failures(inner, &item.goal_id).await?)
    } else {
        None
    };
    if item.kind == InboxKind::Paused && choice == Some(Choice::OverrideSentinel) {
        return verify::override_sentinel(inner, inbox_id, &item.goal_id, &said).await;
    }
    let resolved = inner.store(|s| s.resolve_inbox(inbox_id, &said))?;
    inner.emit_inbox();
    inner.emit_goal_now(&item.goal_id);
    let goal = item.goal_id.as_str();

    match item.kind {
        InboxKind::Question | InboxKind::Approval => {
            if allowed && !words.is_empty() {
                run::steer(inner, goal, words).await?;
            }
            let ui_id = resolved
                .engine_ref
                .ok_or_else(|| invalid(tr!(lang, "缺少引擎请求编号", "The engine request id is missing")))?;
            run::answer_dialog(inner, goal, &ui_id, &said)?;
        }
        InboxKind::Assumption => {
            let claim_id = resolved.engine_ref.unwrap_or_default();
            review_claim(inner, goal, &claim_id, choice == Some(Choice::Approve), words).await?;
        }
        InboxKind::Paused => {
            for_next_run(inner, goal, words)?;
            on_pause_choice(inner, goal, choice).await?
        }
        InboxKind::Stalled => match choice {
            Some(Choice::KeepWaiting) => {}
            Some(Choice::Pause) => {
                let note = tr!(lang, "你在卡住提醒中暂停了它", "You paused it from the stall alert");
                run::pause(inner, goal, PauseReason::Human, &note).await?
            }
            _ => {
                run::steer(inner, goal, words).await?;
            }
        },
        InboxKind::CiFailed => {
            if let Some(failures) = ci_failures {
                // Words alone go with the failures: what they ask of the agent is about them.
                for_next_run(inner, goal, words)?;
                let note = tr!(lang, "把 CI 失败发给了 Agent", "Sent the CI failures to the agent");
                inner.transition(goal, Transition::RequestChanges, None, &note)?;
                run::start_run(inner, goal, "ci-fix", failures).await?;
            }
        }
        InboxKind::ReviewReady => {}
    }
    Ok(())
}

/// Records what you wrote to the agent of a goal with no run: the next run opens with it.
fn for_next_run(inner: &Inner, goal: &str, note: &str) -> Result<()> {
    if !note.is_empty() {
        inner.append(goal, EventKind::Steered { text: note.into(), said: None })?;
    }
    Ok(())
}

async fn on_pause_choice(inner: &Arc<Inner>, goal: &str, choice: Option<Choice>) -> Result<()> {
    let rec = inner.store(|s| s.goal(goal))?;
    let lang = inner.lang();
    match choice {
        Some(Choice::Abandon) => run::abandon(inner, goal).await,
        Some(Choice::Reverify) => {
            verify::spawn_asked(inner.clone(), goal.into());
            Ok(())
        }
        Some(Choice::InstallWithNetwork) => {
            // The approval covers exactly this snapshot: if the agent changes
            // anything, verification asks again.
            if let Some(fingerprint) = inner.store(|s| s.goal(goal))?.pin {
                inner.append(goal, EventKind::SetupNetworkApproved { fingerprint })?;
            }
            verify::spawn_asked(inner.clone(), goal.into());
            Ok(())
        }
        Some(Choice::OneMoreRework) => {
            let mut c = rec.contract.clone();
            let next_rework = rec.rework_cycles + 1;
            c.max_rework = next_rework;
            let (eff, escalated) = inner.effective_model_for(&rec, next_rework);
            if escalated
                && let Some(target) = eff
                && c.model != target
            {
                let from_model = if c.model.is_empty() { inner.settings().default_model } else { c.model.clone() };
                c.model = target.clone();
                let _ = inner.append(
                    goal,
                    EventKind::ModelEscalated { from_model, to_model: target, rework_cycle: next_rework },
                );
            }
            c.version += 1;
            inner.append(goal, EventKind::ContractRatified { contract: c.clone() })?;
            let failures = last_failures(inner, &rec, false)?;
            let msg = prompts::rework(next_rework, c.max_rework, &failures);
            run::start_run(inner, goal, "rework", msg).await
        }
        Some(Choice::OverrideSentinel) => {
            // The human looked at what the sentinels found and accepts it:
            // the verified snapshot goes to review, with the override on record.
            let text = tr!(
                lang,
                "你确认了哨兵命中的改动，目标进入评审",
                "You confirmed the changes the sentinels flagged; the goal goes to review"
            );
            inner.append(goal, EventKind::tower_note(text))?;
            inner.transition(goal, Transition::VerifyStarted, None, "")?;
            let note = tr!(lang, "哨兵命中已由你确认", "Sentinel hits confirmed by you");
            inner.transition(goal, Transition::VerifyPassed, None, &note)?;
            let body = tr!(
                lang,
                "全部机器标准通过；哨兵命中已由你确认",
                "Every machine criterion passed; you confirmed the sentinel hits"
            );
            verify::review_ready(inner, goal, &body)
        }
        Some(Choice::RealTestFailure) => {
            // Your call: what looked like a refusal is how the test fails on
            // your code. It counts as failing before the change (red).
            let detail = inner.store(|s| s.detail(goal))?;
            for c in detail.criteria.iter().filter(|c| c.base_error.is_some()) {
                if let tower_core::CriterionKind::Exec { command, .. } = &c.criterion.kind {
                    inner.append(
                        goal,
                        EventKind::BaselineResult {
                            criterion: c.criterion.id.clone(),
                            command: command.clone(),
                            base: rec.base_commit.clone().unwrap_or_default(),
                            passed: false,
                            error: None,
                        },
                    )?;
                }
            }
            let text = tr!(
                lang,
                "你确认这是真的测试失败，按改动前失败记录",
                "You confirmed it is a real test failure; recorded as failing before the change"
            );
            inner.append(goal, EventKind::tower_note(text))?;
            run::resume(inner, goal).await
        }
        Some(Choice::TellFailingNames) => {
            let text = tr!(
                lang,
                "你只把失败的保留测试名称告诉了 Agent",
                "You told the agent only the names of the failing held-out tests"
            );
            inner.append(goal, EventKind::tower_note(text))?;
            let failing: Vec<(String, String, Vec<String>)> = last_failures(inner, &rec, true)?
                .into_iter()
                .map(|f| (f.id, f.title, prompts::failing_tests(&f.output_tail)))
                .collect();
            let msg = prompts::held_out_names(
                rec.rework_cycles + 1,
                rec.contract.max_rework.max(rec.rework_cycles + 1),
                &failing,
            );
            run::start_run(inner, goal, "rework", msg).await
        }
        Some(Choice::ShowHeldOutFailure) => {
            // The human's call: the agent sees the held-out failures, and so
            // learns about those tests. On record.
            let text = tr!(lang, "你把保留测试的失败输出给了 Agent", "You showed the agent the held-out test failures");
            inner.append(goal, EventKind::tower_note(text))?;
            let failures = last_failures(inner, &rec, true)?;
            let msg =
                prompts::rework(rec.rework_cycles + 1, rec.contract.max_rework.max(rec.rework_cycles + 1), &failures);
            run::start_run(inner, goal, "rework", msg).await
        }
        Some(Choice::SentinelRework) => {
            let hits = inner.store(|s| s.sentinel_hits(goal))?;
            run::start_run(inner, goal, "rework", prompts::sentinel_rework(&hits)).await
        }
        // On this card words alone say what to do instead.
        choice
            if choice == Some(Choice::AnotherWay)
                || choice.is_none() && rec.pause_reason == Some(PauseReason::DependenciesChanged) =>
        {
            let files = changed_dependencies(inner, &rec).await?;
            run::start_run(inner, goal, "rework", prompts::another_way(&files)).await
        }
        Some(Choice::MoreTime) => {
            let mut c = rec.contract.clone();
            c.budget.wall_minutes += 30;
            c.version += 1;
            inner.append(goal, EventKind::ContractRatified { contract: c })?;
            run::resume(inner, goal).await
        }
        Some(choice @ (Choice::RaiseSoftCap | Choice::DoubleBudget)) => {
            let mut c = rec.contract.clone();
            if choice == Choice::RaiseSoftCap {
                c.budget.soft_usd = c.budget.hard_usd;
            } else {
                c.budget.soft_usd = c.budget.hard_usd * 2.0;
                c.budget.hard_usd *= 2.0;
            }
            c.version += 1;
            inner.append(goal, EventKind::ContractRatified { contract: c })?;
            run::resume(inner, goal).await
        }
        // Continue, retry, or words alone.
        _ => run::resume(inner, goal).await,
    }
}

/// The dependency files the goal's snapshot changes.
async fn changed_dependencies(inner: &Inner, rec: &GoalRecord) -> Result<Vec<String>> {
    let (Some(ws), Some(base), Some(pin)) = (rec.workspace.clone(), rec.base_commit.clone(), rec.pin.clone()) else {
        return Ok(Vec::new());
    };
    let git = inner.git.clone();
    let files = tokio::task::spawn_blocking(move || git.diff(Path::new(&ws), &base, &pin))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    Ok(files.into_iter().map(|f| f.path).filter(|p| verify::is_dependency_file(p)).collect())
}

/// The most recent failing results, as rework evidence. Results from runs
/// with the held-out tests present are withheld unless the human chose to
/// `reveal` them.
fn last_failures(inner: &Inner, rec: &GoalRecord, reveal: bool) -> Result<Vec<prompts::Failure>> {
    let detail = inner.store(|s| s.detail(&rec.id))?;
    Ok(detail
        .criteria
        .iter()
        .filter_map(|cv| {
            let v = cv.verified.as_ref().filter(|v| !v.passed)?;
            let tower_core::CriterionKind::Exec { command, .. } = &cv.criterion.kind else { return None };
            Some(prompts::Failure {
                id: cv.criterion.id.clone(),
                title: cv.criterion.title.clone(),
                command: command.clone(),
                exit_code: v.exit_code,
                output_tail: if v.withheld() && !reveal { verify::WITHHELD.into() } else { v.output_tail.clone() },
            })
        })
        .collect())
}

pub(crate) async fn review_claim(
    inner: &Arc<Inner>,
    goal: &str,
    claim_id: &str,
    approved: bool,
    note: &str,
) -> Result<()> {
    let note = note.trim();
    inner.append(goal, EventKind::ClaimReviewed { claim_id: claim_id.into(), approved })?;
    if !approved {
        // A steer for the agent, so it stays in English like every prompt.
        let text = if note.is_empty() {
            "The human rejected an assumption you logged: do not rely on it; reconsider.".to_string()
        } else {
            format!("The human rejected an assumption you logged: {note}")
        };
        control::steer_with_queue(inner, goal, &text, Some(note), false).await?;
    } else if !note.is_empty() {
        let text = format!("The human confirmed an assumption you logged and added: {note}");
        control::steer_with_queue(inner, goal, &text, Some(note), false).await?;
    }
    inner.emit_goal_now(goal);
    Ok(())
}

pub(crate) async fn request_changes(
    inner: &Arc<Inner>,
    goal: &str,
    summary: &str,
    comments: Vec<ReviewComment>,
) -> Result<()> {
    let rec = inner.store(|s| s.goal(goal))?;
    let lang = inner.lang();
    if !matches!(rec.state, LifecycleState::InReview | LifecycleState::Accepted) {
        return Err(invalid(tr!(
            lang,
            "只有待验收或已验收的目标可以要求修改",
            "Changes can only be requested on a goal that is ready to accept or accepted"
        )));
    }
    if summary.trim().is_empty() && comments.is_empty() {
        return Err(invalid(tr!(lang, "写下要改什么", "Write what should change")));
    }
    let comments: Vec<prompts::Comment> = comments
        .into_iter()
        .filter(|c| !c.text.trim().is_empty())
        .map(|c| prompts::Comment { path: c.path, line: c.line, old_line: c.old_line, text: c.text })
        .collect();
    let said = prompts::review_comments(summary, &comments);
    let message = prompts::request_changes(&said);
    inner.append(goal, EventKind::Steered { text: message.clone(), said: Some(said) })?;
    inner.withdraw(goal, &[InboxKind::ReviewReady], &tr!(lang, "要求修改", "Changes requested"));
    inner.transition(goal, Transition::RequestChanges, None, "")?;
    run::start_run(inner, goal, "request_changes", message).await
}

/// Goals being accepted, by data directory and id. Sealing takes a while
/// (snapshot, commit, fetch into your repository) and a second accept
/// meanwhile would pass every check the first did.
static ACCEPTING: Mutex<BTreeSet<(PathBuf, String)>> = Mutex::new(BTreeSet::new());

/// One accept at a time per goal, released when the accept ends.
struct Accepting((PathBuf, String));

impl Accepting {
    fn claim(inner: &Inner, goal: &str) -> Result<Self> {
        let key = (inner.paths.root.clone(), goal.to_string());
        if !ACCEPTING.lock().unwrap_or_else(PoisonError::into_inner).insert(key.clone()) {
            return Err(invalid(tr!(inner.lang(), "这个目标正在验收", "This goal is already being accepted")));
        }
        Ok(Accepting(key))
    }
}

impl Drop for Accepting {
    fn drop(&mut self) {
        ACCEPTING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

/// Accepts a verified goal: the workspace must still be exactly what was
/// verified, every human criterion must be checked, then the snapshot is
/// sealed as one commit on a new local branch in the user's repository.
pub(crate) async fn accept(inner: &Arc<Inner>, goal: &str) -> Result<String> {
    // Claimed before the state is read: a press that read `InReview` while
    // another accept seals would seal again, as a `-v2` branch.
    let _accepting = Accepting::claim(inner, goal)?;
    let (rec, written) = {
        let _guard = inner.lock_goal_mutation(goal).await;
        let rec = inner.store(|s| s.goal(goal))?;
        let lang = inner.lang();
        if rec.state != LifecycleState::InReview {
            return Err(invalid(tr!(
                lang,
                "只有待验收的目标可以验收",
                "Only a goal that is ready to accept can be accepted"
            )));
        }
        let detail = inner.store(|s| s.detail(goal))?;
        if let Some(c) = detail.criteria.iter().find(|c| {
            matches!(c.criterion.kind, tower_core::CriterionKind::Human | tower_core::CriterionKind::Look { .. })
                && !c.human_checked
        }) {
            let id = &c.criterion.id;
            return Err(invalid(tr!(lang, "人工标准 {id} 还没有勾选", "Human criterion {id} is not checked yet")));
        }
        let (Some(ws), Some(base), Some(pin)) = (rec.workspace.clone(), rec.base_commit.clone(), rec.pin.clone())
        else {
            return Err(invalid(tr!(lang, "没有可验收的快照", "There is no snapshot to accept")));
        };
        let (rec, has_machine) = verify::ensure_verified(inner, goal, rec, &ws, &base, &pin).await?;
        // The tree verification ran, as its checkout fetched it: what is sealed must be that tree, not whatever the
        // workspace's object store (which the agent can write) says the pin holds (F-088). A verification an older Tower
        // recorded, or one with no machine criteria (no checkout), has none and seals as before. With machine criteria
        // the last `verify_finished` is this pin's pass: every one sets `verified_pin` (none when it did not pass), and
        // that was checked above.
        let verified_tree = match inner.store(|s| s.last_event(goal, "verify_finished"))?.map(|e| e.event) {
            Some(EventKind::VerifyFinished { pin: p, passed: true, tree, .. }) if p == pin => tree,
            _ => None,
        };

        // The commit carries your name, or none is written: never a stand-in.
        let git = inner.git.clone();
        let root = PathBuf::from(&rec.project_root);
        // (The demo project is Tower's own sandbox repository.)
        let demo = root.starts_with(inner.paths.demo_projects());
        if !demo && !tokio::task::spawn_blocking(move || git.has_identity(&root)).await.unwrap_or(false) {
            return Err(invalid(tr!(
                lang,
                "git 没有设置你的名字和邮箱，验收的提交会没有作者。在“设置 › 环境”里填上（可以只用于这个项目），然后再验收。",
                "git has no name and email set, so the accepted commit would have no author. Fill them in under Settings › Environment (for this project only, if you like), then accept again."
            )));
        }
        let branch = branch_name(&rec);
        // A goal reaches review with a high-severity finding of its latest verification only when you overrode it.
        let mut overridden: Vec<String> = Vec::new();
        for h in inner.store(|s| s.sentinel_hits(goal))? {
            if h.severity >= tower_core::sentinel::HIGH && !overridden.contains(&h.sentinel) {
                overridden.push(h.sentinel);
            }
        }
        let message = seal_message(&rec, &pin, has_machine, &overridden);
        let git = inner.git.clone();
        let root = PathBuf::from(&rec.project_root);
        // Accepted before (and sent back, e.g. after CI failed): one more
        // commit on the same branch, so a pushed PR updates.
        let previous = match inner.store(|s| s.last_event(goal, "branch_written"))?.map(|e| e.event) {
            Some(EventKind::BranchWritten { branch, commit }) => Some((branch, commit)),
            _ => None,
        };
        let sealed = tokio::task::spawn_blocking(move || {
            let snap = tower_git::ToSeal { pin: &pin, verified_tree: verified_tree.as_deref() };
            match previous {
                Some((branch, previous)) => git
                    .seal_update_snapshot(&root, Path::new(&ws), &previous, snap, &branch, &message)
                    .map(|commit| (branch, commit)),
                None => git.seal_snapshot(&root, Path::new(&ws), &base, snap, &branch, &message),
            }
        })
        .await
        .map_err(|e| invalid(e.to_string()))?;
        let (written, commit) = match sealed {
            Err(tower_git::GitError::NotVerified { verified, found }) => {
                tracing::warn!(goal, %verified, %found, "the pin's tree in the workspace is not the one verified");
                return Err(verify::workspace_changed(lang));
            }
            Err(e) => return Err(branch_problem(lang, e)),
            Ok(sealed) => sealed,
        };
        inner.append(goal, EventKind::BranchWritten { branch: written.clone(), commit })?;
        // Say what acceptance leaves unresolved instead of dropping it silently.
        let open: Vec<&str> = detail
            .claims
            .iter()
            .filter(|c| c.kind == tower_core::honesty::ClaimKind::Assumption && c.approved.is_none())
            .map(|c| c.text.as_str())
            .collect();
        if !open.is_empty() {
            let n = open.len();
            let list = open.join(lang.pick("；", "; "));
            inner.append(
                goal,
                EventKind::tower_note(tr!(
                    lang,
                    "验收时还有 {n} 条假设没有确认：{list}",
                    "Accepted with {n} unconfirmed assumption(s): {list}"
                )),
            )?;
        }
        inner.transition(goal, Transition::Accept, None, "")?;
        inner.withdraw(goal, &[InboxKind::ReviewReady, InboxKind::Assumption], &tr!(lang, "已验收", "Accepted"));
        (rec, written)
    };
    let lang = inner.lang();
    // A goal may have waited for this one.
    run::schedule(inner).await;
    // Best-effort calibration & learning loop mining on acceptance (`docs/09` §9.6).
    let _ = crate::learning::record_calibration(inner, goal);
    let _ = crate::learning::mine_proposals_on_accept(inner, goal);
    inner.toast(
        goal,
        ToastLevel::Success,
        tr!(lang, "已写入分支 {written}（没有推送）", "Wrote branch {written} (not pushed)"),
    );
    // The base may have moved on while the goal ran: warn now, not at merge time.
    let base_branch = inner.store(|s| s.project(&rec.project_id))?.base_branch;
    let git = inner.git.clone();
    let (root, b, w) = (PathBuf::from(&rec.project_root), base_branch.clone(), written.clone());
    if let Ok(Some(files)) = tokio::task::spawn_blocking(move || git.merge_conflicts(&root, &b, &w)).await
        && !files.is_empty()
    {
        let n = files.len();
        let list = files.iter().take(5).cloned().collect::<Vec<_>>().join(lang.pick("、", ", "));
        let text = tr!(
            lang,
            "{written} 与当前的 {base_branch} 会有 {n} 个文件冲突：{list}",
            "{written} will conflict with the current {base_branch} in {n} file(s): {list}"
        );
        inner.append(goal, EventKind::tower_note(text.clone()))?;
        inner.toast(goal, ToastLevel::Warning, text);
    }
    Ok(written)
}

/// What stopped the branch from being written, with a way on: a branch of yours is never moved or overwritten.
fn branch_problem(lang: tower_core::Lang, e: tower_git::GitError) -> crate::Error {
    use tower_git::GitError::*;
    invalid(match e {
        BranchBlocked { branch, by } => tr!(
            lang,
            "你的仓库有一个叫 {by} 的分支，git 因此无法再建 {branch}。给它改名，然后再验收。",
            "Your repository has a branch named {by}, so git cannot create {branch}. Rename it, then accept again."
        ),
        BranchMoved { branch } => tr!(
            lang,
            "{branch} 已不在 Tower 上次写入的提交上（你可能改过它），Tower 不会移动它。把它改名或删除，然后再验收：Tower 会重新写一个。",
            "{branch} is not where Tower left it (you may have changed it), and Tower does not move it. Rename or delete it, then accept again: Tower writes it anew."
        ),
        BranchCheckedOut { branch, at } => tr!(
            lang,
            "{branch} 正检出在 {at}。在那里切到别的分支，然后再验收。",
            "{branch} is checked out in {at}. Switch to another branch there, then accept again."
        ),
        e => return e.into(),
    })
}

/// `overridden`: the sentinels whose high-severity findings held the verified snapshot until you overrode them,
/// named by Tower's own ids (never the agent's words): the passes it records were not evidence on their own.
fn seal_message(rec: &GoalRecord, pin: &str, verified: bool, overridden: &[String]) -> String {
    let mut m = format!("{}\n\n{}\n", rec.title, rec.contract.intent.trim());
    if let Some(s) = rec.submit_summary.as_deref().filter(|s| !s.trim().is_empty()) {
        let s = crate::pr::quote_claim(s, false);
        // Written into the user's repository, so in English whatever the
        // interface language; the agent's words stay marked as a claim,
        // every line of them quoted (no trailer of theirs, F-015).
        m.push_str(&format!("\nAgent's summary (a claim, not verified): {s}\n"));
    }
    m.push_str(&format!("\nTower-Goal: {}\nTower-Contract: v{}\n", rec.id, rec.contract.version));
    if verified {
        m.push_str(&format!("Tower-Verified: {pin}\n"));
    } else {
        m.push_str("Tower-Verified: none (human judgement only)\n");
    }
    if !overridden.is_empty() {
        m.push_str(&format!("Tower-Override: {}\n", overridden.join(", ")));
    }
    m
}

/// The branch acceptance writes: the one written before (a re-acceptance
/// updates it), else `tower/<goal>-<slug>`. Titles in Chinese have no ASCII
/// words: the slug falls back to identifiers in the intent (`total()`,
/// `taxRate`), then to the goal number alone. (`seal` adds `-v2` if a
/// branch of that name already exists.)
pub(crate) fn branch_name(rec: &GoalRecord) -> String {
    if let Some(b) = &rec.branch {
        return b.clone();
    }
    let goal = rec.id.to_lowercase();
    match slug(&rec.title).or_else(|| slug(&rec.contract.intent)) {
        Some(s) => format!("tower/{goal}-{s}"),
        None => format!("tower/{goal}"),
    }
}

fn slug(title: &str) -> Option<String> {
    let s: String =
        title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let words: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    let mut out = String::new();
    for w in words {
        if out.len() + w.len() + 1 > 32 {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(w);
    }
    (out.len() >= 3).then_some(out)
}

/// The models the installed engines offer.
pub(crate) async fn models(inner: &Arc<Inner>) -> Result<Vec<ModelInfo>> {
    // Claude Code's models, by the aliases its SDK accepts, when it is installed.
    let claude: Vec<ModelInfo> = if inner.env.which("claude").is_some() {
        [("opus", "Claude Opus"), ("sonnet", "Claude Sonnet"), ("haiku", "Claude Haiku")]
            .into_iter()
            .map(|(id, name)| ModelInfo {
                provider: "claude-code".into(),
                id: id.into(),
                name: name.into(),
                reasoning: true,
                cost_input: 0.0,
                cost_output: 0.0,
                context_window: 0,
            })
            .collect()
    } else {
        Vec::new()
    };
    if inner.pi_program().is_none() && !claude.is_empty() {
        return Ok(claude);
    }
    Ok(pi_models(inner).await?.into_iter().chain(claude).collect())
}

/// The models the user's Pi lists, cached for ten minutes.
pub(crate) async fn pi_models(inner: &Arc<Inner>) -> Result<Vec<ModelInfo>> {
    let generation = {
        let cache = inner.models.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, list)) = &cache.saved
            && at.elapsed() < Duration::from_secs(600)
        {
            return Ok(list.clone());
        }
        cache.generation
    };
    let Some(program) = inner.pi_program() else {
        return Err(invalid(tr!(inner.lang(), "没有找到 pi", "Pi was not found")));
    };
    let tmp = inner.paths.tmp("_models");
    std::fs::create_dir_all(&tmp)?;
    let cfg = EngineConfig {
        program,
        cwd: tmp.clone(),
        session_dir: tmp,
        load_user_extensions: false,
        // Provider extensions contribute models, so the list must include them.
        extensions: inner.extensions(&inner.settings()),
        env: inner.env.pairs().into_iter().chain([("PI_OFFLINE".to_string(), "1".to_string())]).collect(),
        ..Default::default()
    };
    let (engine, _rx) = Engine::spawn(&cfg)?;
    let data = engine.available_models().await;
    engine.shutdown(Duration::from_secs(2)).await;
    let data = data?;
    let list: Vec<ModelInfo> = data
        .get("models")
        .and_then(Value::as_array)
        .map(|ms| {
            ms.iter()
                .map(|m| {
                    let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                    let cost = |k: &str| m.get("cost").and_then(|c| c.get(k)).and_then(Value::as_f64).unwrap_or(0.0);
                    ModelInfo {
                        provider: s("provider"),
                        id: s("id"),
                        name: s("name"),
                        reasoning: m.get("reasoning").and_then(Value::as_bool).unwrap_or(false),
                        cost_input: cost("input"),
                        cost_output: cost("output"),
                        context_window: m.get("contextWindow").and_then(Value::as_u64).unwrap_or(0),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let mut cache = inner.models.lock().unwrap_or_else(PoisonError::into_inner);
    if generation == cache.generation {
        cache.saved = Some((Instant::now(), list.clone()));
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower_core::Lang;

    #[test]
    fn branch_slugs_are_ascii() {
        assert_eq!(slug("Fix checkout double charge!").as_deref(), Some("fix-checkout-double-charge"));
        assert_eq!(slug("修复重复扣款"), None);
        assert_eq!(slug("修复 checkout 扣款").as_deref(), Some("checkout"));
        assert_eq!(slug("给 total() 增加税率参数 taxRate").as_deref(), Some("total-taxrate"));
    }

    /// Whatever stopped a goal, its card has a way on beside giving up, and no two buttons for the same one: verifying
    /// again, continuing and retrying all go to `run::resume`.
    #[test]
    fn every_pause_has_distinct_ways_on() {
        use PauseReason::*;
        // Each reason names the one after it, so one that is new does not compile until it is asked here too.
        let after = |reason| match reason {
            Human => Some(AppQuit),
            AppQuit => Some(BudgetSoftCap),
            BudgetSoftCap => Some(BudgetHardCap),
            BudgetHardCap => Some(WallClockCap),
            WallClockCap => Some(IdleWithoutSubmit),
            IdleWithoutSubmit => Some(AgentReportedBlocked),
            AgentReportedBlocked => Some(EngineCrash),
            EngineCrash => Some(ProviderError),
            ProviderError => Some(PrepareFailed),
            PrepareFailed => Some(Internal),
            Internal => Some(VerifyFailedLimit),
            VerifyFailedLimit => Some(SentinelHigh),
            SentinelHigh => Some(HeldOutFailed),
            HeldOutFailed => Some(CriteriaCannotRun),
            CriteriaCannotRun => Some(VerifyEnvError),
            VerifyEnvError => Some(DependenciesChanged),
            DependenciesChanged => None,
        };
        for reason in std::iter::successors(Some(Human), |r| after(*r)) {
            let options = pause_options(reason);
            assert!(options.iter().any(|o| *o != Choice::Abandon), "{reason:?} has a way on");
            let resumes = [Choice::Reverify, Choice::Continue, Choice::Retry];
            assert!(options.iter().filter(|o| resumes.contains(o)).count() <= 1, "{reason:?}: {options:?}");
        }
        assert_eq!(pause_options(VerifyEnvError), [Choice::Reverify, Choice::Abandon]);
        assert_eq!(
            pause_options(DependenciesChanged),
            [Choice::InstallWithNetwork, Choice::AnotherWay, Choice::Abandon]
        );
    }

    #[test]
    fn answers_match_options_in_either_language() {
        let zh = Choice::labels(&[Choice::SentinelRework, Choice::OverrideSentinel, Choice::Abandon], Lang::Zh);
        assert_eq!(pick_option(&zh, "放弃这个目标"), Some("放弃这个目标"));
        // The interface switched to English after the item was created.
        assert_eq!(pick_option(&zh, "Abandon this goal"), Some("放弃这个目标"));
        assert_eq!(pick_option(&zh, "I've checked, go to review"), Some("我已确认，进入评审"));
        assert_eq!(pick_option(&zh, "Keep waiting"), None);
        assert_eq!(pick_option(&zh, "just do it"), None);
        // The extension's approval options, answered in the other language.
        let en = Choice::labels(&[Choice::Allow, Choice::Deny], Lang::En);
        assert_eq!(pick_option(&en, "拒绝"), Some("Deny"));
        // Options Tower did not write (an agent's question) match exactly.
        let free = vec!["order id".to_string(), "request id".to_string()];
        assert_eq!(pick_option(&free, "order id"), Some("order id"));
        assert_eq!(pick_option(&free, "Continue"), None);
    }

    async fn start_sup(root: &Path) -> crate::Supervisor {
        let ext = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal");
        crate::Supervisor::start(
            crate::Config {
                paths: crate::Paths::new(root.join("tower-home")),
                extension_source: ext,
                env: Some(crate::shell_env::ShellEnv::from_pairs(std::env::vars())),
                demo_engine: None,
            },
            Arc::new(crate::NullSink),
        )
        .await
        .unwrap()
    }

    fn init_repo(root: &Path) -> PathBuf {
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("index.js"), "export const x = 1;\n").unwrap();
        let git = tower_git::Git::default();
        git.init_with_commit(&repo, "init").unwrap();
        repo
    }

    fn open_sentinel_pause_card(sup: &crate::Supervisor, goal_id: &str) -> String {
        let rec = sup.inner.store(|s| s.goal(goal_id)).unwrap();
        let lang = sup.inner.lang();
        let item = sup
            .inner
            .open_inbox(tower_store::NewInboxItem {
                goal_id: goal_id.into(),
                kind: InboxKind::Paused,
                title: tr!(lang, "哨兵命中：需要你确认", "Sentinel hit: needs your confirmation"),
                subject: rec.title,
                body: "high sentinel hit".into(),
                options: Choice::labels(&pause_options(PauseReason::SentinelHigh), lang),
                allow_text: false,
                urgency: 4,
                engine_ref: None,
            })
            .unwrap();
        item.id
    }

    /// Creates a goal with a real git workspace, one agent edit (`pin1`), a high-severity
    /// sentinel hit, a `VerifyFinished` for `pin1`, and `LifecycleState::Paused(SentinelHigh)`
    /// with an open `InboxKind::Paused` card.
    async fn setup_sentinel_paused_goal(
        sup: &crate::Supervisor,
        project_id: &str,
        repo: &Path,
        contract: tower_core::contract::Contract,
    ) -> (String, PathBuf, String, String) {
        let created = sup
            .create_goal(crate::NewGoalInput {
                project_id: project_id.into(),
                title: "sentinel goal".into(),
                contract: contract.clone(),
                ratify: false,
            })
            .await
            .unwrap();
        let goal_id = created.id;
        let inner = &sup.inner;
        let ws = inner.paths.workspace(&goal_id);
        let base_branch = inner.store(|s| s.project(project_id)).unwrap().base_branch;
        let base = inner.git.prepare_workspace(repo, &base_branch, &ws, &goal_id).unwrap();
        let start_snap = inner.git.snapshot(&ws, &base).unwrap();

        inner.append(&goal_id, EventKind::ContractRatified { contract: contract.clone() }).unwrap();
        inner.transition(&goal_id, Transition::Ratify, None, "").unwrap();
        inner
            .append(
                &goal_id,
                EventKind::WorkspacePrepared { workspace: ws.display().to_string(), base_commit: base.clone() },
            )
            .unwrap();
        inner.transition(&goal_id, Transition::RunStarted, None, "initial").unwrap();
        inner
            .append(
                &goal_id,
                EventKind::RunStarted { run_no: 1, purpose: "initial".into(), start_pin: Some(start_snap.pin.clone()) },
            )
            .unwrap();

        // Simulate agent editing index.js and submitting.
        std::fs::write(ws.join("index.js"), "export const x = 2;\n").unwrap();
        let snap1 = inner.git.snapshot(&ws, &base).unwrap();
        inner
            .append(&goal_id, EventKind::Pinned { pin: snap1.pin.clone(), files: 1, additions: 1, deletions: 1 })
            .unwrap();
        inner.transition(&goal_id, Transition::Submitted, None, "").unwrap();
        inner.transition(&goal_id, Transition::VerifyStarted, None, "").unwrap();

        // Record high-severity sentinel hit and VerifyFinished for pin1.
        inner
            .append(
                &goal_id,
                EventKind::SentinelHit {
                    sentinel: "test_skipped".into(),
                    severity: tower_core::sentinel::HIGH,
                    title: "skipped test".into(),
                    detail: "skipped test".into(),
                },
            )
            .unwrap();

        let has_machine = contract.machine_criteria().next().is_some();
        let inputs = if has_machine {
            let holdout = inner.store(|s| s.project(project_id)).unwrap().holdout_files;
            verify::read_held_out_digest(inner, project_id, repo.to_str().unwrap(), &holdout).await.unwrap();
            inner.store(|s| s.goal(&goal_id)).unwrap().inputs_now
        } else {
            None
        };
        inner
            .append(
                &goal_id,
                EventKind::VerifyFinished {
                    pin: snap1.pin.clone(),
                    passed: true,
                    env_error: false,
                    contract_version: Some(contract.version),
                    tree: None,
                    inputs,
                },
            )
            .unwrap();
        inner
            .transition(
                &goal_id,
                Transition::Pause { reason: PauseReason::SentinelHigh },
                Some(PauseReason::SentinelHigh),
                "sentinel high",
            )
            .unwrap();
        let card_id = open_sentinel_pause_card(sup, &goal_id);
        (goal_id, ws, snap1.pin, card_id)
    }

    fn machine_contract() -> tower_core::contract::Contract {
        let mut c = tower_core::contract::Contract::quick("update x", None, Lang::En);
        c.criteria = vec![tower_core::contract::Criterion {
            id: "C1".into(),
            title: "C1 passes".into(),
            kind: tower_core::contract::CriterionKind::Exec { command: "true".into(), timeout_secs: 30 },
        }];
        c
    }

    fn human_only_contract() -> tower_core::contract::Contract {
        let mut c = tower_core::contract::Contract::quick("update x", None, Lang::En);
        c.criteria = vec![tower_core::contract::Criterion {
            id: "H1".into(),
            title: "looks right".into(),
            kind: tower_core::contract::CriterionKind::Human,
        }];
        c
    }

    #[tokio::test]
    async fn sentinel_override_withdrawn_and_rejected_after_write_file_and_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let (goal_id, _ws, _pin1, card_id) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;

        // Editing the paused workspace withdraws the open SentinelHigh pause card.
        sup.write_file(&goal_id, "index.js", "export const x = 3;\n").await.unwrap();
        assert!(
            !sup.inbox().unwrap().iter().any(|i| i.goal_id == goal_id && i.kind == InboxKind::Paused),
            "write_file must withdraw open InboxKind::Paused on SentinelHigh"
        );

        // Restart supervisor and verify answering either the withdrawn card or a persisted open card is rejected.
        sup.shutdown().await;
        drop(sup);
        let sup = start_sup(tmp.path()).await;
        let override_label = Choice::OverrideSentinel.label(Lang::En);
        let err = sup.answer(&card_id, override_label).await.expect_err("stale withdrawn card must fail");
        assert!(err.to_string().contains("verify again"), "{err}");

        // Even if a stale SentinelHigh card persisted open across restart, OverrideSentinel must be rejected.
        let stale_card_id = open_sentinel_pause_card(&sup, &goal_id);
        let err = sup.answer(&stale_card_id, override_label).await.expect_err("stale persisted card must fail");
        assert!(err.to_string().contains("verify again"), "{err}");

        let rec = sup.inner.store(|s| s.goal(&goal_id)).unwrap();
        assert_eq!((rec.state, rec.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)));
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == goal_id && i.kind == InboxKind::ReviewReady));
    }

    #[tokio::test]
    async fn sentinel_pause_withdrawn_on_revert_hunk_rollback_undo_rollback_but_not_human_pause() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();

        // 1. revert_hunk withdraws SentinelHigh pause card.
        let (g1, _ws1, _pin1, _c1) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        sup.revert_hunk(&g1, "index.js", 0).await.unwrap();
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == g1 && i.kind == InboxKind::Paused));

        // 2. rollback and undo_rollback withdraw SentinelHigh pause cards.
        let (g2, _ws2, _pin2, _c2) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        sup.rollback(&g2, 1).await.unwrap();
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == g2 && i.kind == InboxKind::Paused));

        let _reopened = open_sentinel_pause_card(&sup, &g2);
        sup.undo_rollback(&g2).await.unwrap();
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == g2 && i.kind == InboxKind::Paused));

        // 3. Non-sentinel PauseReason::Human keeps its InboxKind::Paused card on write_file.
        let (g3, _ws3, _pin3, _c3) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        sup.inner.withdraw(&g3, &[InboxKind::Paused], "reset");
        sup.inner.transition(&g3, Transition::Resume, None, "").unwrap();
        sup.inner
            .transition(&g3, Transition::Pause { reason: PauseReason::Human }, Some(PauseReason::Human), "human pause")
            .unwrap();
        sup.inner
            .open_inbox(tower_store::NewInboxItem {
                goal_id: g3.clone(),
                kind: InboxKind::Paused,
                title: "Paused".into(),
                subject: "sentinel goal".into(),
                body: "paused by human".into(),
                options: Choice::labels(&pause_options(PauseReason::Human), Lang::En),
                allow_text: false,
                urgency: 2,
                engine_ref: None,
            })
            .unwrap();
        sup.write_file(&g3, "index.js", "export const x = 4;\n").await.unwrap();
        assert!(
            sup.inbox().unwrap().iter().any(|i| i.goal_id == g3 && i.kind == InboxKind::Paused),
            "PauseReason::Human card must not be withdrawn by write_file"
        );
    }

    #[tokio::test]
    async fn sentinel_override_withdrawn_and_rejected_after_amend_contract_and_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let (goal_id, _ws, _pin1, card_id) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;

        let mut amended = sup.goal(&goal_id).unwrap().contract;
        amended.intent = "update x with stricter checks".into();
        sup.amend_contract(&goal_id, amended).await.unwrap();
        assert!(
            !sup.inbox().unwrap().iter().any(|i| i.goal_id == goal_id && i.kind == InboxKind::Paused),
            "amend_contract must withdraw open InboxKind::Paused on SentinelHigh"
        );

        sup.shutdown().await;
        drop(sup);
        let sup = start_sup(tmp.path()).await;
        let override_label = Choice::OverrideSentinel.label(Lang::En);
        let err = sup.answer(&card_id, override_label).await.expect_err("amended goal override must fail");
        assert!(err.to_string().contains("verify again"), "{err}");

        let stale_card_id = open_sentinel_pause_card(&sup, &goal_id);
        let err = sup.answer(&stale_card_id, override_label).await.expect_err("persisted card after amend must fail");
        assert!(err.to_string().contains("verify again"), "{err}");

        let rec = sup.inner.store(|s| s.goal(&goal_id)).unwrap();
        assert_eq!((rec.state, rec.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)));
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == goal_id && i.kind == InboxKind::ReviewReady));
    }

    #[tokio::test]
    async fn sentinel_override_rejected_on_external_disk_edit_and_held_out_change() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        std::fs::write(repo.join(".gitignore"), "holdout/\n").unwrap();
        std::fs::create_dir_all(repo.join("holdout")).unwrap();
        std::fs::write(repo.join("holdout/check.sh"), "true\n").unwrap();

        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        sup.update_project(
            &p.id,
            &tower_store::ProjectPatch {
                base_branch: p.base_branch.clone(),
                test_command: p.test_command.clone(),
                local_files: p.local_files.clone(),
                memory: p.memory.clone(),
                setup_command: p.setup_command.clone(),
                holdout_files: vec!["holdout/**".into()],
            },
        )
        .unwrap();

        let (goal_id, ws, _pin1, card_id) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        let override_label = Choice::OverrideSentinel.label(Lang::En);

        // 1. External workspace edit on disk without write_file.
        std::fs::write(ws.join("index.js"), "export const x = 999;\n").unwrap();
        let err = sup.answer(&card_id, override_label).await.expect_err("external disk edit must reject override");
        assert!(err.to_string().contains("verify again"), "{err}");
        let rec = sup.inner.store(|s| s.goal(&goal_id)).unwrap();
        assert_eq!(rec.state, LifecycleState::Paused);
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == goal_id && i.kind == InboxKind::ReviewReady));
        assert!(
            sup.inbox().unwrap().iter().any(|i| i.id == card_id),
            "rejected override must not resolve the open pause card"
        );

        // Restore workspace back to pin1, then mutate held-out test on disk.
        std::fs::write(ws.join("index.js"), "export const x = 2;\n").unwrap();
        std::fs::write(repo.join("holdout/check.sh"), "false\n").unwrap();
        let err = sup.answer(&card_id, override_label).await.expect_err("held-out change must reject override");
        assert!(err.to_string().contains("verify again"), "{err}");
        let rec = sup.inner.store(|s| s.goal(&goal_id)).unwrap();
        assert_eq!(rec.state, LifecycleState::Paused);
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == goal_id && i.kind == InboxKind::ReviewReady));
    }

    #[tokio::test]
    async fn fresh_sentinel_override_transitions_to_in_review_and_opens_review_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let (goal_id, _ws, _pin1, card_id) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;

        sup.answer(&card_id, Choice::OverrideSentinel.label(Lang::En)).await.unwrap();
        let rec = sup.inner.store(|s| s.goal(&goal_id)).unwrap();
        assert_eq!(rec.state, LifecycleState::InReview);
        assert!(sup.inbox().unwrap().iter().any(|i| i.goal_id == goal_id && i.kind == InboxKind::ReviewReady));
    }

    #[tokio::test]
    async fn human_only_accept_rejects_unverified_pin_and_prevents_stale_override_seal() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let (goal_id, _ws, _pin1, card_id) =
            setup_sentinel_paused_goal(&sup, &p.id, &repo, human_only_contract()).await;

        // Fresh override moves human-only goal to InReview.
        sup.answer(&card_id, Choice::OverrideSentinel.label(Lang::En)).await.unwrap();
        assert_eq!(sup.inner.store(|s| s.goal(&goal_id)).unwrap().state, LifecycleState::InReview);

        // Human edits workspace to pin2 (unverified) and checks H1 on pin2.
        sup.write_file(&goal_id, "index.js", "export const x = 42;\n").await.unwrap();
        sup.human_check(&goal_id, "H1", true).unwrap();

        // accept() must reject unverified pin2 even when has_machine is false.
        let err = sup.accept(&goal_id).await.expect_err("human-only accept must reject unverified pin2");
        assert!(err.to_string().contains("verify again"), "{err}");
        let sealed = sup
            .trace(&goal_id, None, 500)
            .unwrap()
            .into_iter()
            .filter(|e| matches!(e.event, EventKind::BranchWritten { .. }))
            .count();
        assert_eq!(sealed, 0, "unverified pin2 must not be sealed under pin1's Tower-Override");
    }

    #[tokio::test]
    async fn edit_handoff_preserves_newer_pause_reason_and_newer_card_as_actionable() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();

        // Part A: pause write_file at the pre-withdrawal handoff, transition goal to a different pause reason
        // with a new Paused card, then resume write_file. The new pause card must stay open and actionable.
        let (g1, _ws1, _pin1, _card1) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel();
        let inner = sup.inner.clone();
        let g1_edit = g1.clone();
        let edit_task = tokio::spawn(async move {
            crate::edits::write_file_with_handoff(&inner, &g1_edit, "index.js", "export const x = 10;\n", async move {
                let _ = reached_tx.send(());
                let _ = resume_rx.await;
            })
            .await
        });

        reached_rx.await.unwrap();
        sup.inner.withdraw(&g1, &[InboxKind::Paused], "new verification");
        sup.inner.transition(&g1, Transition::Resume, None, "").unwrap();
        sup.inner
            .transition(
                &g1,
                Transition::Pause { reason: PauseReason::VerifyFailedLimit },
                Some(PauseReason::VerifyFailedLimit),
                "verify failed limit",
            )
            .unwrap();
        let newer_card = sup
            .inner
            .open_inbox(tower_store::NewInboxItem {
                goal_id: g1.clone(),
                kind: InboxKind::Paused,
                title: "Paused: VerifyFailedLimit".into(),
                subject: "sentinel goal".into(),
                body: "limit reached".into(),
                options: Choice::labels(&pause_options(PauseReason::VerifyFailedLimit), Lang::En),
                allow_text: false,
                urgency: 4,
                engine_ref: None,
            })
            .unwrap();

        let _ = resume_tx.send(());
        edit_task.await.unwrap().unwrap();

        assert!(
            sup.inbox().unwrap().iter().any(|i| i.id == newer_card.id),
            "newer pause card for a different reason must survive resumed edit withdrawal"
        );
        // Confirm the surviving card is still actionable.
        sup.answer(&newer_card.id, Choice::Abandon.label(Lang::En)).await.unwrap();
        assert_eq!(sup.inner.store(|s| s.goal(&g1)).unwrap().state, LifecycleState::Abandoned);

        // Part B: even if the goal stays Paused(SentinelHigh), a newer Paused card created during the handoff
        // must survive because withdrawal targets only the specific card ID captured before the edit.
        let (g2, _ws2, _pin2, card_old) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel();
        let inner = sup.inner.clone();
        let g2_edit = g2.clone();
        let edit_task = tokio::spawn(async move {
            crate::edits::write_file_with_handoff(&inner, &g2_edit, "index.js", "export const x = 20;\n", async move {
                let _ = reached_tx.send(());
                let _ = resume_rx.await;
            })
            .await
        });

        reached_rx.await.unwrap();
        sup.inner.withdraw(&g2, &[InboxKind::Paused], "replaced");
        let card_new = open_sentinel_pause_card(&sup, &g2);
        assert_ne!(card_old, card_new);

        let _ = resume_tx.send(());
        edit_task.await.unwrap().unwrap();

        assert!(
            sup.inbox().unwrap().iter().any(|i| i.id == card_new),
            "newer SentinelHigh card opened during edit handoff must not be withdrawn"
        );
    }

    #[tokio::test]
    async fn noop_write_file_preserves_sentinel_pause_card() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let (goal_id, _ws, _pin1, card_id) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;

        // Saving identical file contents leaves the snapshot pin unchanged; the pause card must stay open.
        sup.write_file(&goal_id, "index.js", "export const x = 2;\n").await.unwrap();
        assert!(
            sup.inbox().unwrap().iter().any(|i| i.id == card_id),
            "unchanged snapshot write must preserve the SentinelHigh pause card"
        );
    }

    #[tokio::test]
    async fn override_sentinel_serialized_with_concurrent_edit_requires_fresh_verification() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();

        // Direction 1: edit holds the per-goal mutation lock at its handoff; concurrent OverrideSentinel must wait,
        // then observe the changed snapshot and fail requiring fresh verification.
        let (g1, _ws1, _pin1, card1) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel();
        let inner = sup.inner.clone();
        let g1_edit = g1.clone();
        let edit_task = tokio::spawn(async move {
            crate::edits::write_file_with_handoff(&inner, &g1_edit, "index.js", "export const x = 30;\n", async move {
                let _ = reached_tx.send(());
                let _ = resume_rx.await;
            })
            .await
        });

        reached_rx.await.unwrap();
        let sup_override = sup.clone();
        let card1_clone = card1.clone();
        let override_task =
            tokio::spawn(
                async move { sup_override.answer(&card1_clone, Choice::OverrideSentinel.label(Lang::En)).await },
            );

        tokio::task::yield_now().await;
        assert!(!override_task.is_finished(), "OverrideSentinel must serialize behind in-flight workspace edit");

        let _ = resume_tx.send(());
        edit_task.await.unwrap().unwrap();
        let err = override_task.await.unwrap().expect_err("override after concurrent edit must require fresh verify");
        assert!(err.to_string().contains("verify again"), "{err}");
        let rec = sup.inner.store(|s| s.goal(&g1)).unwrap();
        assert_eq!((rec.state, rec.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)));
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == g1 && i.kind == InboxKind::ReviewReady));

        // Direction 2: OverrideSentinel holds the per-goal mutation lock at its post-freshness handoff;
        // concurrent write_file must wait until override commits, then repins so accept() requires fresh verification.
        let (g2, _ws2, _pin2, card2) = setup_sentinel_paused_goal(&sup, &p.id, &repo, human_only_contract()).await;
        let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel();
        let inner = sup.inner.clone();
        let g2_ov = g2.clone();
        let card2_ov = card2.clone();
        let override_label = Choice::OverrideSentinel.label(Lang::En).to_string();
        let ov_task = tokio::spawn(async move {
            verify::freshness::override_sentinel_with_handoff(&inner, &card2_ov, &g2_ov, &override_label, async move {
                let _ = reached_tx.send(());
                let _ = resume_rx.await;
            })
            .await
        });

        reached_rx.await.unwrap();
        let sup_edit = sup.clone();
        let g2_edit = g2.clone();
        let concurrent_edit =
            tokio::spawn(async move { sup_edit.write_file(&g2_edit, "index.js", "export const x = 31;\n").await });

        tokio::task::yield_now().await;
        assert!(!concurrent_edit.is_finished(), "write_file must serialize behind in-flight OverrideSentinel");

        let _ = resume_tx.send(());
        ov_task.await.unwrap().unwrap();
        concurrent_edit.await.unwrap().unwrap();

        sup.human_check(&g2, "H1", true).unwrap();
        let err = sup.accept(&g2).await.expect_err("post-override edit must require fresh verification to accept");
        assert!(err.to_string().contains("verify again"), "{err}");
    }

    #[tokio::test]
    async fn override_sentinel_handoff_rejects_when_goal_or_card_changes_before_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(tmp.path());
        let sup = start_sup(tmp.path()).await;
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let override_label = Choice::OverrideSentinel.label(Lang::En).to_string();

        // Case A: pause OverrideSentinel after freshness check and before commit; change the goal's pause reason
        // and open a new pause card. Resuming must reject and keep the new pause card open and actionable.
        let (g1, _ws1, _pin1, card1) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel();
        let inner = sup.inner.clone();
        let g1_ov = g1.clone();
        let card1_ov = card1.clone();
        let label = override_label.clone();
        let ov_task = tokio::spawn(async move {
            verify::freshness::override_sentinel_with_handoff(&inner, &card1_ov, &g1_ov, &label, async move {
                let _ = reached_tx.send(());
                let _ = resume_rx.await;
            })
            .await
        });

        reached_rx.await.unwrap();
        sup.inner.withdraw(&g1, &[InboxKind::Paused], "new pause");
        sup.inner.transition(&g1, Transition::Resume, None, "").unwrap();
        sup.inner
            .transition(
                &g1,
                Transition::Pause { reason: PauseReason::VerifyFailedLimit },
                Some(PauseReason::VerifyFailedLimit),
                "verify failed limit",
            )
            .unwrap();
        let new_pause_card = sup
            .inner
            .open_inbox(tower_store::NewInboxItem {
                goal_id: g1.clone(),
                kind: InboxKind::Paused,
                title: "Paused: VerifyFailedLimit".into(),
                subject: "sentinel goal".into(),
                body: "limit reached".into(),
                options: Choice::labels(&pause_options(PauseReason::VerifyFailedLimit), Lang::En),
                allow_text: false,
                urgency: 4,
                engine_ref: None,
            })
            .unwrap();

        let _ = resume_tx.send(());
        let err = ov_task.await.unwrap().expect_err("state change before commit must reject override");
        assert!(err.to_string().contains("verify again"), "{err}");
        let rec = sup.inner.store(|s| s.goal(&g1)).unwrap();
        assert_eq!((rec.state, rec.pause_reason), (LifecycleState::Paused, Some(PauseReason::VerifyFailedLimit)));
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == g1 && i.kind == InboxKind::ReviewReady));
        assert!(sup.inbox().unwrap().iter().any(|i| i.id == new_pause_card.id));

        // Case B: pause OverrideSentinel after freshness check and before commit; replace the pause card with a
        // newer card ID while keeping Paused(SentinelHigh). Resuming must reject the old card without closing the new.
        let (g2, _ws2, _pin2, card_old) = setup_sentinel_paused_goal(&sup, &p.id, &repo, machine_contract()).await;
        let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel();
        let inner = sup.inner.clone();
        let g2_ov = g2.clone();
        let card_old_ov = card_old.clone();
        let ov_task = tokio::spawn(async move {
            verify::freshness::override_sentinel_with_handoff(
                &inner,
                &card_old_ov,
                &g2_ov,
                &override_label,
                async move {
                    let _ = reached_tx.send(());
                    let _ = resume_rx.await;
                },
            )
            .await
        });

        reached_rx.await.unwrap();
        sup.inner.withdraw(&g2, &[InboxKind::Paused], "replaced");
        let card_new = open_sentinel_pause_card(&sup, &g2);
        assert_ne!(card_old, card_new);

        let _ = resume_tx.send(());
        let _err = ov_task.await.unwrap().expect_err("replaced card must be rejected at commit");
        let rec = sup.inner.store(|s| s.goal(&g2)).unwrap();
        assert_eq!((rec.state, rec.pause_reason), (LifecycleState::Paused, Some(PauseReason::SentinelHigh)));
        assert!(!sup.inbox().unwrap().iter().any(|i| i.goal_id == g2 && i.kind == InboxKind::ReviewReady));
        assert!(sup.inbox().unwrap().iter().any(|i| i.id == card_new));
    }
}
