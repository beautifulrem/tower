//! A goal's contract and its evidence from the human side: drafts,
//! ratification, amendment, verifying again and human criterion checks.

use tower_core::contract::{Contract, ContractIssue};
use tower_core::lifecycle::Transition;
use tower_core::view::{BeforeStart, InboxKind};
use tower_core::{EventKind, LifecycleState, tr};

use crate::{Result, Supervisor, invalid, project_check, run, verify};

impl Supervisor {
    /// Reads the proposed contract and existing evidence without saving, scheduling or running anything.
    pub async fn before_start(&self, project: &str, goal: Option<&str>, contract: &Contract) -> Result<BeforeStart> {
        let (project, day, lang) = self.inner.read_store(|s| {
            let project = s.project(project)?;
            let day = project.test_check.as_ref().map(|c| s.test_check_day(c.at)).transpose()?.flatten();
            Ok((project, day, s.lang()))
        })?;
        let mut look = BeforeStart { errors: Vec::new(), notes: Vec::new() };
        for issue in contract.validate(lang) {
            match issue {
                ContractIssue::Error { .. } => look.errors.push(issue),
                ContractIssue::Warning { message, .. } => look.notes.push(message),
            }
        }
        let circle = goal.map(|id| run::waits_for_itself(&self.inner, id, contract)).transpose()?.flatten();
        look.errors.extend(circle.map(|message| ContractIssue::Error { field: "depends_on".into(), message }));
        let git = self.inner.git.clone();
        let contract = contract.clone();
        tokio::task::spawn_blocking(move || {
            project_check::before_start(&git, &project, day.as_deref(), &contract, lang, &mut look.notes);
            look
        })
        .await
        .map_err(|e| invalid(e.to_string()))
    }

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
        let rec = self.inner.store(|s| s.goal(id))?;
        if rec.state == LifecycleState::Draft {
            return self.update_draft(id, &rec.title, &contract);
        }
        let lang = self.inner.lang();
        if rec.state.is_terminal() {
            return Err(invalid(tr!(lang, "已结束的目标不能修订合同", "An ended goal's contract cannot be amended")));
        }
        if matches!(rec.state, LifecycleState::Accepted | LifecycleState::Integrated) {
            return Err(invalid(tr!(
                lang,
                "已验收的目标不能直接修订合同，请先要求修改",
                "An accepted goal's contract cannot be amended; request changes first"
            )));
        }
        if !contract.is_ratifiable() {
            return Err(invalid(tr!(lang, "修订后的合同有错误", "The amended contract has errors")));
        }
        run::refuse_circle(&self.inner, id, &contract)?;
        contract.version = rec.contract.version + 1;
        self.inner.append(id, EventKind::ContractRatified { contract })?;
        self.inner.emit_goal_now(id);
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

#[cfg(test)]
mod tests {
    use super::*;
    use tower_core::Lang;
    use tower_core::view::TestCheck;

