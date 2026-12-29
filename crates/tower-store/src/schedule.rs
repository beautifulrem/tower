//! Persistent storage for Scheduled / Overnight Goals (`docs/18` P2.2).

use rusqlite::{OptionalExtension, Row, params};
use tower_core::Millis;
use tower_core::contract::Contract;
use tower_core::view::ScheduledGoal;

use crate::goals::json_col;
use crate::{Result, Store, StoreError, new_id};

#[derive(Debug, Clone)]
pub struct NewScheduledGoal {
    pub project_id: String,
    pub title: String,
    pub cron_expr: String,
    pub contract_template: Contract,
    pub enabled: bool,
    pub next_run_at: Option<Millis>,
    pub unattended_strict: bool,
}

#[derive(Debug, Clone)]
pub struct UpdateScheduledGoal {
    pub title: String,
    pub cron_expr: String,
    pub contract_template: Contract,
    pub unattended_strict: bool,
    pub next_run_at: Option<Millis>,
}

fn row_to_schedule(r: &Row<'_>) -> rusqlite::Result<ScheduledGoal> {
    Ok(ScheduledGoal {
        id: r.get("id")?,
        project_id: r.get("project_id")?,
        title: r.get("title")?,
        cron_expr: r.get("cron_expr")?,
        contract_template: json_col(r, "contract_template")?,
        enabled: r.get("enabled")?,
        last_run_at: r.get("last_run_at")?,
        next_run_at: r.get("next_run_at")?,
        last_goal_id: r.get("last_goal_id")?,
        unattended_strict: r.get("unattended_strict")?,
        created_at: r.get("created_at")?,
    })
}

impl Store {
    pub fn create_scheduled_goal(&mut self, input: NewScheduledGoal) -> Result<ScheduledGoal> {
        self.project(&input.project_id)?;
        let id = new_id("sch");
        let now = self.now();
        self.conn.execute(
            "INSERT INTO scheduled_goals
                (id, project_id, title, cron_expr, contract_template, enabled, next_run_at, unattended_strict, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                input.project_id,
                input.title.trim(),
                input.cron_expr.trim(),
                serde_json::to_string(&input.contract_template)?,
                input.enabled,
                input.next_run_at,
                input.unattended_strict,
                now,
            ],
        )?;
        self.scheduled_goal(&id)
    }

