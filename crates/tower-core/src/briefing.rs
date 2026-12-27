//! Re-entry briefing (`docs/08` §8.9): "since you last looked, what changed
//! that matters". Only events that move the goal or need you are included;
//! tool chatter never is.

use crate::event::EventKind;
use crate::honesty::ClaimKind;
use crate::i18n::{Lang, pause_label, plural, sentinel_title, state_label};
use crate::lifecycle::LifecycleState;
use crate::tr;

/// One briefing line for an event, or `None` if it is not briefing-worthy.
/// Written on read, so it follows the current language.
pub fn describe(event: &EventKind, lang: Lang) -> Option<String> {
    Some(match event {
        EventKind::StateChanged { to, reason: Some(r), .. } if *to == LifecycleState::Paused => {
            let why = pause_label(*r, lang);
            tr!(lang, "暂停：{why}", "Paused: {why}")
        }
        EventKind::StateChanged { from, to, .. } => {
            format!("{} → {}", state_label(*from, lang), state_label(*to, lang))
        }
        EventKind::VerifyFinished { .. } => return outcome(event, lang),
        EventKind::CriterionResult { criterion, passed: false, .. } => {
            tr!(lang, "{criterion} 验证失败", "{criterion} failed verification")
        }
        EventKind::Claim { claim: ClaimKind::Assumption, text, .. } => {
            tr!(lang, "新假设待你批准：{text}", "New assumption for you to approve: {text}")
        }
        EventKind::Claim { claim: ClaimKind::Cause, text, .. } => {
            tr!(lang, "Agent 称原因：{text}", "Agent says the cause is: {text}")
        }
        EventKind::Submitted { .. } => tr!(lang, "Agent 称已完成", "Agent says it is done"),
        EventKind::InboxOpened { title, .. } => tr!(lang, "需要你：{title}", "Needs you: {title}"),
        EventKind::BranchWritten { branch, .. } => tr!(lang, "已写入分支 {branch}", "Wrote branch {branch}"),
        EventKind::EngineError { message } => tr!(lang, "引擎错误：{message}", "Engine error: {message}"),
        EventKind::SentinelHit { sentinel, title, .. } => {
            let title = sentinel_title(sentinel, lang).unwrap_or(title);
            tr!(lang, "哨兵：{title}", "Sentinel: {title}")
        }
        EventKind::Stalled { detail, .. } => tr!(lang, "可能卡住：{detail}", "May be stuck: {detail}"),
        EventKind::HumanEdited { files } => match lang {
            Lang::Zh => format!("你在暂停期间改了 {} 个文件", files.len()),
            Lang::En => format!("You changed {} while paused", plural(files.len(), "file", "files")),
        },
        EventKind::BranchPushed { branch, .. } => tr!(lang, "已推送 {branch}", "Pushed {branch}"),
        EventKind::ModelEscalated { from_model, to_model, rework_cycle } => tr!(
            lang,
            "第 {rework_cycle} 次返工：模型由 {from_model} 升级为 {to_model}",
            "Rework #{rework_cycle}: escalated model from {from_model} to {to_model}"
        ),
        EventKind::AgentBlocked { reason, .. } => {
            tr!(lang, "Agent 报告受阻：{reason}", "Agent reported blocked: {reason}")
        }
        EventKind::CriterionFlaky { criterion, .. } => tr!(
            lang,
            "{criterion} 首次失败、复跑通过（标记为不稳定 Flaky）",
            "{criterion} failed once then passed on rerun (marked flaky)"
        ),
        EventKind::MemoryProposed { text, .. } => {
            tr!(lang, "新记忆提议待批准：{text}", "New memory proposal waiting for ratification: {text}")
        }
        _ => return None,
    })
}

