//! A goal's contract and its evidence from the human side: drafts,
//! ratification, amendment, verifying again and human criterion checks.

use tower_core::contract::{Contract, ContractIssue};
use tower_core::lifecycle::Transition;
use tower_core::view::InboxKind;
use tower_core::{EventKind, LifecycleState, PauseReason, tr};

use crate::{Result, Supervisor, invalid, run, verify};

impl Supervisor {
    pub fn update_draft(&self, id: &str, title: &str, contract: &Contract) -> Result<()> {
        self.inner.store(|s| s.update_draft(id, title, contract))?;
        self.inner.emit_goal_now(id);
        Ok(())
    }

    pub async fn ratify(&self, id: &str) -> Result<()> {
        let rec = self.inner.store(|s| s.goal(id))?;
        let lang = self.inner.lang();
        if rec.state != LifecycleState::Draft {
            return Err(invalid(tr!(lang, "只有草稿可以批准", "Only a draft can be ratified")));
        }
        let issues = rec.contract.validate(lang);
        if let Some(ContractIssue::Error { message, .. }) =
            issues.iter().find(|i| matches!(i, ContractIssue::Error { .. }))
        {
            return Err(invalid(tr!(
                lang,
                "合同还不能批准：{message}",
                "The contract cannot be ratified yet: {message}"
            )));
        }
        run::refuse_circle(&self.inner, id, &rec.contract)?;
        self.inner.append(id, EventKind::ContractRatified { contract: rec.contract })?;
        self.inner.transition(id, Transition::Ratify, None, "")?;
        run::schedule(&self.inner).await;
        Ok(())
    }

    /// Amends a ratified contract (new version). Tower goes by it at once (the
    /// caps, the next verification); the agent gets it with its next run.
    pub async fn amend_contract(&self, id: &str, mut contract: Contract) -> Result<()> {
        {
            let _guard = self.inner.lock_goal_mutation(id).await;
            let rec = self.inner.store(|s| s.goal(id))?;
            if rec.state == LifecycleState::Draft {
                return self.update_draft(id, &rec.title, &contract);
            }
            let lang = self.inner.lang();
            if rec.state.is_terminal() {
                return Err(invalid(tr!(
                    lang,
                    "已结束的目标不能修订合同",
                    "An ended goal's contract cannot be amended"
                )));
            }
            if !contract.is_ratifiable() {
                return Err(invalid(tr!(lang, "修订后的合同有错误", "The amended contract has errors")));
            }
            run::refuse_circle(&self.inner, id, &contract)?;
            let why = tr!(lang, "合同已修订，需重新验证", "Contract amended; verify again");
            let (entry, withdrawn) = self.inner.store(|s| {
                s.atomically(|s| {
                    let current = s.goal(id)?;
                    contract.version = current.contract.version + 1;
                    let entry = s.append(id, EventKind::ContractRatified { contract })?;
                    let withdrawn = if current.state == LifecycleState::Paused
                        && current.pause_reason == Some(PauseReason::SentinelHigh)
                    {
                        let ids = s.open_inbox_ids(id, InboxKind::Paused)?;
                        s.withdraw_paused_cards(id, PauseReason::SentinelHigh, &ids, &why)?
                    } else {
                        0
                    };
                    Ok((entry, withdrawn))
                })
            })?;
            self.inner.traces.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(entry);
            self.inner.mark_dirty(id);
            self.inner.emit_goal_now(id);
            if withdrawn > 0 {
                self.inner.emit_inbox();
            }
        }
        // It may no longer depend on what held it back.
        run::schedule(&self.inner).await;
        Ok(())
    }

    pub async fn retry_verify(&self, id: &str) -> Result<()> {
        let rec = self.inner.store(|s| s.goal(id))?;
        let lang = self.inner.lang();
        if !matches!(rec.state, LifecycleState::InReview | LifecycleState::Paused | LifecycleState::Claimed) {
            return Err(invalid(tr!(lang, "现在不能重新验证", "This goal cannot be verified again right now")));
        }
        if self.inner.run_of(id).is_some() {
            return Err(invalid(tr!(lang, "Agent 正在运行，先暂停", "The agent is running; pause it first")));
        }
        // A resume is starting the agent: the two are never both under way (F-055). The verification checks this
        // again when it takes the goal (`verify::claim`).
        if self.inner.starting.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(id) {
            return Err(crate::run::already_starting(&self.inner));
        }
        self.inner.withdraw(
            id,
            &[InboxKind::Paused, InboxKind::ReviewReady],
            &tr!(lang, "重新验证", "Verifying again"),
        );
        verify::spawn_asked(self.inner.clone(), id.to_string());
        Ok(())
    }

    /// A human's judgement of a criterion on the snapshot in front of them, as the contract words it now, which it
    /// is bound to: it stops counting once the snapshot or the contract version changes (ADR-242). While the agent
    /// runs there is no snapshot to judge yet.
    pub fn human_check(&self, id: &str, criterion: &str, checked: bool) -> Result<()> {
        let rec = self.inner.store(|s| s.goal(id))?;
        if rec.state == LifecycleState::Running || self.inner.run_of(id).is_some() {
            return Err(invalid(tr!(
                self.inner.lang(),
                "Agent 正在运行，先暂停",
                "The agent is running; pause it first"
            )));
        }
        let contract_version = Some(rec.contract.version);
        self.inner.append(
            id,
            EventKind::HumanCheck { criterion: criterion.into(), checked, pin: rec.pin, contract_version },
        )?;
        self.inner.emit_goal_now(id);
        Ok(())
    }
}
