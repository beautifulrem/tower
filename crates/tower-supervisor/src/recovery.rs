//! Start-up recovery: goals left mid-flight by the previous exit.

use tower_core::lifecycle::Transition;
use tower_core::view::MergeQueueStatus;
use tower_core::{EventKind, LifecycleState, PauseReason, tr};

use crate::{Supervisor, control, run, verify};

impl Supervisor {
    /// Brings goals left mid-flight by the previous exit back to a defined
    /// state (`docs/06` §6.1.6).
    pub(crate) async fn recover(&self) {
        let inner = &self.inner;
        // Port blocks left to goals that have ended or are gone.
        if let Ok(goals) = inner.store(|s| s.summaries()) {
            let active: Vec<String> = goals.into_iter().filter(|g| !g.state.is_terminal()).map(|g| g.id).collect();
            if let Err(e) = crate::ports_pool::shared_for_root(&inner.paths.root).retain_active(&active) {
                tracing::warn!("could not release the ports of ended goals: {e}");
            }
        }
        // Held-out tests may have been edited while Tower was stopped: refresh every project's digest (or clear it
        // when no holdout patterns are configured) and withdraw invalidated ReviewReady cards before rendering.
        for proj in inner.store(|s| s.projects()).unwrap_or_default() {
            if proj.holdout_files.iter().all(|p| p.trim().is_empty()) {
                if let Err(e) = inner.store(|s| s.set_held_out_digest(&proj.id, None)) {
                    tracing::warn!(project = %proj.id, "could not clear held-out digest on recovery: {e}");
                }
            } else if let Err(e) = verify::read_held_out_digest(inner, &proj.id, &proj.root, &proj.holdout_files).await
            {
                tracing::warn!(project = %proj.id, "could not refresh held-out digest on recovery: {e}");
            }
            inner.reconcile_project_verification(&proj.id);
        }
        let running = inner.store(|s| s.goals_in_state(LifecycleState::Running)).unwrap_or_default();
        let lang = inner.lang();
        for g in running {
            // The process that ran it is gone (crash or forced quit), and so is
            // everything it started (`procs::stop_all_leftovers` at start):
            // close the run with what it left pinned, so that continuing it
            // does not take the agent's edits for the human's (F-030).
            // Whether its engine took a brief is not known: the next session
            // that resumes it is briefed again (ADR-243). How long it ran
            // counts towards the goal's wall clock (F-039).
            let ran_ms = run::ran_ms_from_trace(inner, &g.id);
            if let Err(e) = control::end_run(inner, &g.id, g.run_no, "interrupted", None, false, ran_ms).await {
                tracing::warn!(goal = %g.id, "could not close a run left running: {e}");
            }
            // Nothing read what its engine spent after the last count, and the
            // engine is gone: that spend is unknown, not none (F-039).
            if !g.cost_unmeasured {
                let unknown = EventKind::CostUpdated { total_usd: g.cost_usd, unmeasured: Some(true) };
                if let Err(e) = inner.append(&g.id, unknown) {
                    tracing::warn!(goal = %g.id, "could not mark a cut-short run's spend unknown: {e}");
                }
            }
            // Cards, mode and the pause in one write: a refused transition
            // leaves the goal as it was, for the next start to recover.
            let why = tr!(lang, "Tower 重新启动", "Tower restarted");
            let note = tr!(lang, "上次退出时仍在运行", "Still running when Tower last quit");
            let pause = Transition::Pause { reason: PauseReason::AppQuit };
            if let Err(e) = control::settle(inner, &g.id, &[(&control::RUN_CARDS, why)], pause, &note, None) {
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
        // A merge-queue entry left retesting by a "verify again" the quit cut off before it began (F-031): it runs now,
        // and its end settles the entry. One still verifying (above) settles its own when it ends; one whose goal has
        // left acceptance leaves the queue.
        let queue = inner.store(|s| s.merge_queue(None)).unwrap_or_default();
        for e in queue.into_iter().filter(|e| e.status == MergeQueueStatus::Retesting) {
            match inner.store(|s| s.goal(&e.goal_id)).map(|g| g.state) {
                Ok(LifecycleState::Accepted) => verify::spawn_asked(inner.clone(), e.goal_id),
                _ => crate::merge_queue::after_verification(inner, &e.goal_id, true).await,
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

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tower_core::contract::Contract;
    use tower_core::lifecycle::Transition;
    use tower_core::view::{InboxKind, ProjectView};
    use tower_core::{EventKind, Lang, LifecycleState};
    use tower_store::{NewInboxItem, ProjectPatch};

    use crate::{Config, Envelope, NewGoalInput, Paths, Supervisor, UiSink, UiUpdate};

    #[derive(Default)]
    struct Sent(Mutex<Vec<Envelope>>);

    impl UiSink for Sent {
        fn emit(&self, envelope: Envelope) {
            self.0.lock().unwrap().push(envelope);
        }
    }

    fn patch_of(p: &ProjectView) -> ProjectPatch {
        ProjectPatch {
            base_branch: p.base_branch.clone(),
            test_command: p.test_command.clone(),
            local_files: p.local_files.clone(),
            memory: p.memory.clone(),
            setup_command: p.setup_command.clone(),
            holdout_files: p.holdout_files.clone(),
        }
    }

    async fn start_supervisor(tmp: &tempfile::TempDir, sink: Arc<dyn UiSink>) -> Supervisor {
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let env = crate::shell_env::ShellEnv::from_pairs([
            ("PATH".to_string(), std::env::var("PATH").unwrap()),
            ("HOME".to_string(), home.display().to_string()),
        ]);
        let sup = Supervisor::start(
            Config {
                paths: Paths::new(tmp.path().join("tower-home")),
                extension_source: manifest.join("../../extensions/tower-goal"),
                env: Some(env),
                demo_engine: None,
            },
            sink,
        )
        .await
        .unwrap();
        sup.save_settings(tower_core::view::Settings { language: "en".into(), ..sup.settings() }).unwrap();
        sup
    }

    async fn setup_holdout_project(tmp: &tempfile::TempDir, sink: Arc<dyn UiSink>) -> (Supervisor, ProjectView) {
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join("holdout")).unwrap();
        std::fs::write(repo.join(".gitignore"), "holdout/\n").unwrap();
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        std::fs::write(repo.join("holdout/check.sh"), "#!/bin/sh\nexit 0\n").unwrap();
        tower_git::Git::default().init_with_commit(&repo, "init").unwrap();

        let sup = start_supervisor(tmp, sink).await;
        let proj = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let proj = sup
            .update_project(&proj.id, &ProjectPatch { holdout_files: vec!["holdout/**".into()], ..patch_of(&proj) })
            .unwrap();
        (sup, proj)
    }

    /// Creates a goal in `InReview` with a passing machine criterion (`C1`), matching `verified_pin`,
    /// `progress.verified == 1`, `stale == false`, and one open `InboxKind::ReviewReady` card.
    async fn seed_verified_in_review_goal(sup: &Supervisor, proj: &ProjectView, title: &str) -> (String, String) {
        let contract = Contract::quick(title, Some("sh holdout/check.sh".into()), Lang::En);
        let gid = sup
            .create_goal(NewGoalInput { project_id: proj.id.clone(), title: title.into(), contract, ratify: false })
            .await
            .unwrap()
            .id;
        let inner = &sup.inner;
        let base = inner.git.resolve(std::path::Path::new(&proj.root), &proj.base_branch).unwrap();
        let pin = format!("pin-{gid}");
        inner.append(&gid, EventKind::WorkspacePrepared { workspace: proj.root.clone(), base_commit: base }).unwrap();
        inner.append(&gid, EventKind::Pinned { pin: pin.clone(), files: 1, additions: 1, deletions: 0 }).unwrap();
        for step in [
            Transition::Ratify,
            Transition::RunStarted,
            Transition::Submitted,
            Transition::VerifyStarted,
            Transition::VerifyPassed,
        ] {
            inner.store(|s| s.transition(&gid, step, None, "")).unwrap();
        }
        let inputs = inner.store(|s| s.goal(&gid)).unwrap().inputs_now;
        assert!(inputs.is_some(), "project held-out digest should be populated");
        inner
            .append(
                &gid,
                EventKind::CriterionResult {
                    criterion: "C1".into(),
                    pin: pin.clone(),
                    passed: true,
                    exit_code: Some(0),
                    duration_ms: 10,
                    output_tail: String::new(),
                    held_out: true,
                    held_out_proof: None,
                    contract_version: Some(1),
                    command: Some("sh holdout/check.sh".into()),
                    flaky: None,
                    inputs: inputs.clone(),
                },
            )
            .unwrap();
        inner
            .append(
                &gid,
                EventKind::VerifyFinished {
                    pin: pin.clone(),
                    passed: true,
                    env_error: false,
                    contract_version: Some(1),
                    tree: None,
                    inputs,
                },
            )
            .unwrap();
        inner
            .open_inbox(NewInboxItem {
                goal_id: gid.clone(),
                kind: InboxKind::ReviewReady,
                title: "Ready for review".into(),
                subject: "Ready for review".into(),
                body: String::new(),
                options: Vec::new(),
                allow_text: false,
                urgency: 2,
                engine_ref: None,
            })
            .unwrap();

        let detail = sup.goal(&gid).unwrap();
        assert_eq!(detail.summary.state, LifecycleState::InReview);
        assert_eq!(detail.summary.verified_pin.as_deref(), Some(pin.as_str()));
        assert_eq!(detail.summary.progress.verified, 1);
        assert!(!detail.criteria[0].verified.as_ref().unwrap().stale);
        assert_eq!(review_ready_count(sup, &gid), 1);
        (gid, pin)
    }

    fn review_ready_count(sup: &Supervisor, gid: &str) -> usize {
        sup.inbox().unwrap().into_iter().filter(|i| i.goal_id == gid && i.kind == InboxKind::ReviewReady).count()
    }

    fn emitted_goal_and_inbox(sent: &[Envelope], gid: &str) -> (bool, bool) {
        let goal = sent.iter().any(|e| matches!(&e.update, UiUpdate::Goal { goal } if goal.id == gid));
        let inbox = sent.iter().any(|e| matches!(&e.update, UiUpdate::Inbox { .. }));
        (goal, inbox)
    }

    /// Replay sequence 1: editing a held-out file while Tower is stopped refreshes `projects.held_out_digest`
    /// on startup recovery, invalidates `verified_pin` and criterion verdicts, and withdraws `ReviewReady`.
    #[tokio::test(flavor = "multi_thread")]
    async fn held_out_edit_across_restart_invalidates_and_withdraws_review_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, proj) = setup_holdout_project(&tmp, sink.clone()).await;
        let (gid, pin) = seed_verified_in_review_goal(&sup, &proj, "Restart goal").await;

        // Honest control: restarting with unchanged held-out file preserves verified state and ReviewReady card.
        sup.shutdown().await;
        drop(sup);
        let sup = start_supervisor(&tmp, sink.clone()).await;
        let detail = sup.goal(&gid).unwrap();
        assert_eq!(detail.summary.verified_pin.as_deref(), Some(pin.as_str()));
        assert_eq!(detail.summary.progress.verified, 1);
        assert!(!detail.criteria[0].verified.as_ref().unwrap().stale);
        assert_eq!(review_ready_count(&sup, &gid), 1);

        // Shut down, modify held-out test on disk, and start a new Supervisor on the same store.
        sup.shutdown().await;
        drop(sup);
        std::fs::write(tmp.path().join("repo/holdout/check.sh"), "#!/bin/sh\nexit 1\n").unwrap();

        let sup = start_supervisor(&tmp, sink).await;
        let detail = sup.goal(&gid).unwrap();
        assert!(detail.summary.verified_pin.is_none());
        assert_eq!(detail.summary.progress.verified, 0);
        assert!(detail.criteria[0].verified.as_ref().unwrap().stale);
        assert_eq!(review_ready_count(&sup, &gid), 0);
        sup.shutdown().await;
    }

    /// Replay sequence 2: ratifying a holdout draft refreshes `projects.held_out_digest`, withdraws
    /// invalidated `ReviewReady` cards, and emits `UiUpdate::Goal` and `UiUpdate::Inbox`.
    #[tokio::test(flavor = "multi_thread")]
    async fn ratify_holdout_draft_invalidates_and_withdraws_review_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, proj) = setup_holdout_project(&tmp, sink.clone()).await;
        let (gid, _pin) = seed_verified_in_review_goal(&sup, &proj, "Ratify draft goal").await;

        let from = sink.0.lock().unwrap().len();
        sup.ratify_holdout_draft(&proj.id, "extra.sh", "#!/bin/sh\nexit 0\n").await.unwrap();

        let detail = sup.goal(&gid).unwrap();
        assert!(detail.summary.verified_pin.is_none());
        assert_eq!(detail.summary.progress.verified, 0);
        assert!(detail.criteria[0].verified.as_ref().unwrap().stale);
        assert_eq!(review_ready_count(&sup, &gid), 0);
        let sent = sink.0.lock().unwrap()[from..].to_vec();
        assert_eq!(emitted_goal_and_inbox(&sent, &gid), (true, true), "{sent:?}");
        sup.shutdown().await;
    }

