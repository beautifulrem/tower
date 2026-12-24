//! The goals a goal waits for (`Contract::depends_on`, `docs/03` §3.5).

use std::collections::HashSet;

use tower_core::Contract;
use tower_store::{GoalRecord, StoreError};

use super::*;

/// Whether a ready goal waits for others: until each has been accepted,
/// integrated or archived. One that was abandoned or deleted never will be,
/// so the goal pauses with a card instead. A goal you continued after a pause
/// waits for a slot only.
pub(super) fn waits(inner: &Arc<Inner>, goal: &GoalRecord) -> Result<bool> {
    if continued(inner, &goal.id)? {
        return Ok(false);
    }
    let lang = inner.lang();
    let mut waits = false;
    for id in &goal.contract.depends_on {
        let gone = match inner.store(|s| s.goal(id)) {
            Ok(dep) => match dep.state {
                LifecycleState::Accepted | LifecycleState::Integrated | LifecycleState::Archived => continue,
                LifecycleState::Abandoned => tr!(lang, "已放弃", "was abandoned"),
                _ => {
                    waits = true;
                    continue;
                }
            },
            Err(crate::Error::Store(StoreError::NotFound(_))) => tr!(lang, "已删除", "was deleted"),
            Err(e) => return Err(e),
        };
        let detail = tr!(
            lang,
            "它依赖的目标 {id} {gone}，不会再完成。可以不等它，直接重试；或者先修订合同，去掉这条依赖。",
            "The goal it depends on, {id}, {gone} and will not be finished. Retry to start without it, or amend the contract first to drop the dependency."
        );
        pause_after_stop(inner, &goal.id, PauseReason::PrepareFailed, &detail)?;
        return Ok(true);
    }
    if waits {
        ask_about_circle(inner, goal)?;
    }
    Ok(waits)
}

/// Pauses a goal that waits for itself, with a card: an older Tower accepted contracts that form a circle. It holds
/// only while each goal in it is one that waits.
fn ask_about_circle(inner: &Arc<Inner>, goal: &GoalRecord) -> Result<()> {
    let holds = |g: &GoalRecord| g.state == LifecycleState::Ready && !continued(inner, &g.id).unwrap_or(true);
    let Some(circle) = circle(inner, &goal.id, &goal.contract, holds) else { return Ok(()) };
    let detail = tr!(
        inner.lang(),
        "这些目标互相等待，谁也不会开始：{circle}。可以不等它们，直接重试；或者先修订合同，去掉这条依赖。",
        "These goals wait for each other, so none of them will start: {circle}. Retry to start this one without waiting, or amend the contract first to drop the dependency."
    );
    pause_after_stop(inner, &goal.id, PauseReason::PrepareFailed, &detail)
}

/// Whether you continued a goal after a pause.
fn continued(inner: &Inner, goal: &str) -> Result<bool> {
    let last = inner.store(|s| s.last_event(goal, "state_changed"))?.map(|e| e.event);
    Ok(matches!(last, Some(EventKind::StateChanged { from: LifecycleState::Paused, .. })))
}

/// Refuses a contract that would have `goal` wait for itself, through the
/// goals it depends on: none of them would ever start.
pub(crate) fn refuse_circle(inner: &Inner, goal: &str, contract: &Contract) -> Result<()> {
    let Some(circle) = circle(inner, goal, contract, |_| true) else { return Ok(()) };
    Err(invalid(tr!(
        inner.lang(),
        "这些目标会互相等待，永远不会开始：{circle}",
        "These goals would wait for each other and never start: {circle}"
    )))
}

/// The way from `goal` back to itself through the goals its contract depends on, and theirs, going only through those
/// that `holds` says yes to.
fn circle(inner: &Inner, goal: &str, contract: &Contract, holds: impl Fn(&GoalRecord) -> bool) -> Option<String> {
    let mut seen = HashSet::new();
    let mut paths: Vec<Vec<String>> = contract.depends_on.iter().map(|d| vec![goal.into(), d.clone()]).collect();
    while let Some(path) = paths.pop() {
        let last = &path[path.len() - 1];
        if last == goal {
            return Some(path.join(" → "));
        }
        if !seen.insert(last.clone()) {
            continue;
        }
        // One that was deleted waits for nothing.
        let Ok(dep) = inner.store(|s| s.goal(last)) else { continue };
        if holds(&dep) {
            paths.extend(dep.contract.depends_on.into_iter().map(|d| [path.as_slice(), &[d]].concat()));
        }
    }
    None
}