    pub fn scheduled_goal(&self, id: &str) -> Result<ScheduledGoal> {
        self.conn
            .query_row("SELECT * FROM scheduled_goals WHERE id = ?1", [id], row_to_schedule)
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("scheduled goal {id}")))
    }

    pub fn scheduled_goals(&self) -> Result<Vec<ScheduledGoal>> {
        let mut stmt = self.conn.prepare("SELECT * FROM scheduled_goals ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], row_to_schedule)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_scheduled_goal_enabled(
        &mut self,
        id: &str,
        enabled: bool,
        next_run_at: Option<Millis>,
    ) -> Result<ScheduledGoal> {
        let n = self.conn.execute(
            "UPDATE scheduled_goals SET enabled = ?2, next_run_at = ?3 WHERE id = ?1",
            params![id, enabled, next_run_at],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("scheduled goal {id}")));
        }
        self.scheduled_goal(id)
    }

    pub fn delete_scheduled_goal(&mut self, id: &str) -> Result<()> {
        let n = self.conn.execute("DELETE FROM scheduled_goals WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("scheduled goal {id}")));
        }
        Ok(())
    }

    /// Reads the idempotent checkpoint key (`pi-durable` style) for `id` so a
    /// crash/restart within the same cron minute never spawns duplicate goals.
    pub fn schedule_checkpoint(&self, id: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT last_checkpoint FROM scheduled_goals WHERE id = ?1", [id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .flatten())
    }

    /// Atomically claims a schedule checkpoint; returns `false` if this exact
    /// checkpoint was already executed (preventing duplicate unattended runs).
    pub fn claim_schedule_checkpoint(&mut self, id: &str, checkpoint: &str) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE scheduled_goals SET last_checkpoint = ?2
             WHERE id = ?1 AND (last_checkpoint IS NULL OR last_checkpoint != ?2)",
            params![id, checkpoint],
        )?;
        Ok(n > 0)
    }

    /// Gives back a checkpoint whose run never started, so it can be tried
    /// again: the one it replaced (`previous`, say a slot the scheduler
    /// claimed) is claimed again. A checkpoint claimed since is left alone.
    pub fn release_schedule_checkpoint(&mut self, id: &str, checkpoint: &str, previous: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE scheduled_goals SET last_checkpoint = ?3 WHERE id = ?1 AND last_checkpoint = ?2",
            params![id, checkpoint, previous],
        )?;
        Ok(())
    }

    /// Moves a schedule on to its next slot without recording a run (a
    /// launch that failed, a slot claimed earlier that never ran).
    ///
    /// Advances `next_run_at` only when the schedule is still enabled and
    /// matches the `expected_cron_expr` and `expected_next_run_at` that were
    /// processed, so a concurrent schedule edit or disable is never overwritten.
    pub fn set_schedule_next_run(
        &mut self,
        id: &str,
        expected_cron_expr: &str,
        expected_next_run_at: Option<Millis>,
        next_run_at: Option<Millis>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE scheduled_goals
                SET next_run_at = ?4
              WHERE id = ?1
                AND enabled = 1
                AND cron_expr = ?2
                AND next_run_at IS ?3",
            params![id, expected_cron_expr, expected_next_run_at, next_run_at],
        )?;
        Ok(())
    }

    /// Records a launched goal (`last_run_at`, `last_goal_id`) and advances
    /// `next_run_at` only if the schedule is still enabled and matches the
    /// `expected_cron_expr` and `expected_next_run_at` that were processed.
    ///
    /// If the schedule was edited or disabled while the launch was in flight,
    /// the run history is still recorded while the newer `next_run_at` is kept.
    pub fn record_schedule_run(
        &mut self,
        id: &str,
        run_at: Millis,
        expected_cron_expr: &str,
        expected_next_run_at: Option<Millis>,
        next_run_at: Option<Millis>,
        goal_id: &str,
    ) -> Result<ScheduledGoal> {
        self.conn.execute(
            "UPDATE scheduled_goals
                SET last_run_at = ?2,
                    last_goal_id = ?3,
                    next_run_at = CASE
                        WHEN enabled = 1 AND cron_expr = ?4 AND next_run_at IS ?5 THEN ?6
                        ELSE next_run_at
                    END
              WHERE id = ?1",
            params![id, run_at, goal_id, expected_cron_expr, expected_next_run_at, next_run_at],
        )?;
        self.scheduled_goal(id)
    }

    pub fn update_scheduled_goal(&mut self, id: &str, input: UpdateScheduledGoal) -> Result<ScheduledGoal> {
        let n = self.conn.execute(
            "UPDATE scheduled_goals
                SET title = ?2, cron_expr = ?3, contract_template = ?4, unattended_strict = ?5, next_run_at = ?6
              WHERE id = ?1",
            params![
                id,
                input.title.trim(),
                input.cron_expr.trim(),
                serde_json::to_string(&input.contract_template)?,
                input.unattended_strict,
                input.next_run_at,
            ],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("scheduled goal {id}")));
        }
        self.scheduled_goal(id)
    }
}

#[cfg(test)]
mod tests {
    use tower_core::Lang;
    use tower_core::contract::Contract;

    use super::*;
    use crate::NewProject;
    use crate::test_support::store;

    #[test]
    fn update_scheduled_goal_preserves_identity_history_and_enabled_state() {
        let (mut s, _) = store();
        let proj = s
            .add_project(NewProject {
                name: "shop".into(),
                root: "/tmp/shop".into(),
                base_branch: "main".into(),
                test_command: Some("pnpm test".into()),
            })
            .unwrap();
        let created = s
            .create_scheduled_goal(NewScheduledGoal {
                project_id: proj.id.clone(),
                title: "Nightly audit".into(),
                cron_expr: "0 2 * * 1-5".into(),
                contract_template: Contract::quick("Audit deps", Some("pnpm test".into()), Lang::En),
                enabled: true,
                next_run_at: Some(10_000),
                unattended_strict: true,
            })
            .unwrap();
        let ran = s
            .record_schedule_run(&created.id, 5_000, &created.cron_expr, created.next_run_at, Some(20_000), "G-0007")
            .unwrap();
        assert_eq!(ran.last_run_at, Some(5_000));
        assert_eq!(ran.last_goal_id.as_deref(), Some("G-0007"));
        assert_eq!(ran.next_run_at, Some(20_000));

        let updated_contract = Contract::quick("Deep audit", Some("pnpm audit".into()), Lang::En);
        let updated = s
            .update_scheduled_goal(
                &created.id,
                UpdateScheduledGoal {
                    title: "  Weekend audit  ".into(),
                    cron_expr: " 30 4 * * 0 ".into(),
                    contract_template: updated_contract.clone(),
                    unattended_strict: false,
                    next_run_at: Some(99_000),
                },
            )
            .unwrap();

        assert_eq!(updated.id, created.id);
        assert_eq!(updated.project_id, proj.id);
        assert_eq!(updated.created_at, created.created_at);
        assert!(updated.enabled);
        assert_eq!(updated.last_run_at, Some(5_000));
        assert_eq!(updated.last_goal_id.as_deref(), Some("G-0007"));
        assert_eq!(updated.title, "Weekend audit");
        assert_eq!(updated.cron_expr, "30 4 * * 0");
        assert_eq!(updated.contract_template.intent, updated_contract.intent);
        assert!(!updated.unattended_strict);
        assert_eq!(updated.next_run_at, Some(99_000));
    }