    /// Replay sequence 3: updating `setup_command` or `holdout_files` via `update_project` refreshes/clears
    /// the digest, withdraws invalidated `ReviewReady` cards, and emits `UiUpdate::Goal` and `UiUpdate::Inbox`.
    #[tokio::test(flavor = "multi_thread")]
    async fn update_project_setup_and_holdout_invalidates_and_withdraws_review_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, proj) = setup_holdout_project(&tmp, sink.clone()).await;
        let (gid_setup, pin_setup) = seed_verified_in_review_goal(&sup, &proj, "Setup change goal").await;

        // Unrelated field (memory) keeps verified state and ReviewReady card intact.
        let proj = sup
            .update_project(&proj.id, &ProjectPatch { memory: "keep diffs small".into(), ..patch_of(&proj) })
            .unwrap();
        assert_eq!(sup.goal(&gid_setup).unwrap().summary.verified_pin.as_deref(), Some(pin_setup.as_str()));
        assert_eq!(review_ready_count(&sup, &gid_setup), 1);

        // Changing setup_command invalidates and withdraws ReviewReady.
        let from = sink.0.lock().unwrap().len();
        let proj =
            sup.update_project(&proj.id, &ProjectPatch { setup_command: "true".into(), ..patch_of(&proj) }).unwrap();
        let detail = sup.goal(&gid_setup).unwrap();
        assert!(detail.summary.verified_pin.is_none());
        assert_eq!(detail.summary.progress.verified, 0);
        assert!(detail.criteria[0].verified.as_ref().unwrap().stale);
        assert_eq!(review_ready_count(&sup, &gid_setup), 0);
        let sent = sink.0.lock().unwrap()[from..].to_vec();
        assert_eq!(emitted_goal_and_inbox(&sent, &gid_setup), (true, true), "{sent:?}");

        // Changing holdout_files on a freshly verified goal also invalidates and withdraws ReviewReady.
        let (gid_holdout, _pin_holdout) = seed_verified_in_review_goal(&sup, &proj, "Holdout change goal").await;
        let from = sink.0.lock().unwrap().len();
        let proj = sup
            .update_project(
                &proj.id,
                &ProjectPatch { holdout_files: vec!["holdout/**".into(), "extra/**".into()], ..patch_of(&proj) },
            )
            .unwrap();
        let detail = sup.goal(&gid_holdout).unwrap();
        assert!(detail.summary.verified_pin.is_none());
        assert_eq!(detail.summary.progress.verified, 0);
        assert_eq!(review_ready_count(&sup, &gid_holdout), 0);
        let sent = sink.0.lock().unwrap()[from..].to_vec();
        assert_eq!(emitted_goal_and_inbox(&sent, &gid_holdout), (true, true), "{sent:?}");

        // Clearing holdout_files to empty clears held_out_digest and reconciles goals.
        let (gid_clear, _pin_clear) = seed_verified_in_review_goal(&sup, &proj, "Clear holdout goal").await;
        let from = sink.0.lock().unwrap().len();
        let _proj =
            sup.update_project(&proj.id, &ProjectPatch { holdout_files: Vec::new(), ..patch_of(&proj) }).unwrap();
        assert!(sup.goal(&gid_clear).unwrap().summary.verified_pin.is_none());
        assert_eq!(review_ready_count(&sup, &gid_clear), 0);
        let sent = sink.0.lock().unwrap()[from..].to_vec();
        assert_eq!(emitted_goal_and_inbox(&sent, &gid_clear), (true, true), "{sent:?}");
        sup.shutdown().await;
    }

    /// Replay sequence 4: a live out-of-band edit to a held-out file caught on `accept` rejects the accept,
    /// withdraws the stale `ReviewReady` card, and emits updated goal and inbox state.
    #[tokio::test(flavor = "multi_thread")]
    async fn live_out_of_band_holdout_edit_caught_on_accept_withdraws_review_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, proj) = setup_holdout_project(&tmp, sink.clone()).await;
        let (gid, _pin) = seed_verified_in_review_goal(&sup, &proj, "Live edit accept goal").await;

        std::fs::write(tmp.path().join("repo/holdout/check.sh"), "#!/bin/sh\nexit 1\n").unwrap();
        let from = sink.0.lock().unwrap().len();
        let err = sup.accept(&gid).await.expect_err("accept must reject stale verification inputs");
        assert!(err.to_string().contains("verify again"), "{err}");

        let detail = sup.goal(&gid).unwrap();
        assert!(detail.summary.verified_pin.is_none());
        assert_eq!(detail.summary.progress.verified, 0);
        assert!(detail.criteria[0].verified.as_ref().unwrap().stale);
        assert_eq!(review_ready_count(&sup, &gid), 0);
        let sent = sink.0.lock().unwrap()[from..].to_vec();
        assert_eq!(emitted_goal_and_inbox(&sent, &gid), (true, true), "{sent:?}");
        sup.shutdown().await;
    }

    /// Requirement 6: already accepted and integrated goals stay untouched when project inputs change or
    /// recovery runs after held-out edits.
    #[tokio::test(flavor = "multi_thread")]
    async fn accepted_and_integrated_goals_stay_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, proj) = setup_holdout_project(&tmp, sink.clone()).await;
        let (gid_accepted, pin_accepted) = seed_verified_in_review_goal(&sup, &proj, "Accepted goal").await;
        let (gid_integrated, pin_integrated) = seed_verified_in_review_goal(&sup, &proj, "Integrated goal").await;
        let (gid_review, _pin_review) = seed_verified_in_review_goal(&sup, &proj, "InReview goal").await;

        sup.inner.store(|s| s.transition(&gid_accepted, Transition::Accept, None, "")).unwrap();
        sup.inner.store(|s| s.transition(&gid_integrated, Transition::Accept, None, "")).unwrap();
        sup.inner.store(|s| s.transition(&gid_integrated, Transition::Integrated, None, "")).unwrap();

        sup.update_project(&proj.id, &ProjectPatch { setup_command: "true".into(), ..patch_of(&proj) }).unwrap();
        sup.ratify_holdout_draft(&proj.id, "extra.sh", "#!/bin/sh\nexit 0\n").await.unwrap();
        sup.shutdown().await;
        drop(sup);
        std::fs::write(tmp.path().join("repo/holdout/check.sh"), "#!/bin/sh\nexit 1\n").unwrap();

        let sup = start_supervisor(&tmp, sink).await;
        let accepted = sup.goal(&gid_accepted).unwrap();
        assert_eq!(accepted.summary.state, LifecycleState::Accepted);
        assert_eq!(accepted.summary.verified_pin.as_deref(), Some(pin_accepted.as_str()));
        assert_eq!(accepted.summary.progress.verified, 1);

        let integrated = sup.goal(&gid_integrated).unwrap();
        assert_eq!(integrated.summary.state, LifecycleState::Integrated);
        assert_eq!(integrated.summary.verified_pin.as_deref(), Some(pin_integrated.as_str()));
        assert_eq!(integrated.summary.progress.verified, 1);

        let review = sup.goal(&gid_review).unwrap();
        assert!(review.summary.verified_pin.is_none());
        assert_eq!(review.summary.progress.verified, 0);
        assert_eq!(review_ready_count(&sup, &gid_review), 0);
        sup.shutdown().await;
    }

    /// A merge-queue entry left `Retesting` by a quit must always trigger a fresh re-verification on startup,
    /// never be overwritten to `Ready` by the background `merge_queue::check_all` loop before `recover()` runs.
    #[tokio::test(flavor = "multi_thread")]
    async fn retesting_queue_entry_is_reverified_before_background_queue_check() {
        let tmp = tempfile::tempdir().unwrap();
        let sink = Arc::new(Sent::default());
        let (sup, proj) = setup_holdout_project(&tmp, sink.clone()).await;
        for i in 0..200 {
            std::fs::write(tmp.path().join(format!("repo/holdout/t_{i}.txt")), format!("case {i}\n")).unwrap();
        }

        let contract = Contract::quick("No machine criteria", None, Lang::En);
        let gid = sup
            .create_goal(NewGoalInput {
                project_id: proj.id.clone(),
                title: "Queued goal".into(),
                contract,
                ratify: false,
            })
            .await
            .unwrap()
            .id;

        // Prepare a real workspace and branch so merge_queue::check_all and verify::verify both succeed.
        let ws = std::path::PathBuf::from(&proj.root);
        let base = sup.inner.git.resolve(&ws, &proj.base_branch).unwrap();
        let snap = sup.inner.git.snapshot(&ws, &base).unwrap();
        let branch = "tower/queued-goal";
        let status =
            std::process::Command::new("git").current_dir(&ws).args(["branch", branch, &base]).status().unwrap();
        assert!(status.success());

        sup.inner
            .append(&gid, EventKind::WorkspacePrepared { workspace: ws.to_string_lossy().into(), base_commit: base })
            .unwrap();
        sup.inner
            .append(&gid, EventKind::Pinned { pin: snap.pin.clone(), files: 1, additions: 1, deletions: 0 })
            .unwrap();
        sup.inner.append(&gid, EventKind::BranchWritten { branch: branch.into(), commit: snap.pin.clone() }).unwrap();
        for step in [Transition::Ratify, Transition::RunStarted, Transition::Submitted, Transition::VerifyStarted] {
            sup.inner.store(|s| s.transition(&gid, step, None, "")).unwrap();
        }
        sup.inner
            .append(
                &gid,
                EventKind::VerifyFinished {
                    pin: snap.pin.clone(),
                    passed: true,
                    env_error: false,
                    contract_version: Some(1),
                    tree: None,
                    inputs: None,
                },
            )
            .unwrap();
        for step in [Transition::VerifyPassed, Transition::Accept] {
            sup.inner.store(|s| s.transition(&gid, step, None, "")).unwrap();
        }
        sup.inner.store(|s| s.enqueue_merge(&gid, &proj.id)).unwrap();
        sup.shutdown().await;
        drop(sup);

        let db = tmp.path().join("tower-home/tower.db");
        for attempt in 0..5 {
            tower_store::Store::open(&db)
                .unwrap()
                .update_merge_queue_status(&gid, tower_core::view::MergeQueueStatus::Retesting, &[])
                .unwrap();

            let sup = start_supervisor(&tmp, sink.clone()).await;
            let before_count = attempt;
            let mut settled = false;
            for _ in 0..200 {
                let retesting = sup
                    .merge_queue(None)
                    .unwrap()
                    .into_iter()
                    .find(|e| e.goal_id == gid)
                    .is_some_and(|e| e.status == tower_core::view::MergeQueueStatus::Retesting);
                let state = sup.goal(&gid).unwrap().summary.state;
                if !retesting && state != LifecycleState::Verifying {
                    settled = true;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            assert!(settled, "attempt {attempt}: still retesting");
            let ran =
                sup.trace(&gid, None, 200).unwrap().into_iter().filter(|e| e.event.name() == "verify_started").count();
            let status = sup.merge_queue(None).unwrap().into_iter().find(|e| e.goal_id == gid).map(|e| e.status);
            let state = sup.goal(&gid).unwrap().summary.state;
            sup.shutdown().await;
            drop(sup);
            assert_eq!(ran, before_count + 1, "attempt {attempt}: re-verification must run on startup");
            assert_eq!(status, Some(tower_core::view::MergeQueueStatus::Ready));
            assert_eq!(state, LifecycleState::Accepted);
        }
    }
}