/// How a verification, a setup command or a check of yours went; `None` for any other event. The trace says it for all
/// three, the briefing for a verification.
pub(crate) fn outcome(event: &EventKind, lang: Lang) -> Option<String> {
    Some(match event {
        EventKind::VerifyFinished { env_error: true, .. } => {
            tr!(lang, "验证环境出错，未得出结论", "Verification environment error; no verdict")
        }
        EventKind::VerifyFinished { passed: false, .. } => tr!(lang, "验证未通过", "Verification failed"),
        EventKind::VerifyFinished { tree: Some(_), .. } => tr!(
            lang,
            "验证通过：全部机器标准在干净环境中通过",
            "Verified: every machine criterion passed in a clean checkout"
        ),
        // Nothing was checked out, because there was nothing to run.
        EventKind::VerifyFinished { contract_version: Some(_), .. } => {
            tr!(lang, "验证结束：没有机器标准", "Verification finished: there are no machine criteria")
        }
        // Written by a Tower that recorded neither.
        EventKind::VerifyFinished { .. } => tr!(lang, "验证通过", "Verification passed"),
        EventKind::SetupFinished { ok: true, .. } => tr!(lang, "准备命令成功", "The setup command succeeded"),
        EventKind::SetupFinished { exit_code: Some(code), .. } => {
            tr!(lang, "准备命令失败，退出码 {code}", "The setup command failed with exit code {code}")
        }
        EventKind::SetupFinished { .. } => {
            tr!(lang, "准备命令没能启动，或没有跑完", "The setup command did not start, or was stopped")
        }
        EventKind::HumanCheck { criterion, checked: true, .. } => {
            tr!(lang, "你勾选了 {criterion}", "You checked {criterion}")
        }
        EventKind::HumanCheck { criterion, .. } => {
            tr!(lang, "你取消了 {criterion} 的勾选", "You unchecked {criterion}")
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::PauseReason;

    #[test]
    fn tool_chatter_is_not_briefed() {
        let e = EventKind::ToolStarted { call_id: "1".into(), tool: "read".into(), summary: "a.rs".into() };
        assert_eq!(describe(&e, Lang::Zh), None);
        assert_eq!(describe(&e, Lang::En), None);
    }

    #[test]
    fn pauses_say_why() {
        let e = EventKind::StateChanged {
            from: LifecycleState::Running,
            to: LifecycleState::Paused,
            reason: Some(PauseReason::BudgetSoftCap),
            note: String::new(),
        };
        assert_eq!(describe(&e, Lang::Zh).unwrap(), "暂停：到达预算软上限");
        assert_eq!(describe(&e, Lang::En).unwrap(), "Paused: Reached the soft budget cap");
    }

    #[test]
    fn counts_read_naturally_in_english() {
        let one = EventKind::HumanEdited { files: vec!["a.rs".into()] };
        let two = EventKind::HumanEdited { files: vec!["a.rs".into(), "b.rs".into()] };
        assert_eq!(describe(&one, Lang::En).unwrap(), "You changed 1 file while paused");
        assert_eq!(describe(&two, Lang::En).unwrap(), "You changed 2 files while paused");
        assert_eq!(describe(&two, Lang::Zh).unwrap(), "你在暂停期间改了 2 个文件");
    }

    /// Each ending is said as it was, in both languages, also for the events an older Tower wrote.
    #[test]
    fn the_trace_says_how_it_went() {
        let verified = |passed, env_error, contract_version, tree: Option<&str>| EventKind::VerifyFinished {
            pin: "abc".into(),
            passed,
            env_error,
            contract_version,
            tree: tree.map(str::to_string),
            inputs: None,
        };
        let setup =
            |ok, exit_code| EventKind::SetupFinished { command: "npm ci".into(), ok, exit_code, duration_ms: 1 };
        let check =
            |checked| EventKind::HumanCheck { criterion: "H1".into(), checked, pin: None, contract_version: None };
        let events = [
            verified(true, false, Some(1), Some("t")),
            verified(false, false, Some(1), Some("t")),
            verified(false, true, Some(1), None),
            verified(true, false, Some(1), None),
            verified(true, false, None, None),
            setup(true, Some(0)),
            setup(false, Some(7)),
            setup(false, None),
            check(true),
            check(false),
        ];
        let words = |e: &EventKind, lang| crate::i18n::event_words(e, || lang).unwrap_or_default();
        for lang in Lang::ALL {
            let said: Vec<String> = events.iter().map(|e| words(e, lang)).collect();
            let unique: std::collections::HashSet<&String> = said.iter().collect();
            assert_eq!(unique.len(), events.len(), "each says its own: {said:?}");
        }
        assert_eq!(words(&events[3], Lang::En), "Verification finished: there are no machine criteria");
        assert!(words(&events[6], Lang::Zh).contains("退出码 7"));
        assert_eq!(words(&events[8], Lang::Zh), "你勾选了 H1");
        assert_eq!(words(&events[9], Lang::En), "You unchecked H1");
        // The briefing says a verification's ending in the same words, and leaves the others out.
        assert_eq!(describe(&events[3], Lang::Zh), Some(words(&events[3], Lang::Zh)));
        assert_eq!(describe(&events[5], Lang::Zh), None);
    }
}