    #[test]
    fn update_scheduled_goal_returns_not_found_for_missing_id() {
        let (mut s, _) = store();
        let err = s
            .update_scheduled_goal(
                "sch_missing",
                UpdateScheduledGoal {
                    title: "Audit".into(),
                    cron_expr: "0 2 * * *".into(),
                    contract_template: Contract::quick("Audit", None, Lang::En),
                    unattended_strict: true,
                    next_run_at: None,
                },
            )
            .unwrap_err();
        assert!(matches!(err, StoreError::NotFound(_)), "{err:?}");
    }

    #[test]
    fn stale_completion_preserves_edited_deadline_while_recording_run() {
        let (mut s, _) = store();
        let proj = s
            .add_project(NewProject {
                name: "shop".into(),
                root: "/tmp/shop".into(),
                base_branch: "main".into(),
                test_command: Some("pnpm test".into()),
            })
            .unwrap();
        let contract = Contract::quick("Audit deps", Some("pnpm test".into()), Lang::En);
        let daily_slot = 1_000_000;
        let old_next_daily = 87_400_000;
        let edited_every_min_slot = 1_060_000;

        let old = s
            .create_scheduled_goal(NewScheduledGoal {
                project_id: proj.id,
                title: "Daily audit".into(),
                cron_expr: "0 2 * * *".into(),
                contract_template: contract.clone(),
                enabled: true,
                next_run_at: Some(daily_slot),
                unattended_strict: true,
            })
            .unwrap();

        // While a launch for `old` is in flight, the editor saves every-minute cron + earlier deadline.
        let edited = s
            .update_scheduled_goal(
                &old.id,
                UpdateScheduledGoal {
                    title: "Every minute audit".into(),
                    cron_expr: "* * * * *".into(),
                    contract_template: contract.clone(),
                    unattended_strict: true,
                    next_run_at: Some(edited_every_min_slot),
                },
            )
            .unwrap();
        assert_eq!(edited.next_run_at, Some(edited_every_min_slot));

        // 1. Stale successful launch completion: keeps edited deadline, still records run history.
        let after_run = s
            .record_schedule_run(
                &old.id,
                daily_slot + 500,
                &old.cron_expr,
                old.next_run_at,
                Some(old_next_daily),
                "G-0009",
            )
            .unwrap();
        assert_eq!(after_run.cron_expr, "* * * * *");
        assert_eq!(after_run.next_run_at, Some(edited_every_min_slot));
        assert_eq!(after_run.last_run_at, Some(daily_slot + 500));
        assert_eq!(after_run.last_goal_id.as_deref(), Some("G-0009"));

        // 2. Stale already-claimed / failed-launch completion: keeps edited deadline.
        s.set_schedule_next_run(&old.id, &old.cron_expr, old.next_run_at, Some(old_next_daily)).unwrap();
        let after_fail = s.scheduled_goal(&old.id).unwrap();
        assert_eq!(after_fail.next_run_at, Some(edited_every_min_slot));

        // 3. Same cron expression but newer saved deadline: stale slot still does not overwrite it.
        let re_edited_slot = 1_120_000;
        s.update_scheduled_goal(
            &old.id,
            UpdateScheduledGoal {
                title: "Every minute audit v2".into(),
                cron_expr: "* * * * *".into(),
                contract_template: contract,
                unattended_strict: true,
                next_run_at: Some(re_edited_slot),
            },
        )
        .unwrap();
        s.set_schedule_next_run(&old.id, "* * * * *", Some(edited_every_min_slot), Some(9_999_999)).unwrap();
        assert_eq!(s.scheduled_goal(&old.id).unwrap().next_run_at, Some(re_edited_slot));

        // 4. Matching (cron_expr, next_run_at) on an enabled schedule advances normally.
        let advanced_slot = 1_180_000;
        s.set_schedule_next_run(&old.id, "* * * * *", Some(re_edited_slot), Some(advanced_slot)).unwrap();
        assert_eq!(s.scheduled_goal(&old.id).unwrap().next_run_at, Some(advanced_slot));

        // 5. Disabled during launch: stale completion keeps next_run_at as None while recording run.
        s.set_scheduled_goal_enabled(&old.id, false, None).unwrap();
        let after_disabled = s
            .record_schedule_run(&old.id, daily_slot + 900, "* * * * *", Some(advanced_slot), Some(1_240_000), "G-0010")
            .unwrap();
        assert!(!after_disabled.enabled);
        assert_eq!(after_disabled.next_run_at, None);
        assert_eq!(after_disabled.last_run_at, Some(daily_slot + 900));
        assert_eq!(after_disabled.last_goal_id.as_deref(), Some("G-0010"));
    }
}