    #[tokio::test]
    async fn the_look_before_a_start_says_what_would_change_the_result() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, project) = crate::schedule::tests::supervisor(&tmp).await;
        let root = tmp.path().join("repo");
        let p = sup.inner.read_store(|s| s.project(&project)).unwrap();
        let base = sup.inner.git.resolve(&root, &p.base_branch).unwrap();
        let command = "printf ok > marker";
        let mut check = TestCheck {
            command: command.into(),
            base: base.clone(),
            at: 1_704_067_200_000,
            passed: Some(true),
            env_error: false,
            duration_ms: 1,
            output_tail: String::new(),
        };
        sup.inner
            .store(|s| {
                s.update_project(
                    &project,
                    &tower_store::ProjectPatch {
                        base_branch: p.base_branch,
                        test_command: Some(command.into()),
                        local_files: vec![],
                        memory: String::new(),
                        setup_command: String::new(),
                        holdout_files: vec![],
                    },
                )?;
                s.set_test_check(&project, &check)
            })
            .unwrap();
        let mut c = Contract::quick("Fix", Some(command.into()), Lang::En);
        let mut other = Contract::quick("Fix", Some("printf other > marker".into()), Lang::En).criteria.remove(0);
        other.id = "C2".into();
        c.criteria.push(other);
        let draft = sup
            .create_goal(crate::NewGoalInput {
                project_id: project.clone(),
                title: "Fix".into(),
                contract: c.clone(),
                ratify: false,
            })
            .await
            .unwrap();
        c.depends_on = vec![draft.id.clone()];
        std::fs::write(root.join("README.md"), "changed").unwrap();
        std::fs::write(root.join("new file"), "untracked").unwrap();
        let look = sup.before_start(&project, Some(&draft.id), &c).await.unwrap();
        assert!(
            matches!(&look.errors[..], [tower_core::ContractIssue::Error { field, message }] if field == "depends_on" && message.contains(&draft.id))
        );
        let notes = look.notes.join("\n");
        assert!(
            notes.contains("C1")
                && notes.contains("already passes")
                && notes.contains("2024-01-01")
                && notes.contains(&base[..7]),
            "{notes}"
        );
        assert!(notes.contains("C2") && notes.contains("not run"), "{notes}");
        assert!(notes.contains("2 files") && notes.contains("uncommitted"), "{notes}");
        assert!(!root.join("marker").exists());
        assert_eq!(sup.goal(&draft.id).unwrap().contract.depends_on, Vec::<String>::new());
        assert_eq!(sup.goal(&draft.id).unwrap().summary.state, LifecycleState::Draft);
        check.passed = None;
        sup.inner.store(|s| s.set_test_check(&project, &check)).unwrap();
        c.depends_on.clear();
        let pending = sup.before_start(&project, None, &c).await.unwrap();
        assert!(pending.errors.is_empty());
        assert!(pending.notes.iter().any(|n| n.contains("C1") && n.contains("no result yet")));
        check.passed = Some(false);
        check.env_error = true;
        sup.inner.store(|s| s.set_test_check(&project, &check)).unwrap();
        let failed = sup.before_start(&project, None, &c).await.unwrap();
        assert!(failed.notes.iter().any(|n| n.contains("C1") && n.contains("could not run")));
        check.passed = Some(true);
        check.env_error = false;
        check.base = "older".into();
        sup.inner.store(|s| s.set_test_check(&project, &check)).unwrap();
        let stale = sup.before_start(&project, None, &c).await.unwrap();
        assert!(stale.notes.iter().any(|n| n.contains("C1") && n.contains("not run") && !n.contains("passes")));
        let mut settings = sup.settings();
        settings.language = "zh-CN".into();
        sup.save_settings(settings).unwrap();
        let zh = sup.before_start(&project, None, &c).await.unwrap();
        assert!(zh.notes.iter().any(|n| n.contains("没有跑过")));
        assert!(zh.notes.iter().any(|n| n.contains("2 个文件还没提交")));
        assert!(!root.join("marker").exists());
    }

    #[tokio::test]
    async fn amend_contract_rejects_accepted_and_integrated_goals() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, project) = crate::schedule::tests::supervisor(&tmp).await;
        let contract = Contract::quick("Fix", Some("test -f done.txt".into()), Lang::En);
        let id = sup
            .create_goal(crate::NewGoalInput { project_id: project, title: "Fix".into(), contract, ratify: false })
            .await
            .unwrap()
            .id;
        let inner = &sup.inner;
        inner
            .store(|s| {
                let c = s.goal(&id)?.contract;
                s.append(&id, EventKind::ContractRatified { contract: c })?;
                for step in
                    [Transition::Ratify, Transition::RunStarted, Transition::Submitted, Transition::VerifyStarted]
                {
                    s.transition(&id, step, None, "")?;
                }
                s.append(&id, EventKind::Pinned { pin: "abc1234".into(), files: 1, additions: 1, deletions: 0 })?;
                s.append(
                    &id,
                    EventKind::VerifyFinished {
                        pin: "abc1234".into(),
                        passed: true,
                        env_error: false,
                        contract_version: Some(1),
                        tree: None,
                        inputs: None,
                    },
                )?;
                s.transition(&id, Transition::VerifyPassed, None, "")?;
                s.transition(&id, Transition::Accept, None, "")?;
                Ok(())
            })
            .unwrap();

        let before = sup.goal(&id).unwrap();
        assert_eq!(before.summary.state, LifecycleState::Accepted);
        assert_eq!(before.summary.verified_pin.as_deref(), Some("abc1234"));

        let mut amended = before.contract.clone();
        amended.intent = "Changed after acceptance".into();
        let err = sup.amend_contract(&id, amended.clone()).await.expect_err("accepted goal must not be amended");
        assert!(err.to_string().contains("request changes"), "{err}");

        let after = sup.goal(&id).unwrap();
        assert_eq!(after.contract.version, 1);
        assert_eq!(after.summary.verified_pin.as_deref(), Some("abc1234"));
        let ratified = sup
            .trace(&id, None, 100)
            .unwrap()
            .into_iter()
            .filter(|e| matches!(e.event, EventKind::ContractRatified { .. }))
            .count();
        assert_eq!(ratified, 1);

        inner.store(|s| s.transition(&id, Transition::Integrated, None, "")).unwrap();
        let err = sup.amend_contract(&id, amended).await.expect_err("integrated goal must not be amended");
        assert!(err.to_string().contains("request changes"), "{err}");
    }
}
