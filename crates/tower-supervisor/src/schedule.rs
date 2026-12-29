//! Scheduled / overnight goals with lightweight 5-field cron matching and
//! `pi-durable`-inspired idempotent checkpoints (`docs/18` P2.2).
//!
//! Safety invariant: unattended scheduled goals run with `unattended_strict = true`,
//! enforcing `Autonomy::Cautious` so every one-way door or risky command hard-pauses
//! to Needs-You and is never auto-executed or silently replayed on crash/restart.

use std::sync::Arc;
use std::time::Duration;

use tower_core::contract::Autonomy;
use tower_core::view::{GoalSummary, ScheduledGoal};
use tower_core::{Lang, Millis, tr};
use tower_store::{NewScheduledGoal, UpdateScheduledGoal};

use crate::api::{NewGoalInput, NewScheduledGoalInput, UpdateScheduledGoalInput};
use crate::{Inner, Result, Supervisor, invalid};

/// Parsed standard 5-field cron expression (`minute hour dom month dow`, UTC).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CronSchedule {
    minutes: [bool; 60],
    hours: [bool; 24],
    doms: [bool; 32],   // 1..=31
    months: [bool; 13], // 1..=12
    dows: [bool; 7],    // 0..=6 (0 = Sunday)
    dom_wild: bool,
    dow_wild: bool,
}

impl CronSchedule {
    pub(crate) fn parse(expr: &str) -> std::result::Result<Self, String> {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        if fields.len() != 5 {
            return Err("cron expression must have exactly 5 fields: min hour dom month dow".into());
        }
        let minutes = parse_field::<60>(fields[0], 0, 59, false)?;
        let hours = parse_field::<24>(fields[1], 0, 23, false)?;
        let doms = parse_field::<32>(fields[2], 1, 31, false)?;
        let months = parse_field::<13>(fields[3], 1, 12, false)?;
        let dows = parse_field::<7>(fields[4], 0, 7, true)?;
        Ok(Self { minutes, hours, doms, months, dows, dom_wild: fields[2] == "*", dow_wild: fields[4] == "*" })
    }

    fn matches_day(&self, day: u32, dow: u32) -> bool {
        let dom_ok = self.doms[day as usize];
        let dow_ok = self.dows[dow as usize];
        match (self.dom_wild, self.dow_wild) {
            (true, true) => true,
            (true, false) => dow_ok,
            (false, true) => dom_ok,
            // Standard POSIX cron: if both dom and dow are restricted, either match triggers.
            (false, false) => dom_ok || dow_ok,
        }
    }

    /// Whether a UTC Unix timestamp (in whole minutes since epoch) matches.
    #[cfg(test)]
    pub(crate) fn matches_minute(&self, unix_minute: i64) -> bool {
        let dt = utc_from_unix_minute(unix_minute);
        self.minutes[dt.minute as usize]
            && self.hours[dt.hour as usize]
            && self.months[dt.month as usize]
            && self.matches_day(dt.day, dt.dow)
    }

    /// Next matching timestamp strictly after `after_ms`.
    ///
    /// Searches up to 8 calendar years ahead by jumping across months and days
    /// (covering the maximum gap between Gregorian leap days across non-leap
    /// century years such as 2100) without a minute-by-minute scan.
    pub(crate) fn next_after(&self, after_ms: Millis) -> Option<Millis> {
        let first_hour = self.hours.iter().position(|&b| b)? as i64;
        let first_minute = self.minutes.iter().position(|&b| b)? as i64;
        let start_min = after_ms.div_euclid(60_000).checked_add(1)?;
        let start = utc_from_unix_minute(start_min);
        let end_year = start.year.checked_add(8)?;

        for year in start.year..=end_year {
            let month_start = if year == start.year { start.month } else { 1 };
            for month in month_start..=12 {
                if !self.months[month as usize] {
                    continue;
                }
                let dim = days_in_month(year, month);
                let day_start = if year == start.year && month == start.month { start.day } else { 1 };
                for day in day_start..=dim {
                    let days = days_from_civil(year, month, day);
                    let dow = (days + 4).rem_euclid(7) as u32;
                    if !self.matches_day(day, dow) {
                        continue;
                    }
                    if year == start.year && month == start.month && day == start.day {
                        for hour in start.hour..24 {
                            if !self.hours[hour as usize] {
                                continue;
                            }
                            let min_start = if hour == start.hour { start.minute } else { 0 };
                            for minute in min_start..60 {
                                if self.minutes[minute as usize] {
                                    let unix_min = days
                                        .checked_mul(1440)?
                                        .checked_add(i64::from(hour) * 60 + i64::from(minute))?;
                                    return unix_min.checked_mul(60_000);
                                }
                            }
                        }
                    } else {
                        let unix_min = days.checked_mul(1440)?.checked_add(first_hour * 60 + first_minute)?;
                        return unix_min.checked_mul(60_000);
                    }
                }
            }
        }
        None
    }
}

fn parse_field<const N: usize>(
    raw: &str,
    min: usize,
    max: usize,
    wrap_seven_to_zero: bool,
) -> std::result::Result<[bool; N], String> {
    let mut table = [false; N];
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("empty cron segment in `{raw}`"));
        }
        let (range_part, step) = match part.split_once('/') {
            Some((r, s)) => {
                let step = s.parse::<usize>().map_err(|_| format!("invalid step `{s}`"))?;
                if step == 0 {
                    return Err("cron step cannot be 0".into());
                }
                (r, step)
            }
            None => (part, 1),
        };
        let (start, end) = if range_part == "*" {
            (min, if wrap_seven_to_zero { 6 } else { max })
        } else if let Some((a, b)) = range_part.split_once('-') {
            let a = a.parse::<usize>().map_err(|_| format!("invalid cron bound `{a}`"))?;
            let b = b.parse::<usize>().map_err(|_| format!("invalid cron bound `{b}`"))?;
            if a < min || b > max || a > b {
                return Err(format!("cron range `{range_part}` out of {min}..={max}"));
            }
            (a, b)
        } else {
            let v = range_part.parse::<usize>().map_err(|_| format!("invalid cron value `{range_part}`"))?;
            if v < min || v > max {
                return Err(format!("cron value `{v}` out of {min}..={max}"));
            }
            (v, v)
        };
        let mut cur = start;
        while cur <= end {
            let idx = if wrap_seven_to_zero && cur == 7 { 0 } else { cur };
            if idx < N {
                table[idx] = true;
            }
            let Some(next) = cur.checked_add(step) else {
                break;
            };
            cur = next;
        }
    }
    if !table.iter().any(|&b| b) {
        return Err(format!("cron field `{raw}` matches nothing"));
    }
    Ok(table)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UtcMinute {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    dow: u32, // 0 = Sun .. 6 = Sat
}

/// Howard Hinnant's civil-from-days algorithm: zero dependencies, exact proleptic Gregorian UTC.
fn utc_from_unix_minute(unix_minute: i64) -> UtcMinute {
    let days = unix_minute.div_euclid(1440);
    let min_of_day = unix_minute.rem_euclid(1440) as u32;
    let hour = min_of_day / 60;
    let minute = min_of_day % 60;
    // 1970-01-01 was Thursday (4).
    let dow = (days + 4).rem_euclid(7) as u32;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = i64::from(yoe) + era * 400 + i64::from(month <= 2);
    UtcMinute { year, month, day, hour, minute, dow }
}

/// Howard Hinnant's days-from-civil algorithm: exact inverse of `utc_from_unix_minute`'s date part.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64; // [0, 399]
    let m = u64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + u64::from(day) - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe as i64 - 719_468
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Spawns the background scheduler loop (checks due schedules every 30s).
pub(crate) fn spawn_scheduler(inner: Arc<Inner>) {
    let weak = Arc::downgrade(&inner);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        tick.tick().await;
        loop {
            tick.tick().await;
            let Some(inner) = weak.upgrade() else { break };
            if let Err(e) = poll_due_schedules(&inner).await {
                tracing::warn!(error = %e, "scheduled goal poll failed");
            }
        }
    });
}

async fn poll_due_schedules(inner: &Arc<Inner>) -> Result<()> {
    let now = tower_store::system_now();
    let schedules = inner.read_store(|s| s.scheduled_goals())?;
    let sup = Supervisor { inner: inner.clone() };
    for sch in schedules {
        poll_due_schedule_snapshot(inner, &sup, sch, now).await;
    }
    Ok(())
}

async fn poll_due_schedule_snapshot(inner: &Arc<Inner>, sup: &Supervisor, sch: ScheduledGoal, now: Millis) {
    if !sch.enabled {
        return;
    }
    let Some(due_at) = sch.next_run_at.filter(|&next| now >= next) else {
        return;
    };
    let Ok(mut parsed) = CronSchedule::parse(&sch.cron_expr) else {
        return;
    };
    // Idempotent checkpoint keyed by the scheduled minute so crash/restart
    // never triggers duplicate unattended runs (`pi-durable` pattern).
    let slot_min = due_at.div_euclid(60_000);
    let checkpoint = format!("cron:{slot_min}");
    // Reload and revalidate inside the same store closure as the checkpoint claim
    // so an edit, disable, deletion, or manual run after the snapshot cannot launch
    // an obsolete occurrence, while a title/contract-only edit that preserved the
    // due slot still fires with the updated row.
    let claimed_row = match inner.store(|s| {
        let current = match s.scheduled_goal(&sch.id) {
            Ok(c) => c,
            Err(tower_store::StoreError::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        if !current.enabled || current.next_run_at != Some(due_at) {
            return Ok(None);
        }
        let claimed = s.claim_schedule_checkpoint(&current.id, &checkpoint)?;
        Ok(Some((current, claimed)))
    }) {
        Ok(Some(pair)) => pair,
        Ok(None) => return,
        Err(e) => {
            // Still due: the next round tries again; the other schedules do not wait for it (F-061).
            tracing::warn!(schedule = %sch.id, error = %e, "could not claim a scheduled slot");
            return;
        }
    };
    let (current, claimed) = claimed_row;
    if current.cron_expr != sch.cron_expr {
        let Ok(reparsed) = CronSchedule::parse(&current.cron_expr) else {
            return;
        };
        parsed = reparsed;
    }
    let next = parsed.next_after(now);
    if !claimed {
        // This slot was claimed before and the schedule never moved on
        // (Tower stopped mid-launch, or recording the run failed): skip
        // the slot, never run it twice, but keep the schedule alive.
        if let Err(e) =
            inner.store(|s| s.set_schedule_next_run(&current.id, &current.cron_expr, current.next_run_at, next))
        {
            tracing::warn!(schedule = %current.id, error = %e, "could not move a schedule past a claimed slot");
        }
        return;
    }
    match instantiate_scheduled_goal(sup, &current).await {
        Ok(goal) => {
            if let Err(e) = inner.store(|s| {
                s.record_schedule_run(&current.id, now, &current.cron_expr, current.next_run_at, next, &goal.id)
            }) {
                tracing::warn!(schedule = %current.id, goal = %goal.id, error = %e, "could not record a scheduled run");
            }
        }
        Err(e) => {
            tracing::warn!(schedule = %current.id, error = %e, "failed to launch scheduled goal");
            if let Err(e) =
                inner.store(|s| s.set_schedule_next_run(&current.id, &current.cron_expr, current.next_run_at, next))
            {
                tracing::warn!(schedule = %current.id, error = %e, "could not move a schedule past a failed launch");
            }
        }
    }
    inner.recount();
}

async fn instantiate_scheduled_goal(sup: &Supervisor, sch: &ScheduledGoal) -> Result<GoalSummary> {
    sup.create_goal(scheduled_input(sch, true)).await
}

fn scheduled_input(sch: &ScheduledGoal, ratify: bool) -> NewGoalInput {
    let mut contract = sch.contract_template.clone();
    if sch.unattended_strict {
        // Hard-enforce cautious autonomy in unattended mode: one-way doors and
        // non-read-only commands always pause to Needs-You, never auto-execute.
        contract.autonomy = Autonomy::Cautious;
    }
    NewGoalInput { project_id: sch.project_id.clone(), title: sch.title.clone(), contract, ratify }
}

fn validate_cron(expr: &str, lang: Lang) -> Result<CronSchedule> {
    CronSchedule::parse(expr)
        .map_err(|e| invalid(tr!(lang, "无效的 Cron 表达式（{e}）", "Invalid cron expression ({e})")))
}

fn next_run_or_err(cron: &CronSchedule, after_ms: Millis, lang: Lang) -> Result<Millis> {
    cron.next_after(after_ms).ok_or_else(|| {
        invalid(tr!(lang, "Cron 表达式在日历上永远不会匹配任何时间", "Cron expression never matches any calendar date"))
    })
}

impl Supervisor {
    pub fn scheduled_goals(&self) -> Result<Vec<ScheduledGoal>> {
        self.inner.read_store(|s| s.scheduled_goals())
    }

    pub fn create_scheduled_goal(&self, input: NewScheduledGoalInput) -> Result<ScheduledGoal> {
        let lang = self.inner.lang();
        if input.title.trim().is_empty() {
            return Err(invalid(tr!(lang, "定时目标标题不能为空", "Scheduled goal title cannot be empty")));
        }
        let cron = validate_cron(&input.cron_expr, lang)?;
        let now = tower_store::system_now();
        let computed_next = next_run_or_err(&cron, now, lang)?;
        if !input.contract_template.is_ratifiable() {
            return Err(invalid(tr!(lang, "定时目标的合同模板有错误", "Scheduled goal contract template has errors")));
        }
        let next = input.enabled.then_some(computed_next);
        let created = self.inner.store(|s| {
            s.create_scheduled_goal(NewScheduledGoal {
                project_id: input.project_id,
                title: input.title,
                cron_expr: input.cron_expr,
                contract_template: input.contract_template,
                enabled: input.enabled,
                next_run_at: next,
                unattended_strict: input.unattended_strict,
            })
        })?;
        self.inner.recount();
        Ok(created)
    }

    pub fn update_scheduled_goal(&self, id: &str, input: UpdateScheduledGoalInput) -> Result<ScheduledGoal> {
        let lang = self.inner.lang();
        if input.title.trim().is_empty() {
            return Err(invalid(tr!(lang, "定时目标标题不能为空", "Scheduled goal title cannot be empty")));
        }
        let cron = validate_cron(&input.cron_expr, lang)?;
        let now = tower_store::system_now();
        let computed_next = next_run_or_err(&cron, now, lang)?;
        if !input.contract_template.is_ratifiable() {
            return Err(invalid(tr!(lang, "定时目标的合同模板有错误", "Scheduled goal contract template has errors")));
        }
        let updated = self.inner.store(|s| {
            let existing = s.scheduled_goal(id)?;
            let next = if !existing.enabled {
                None
            } else if existing.cron_expr == input.cron_expr.trim() && existing.next_run_at.is_some_and(|due| due <= now)
            {
                existing.next_run_at
            } else {
                Some(computed_next)
            };
            s.update_scheduled_goal(
                id,
                UpdateScheduledGoal {
                    title: input.title,
                    cron_expr: input.cron_expr,
                    contract_template: input.contract_template,
                    unattended_strict: input.unattended_strict,
                    next_run_at: next,
                },
            )
        })?;
        self.inner.recount();
        Ok(updated)
    }

    pub fn toggle_scheduled_goal(&self, id: &str, enabled: bool) -> Result<ScheduledGoal> {
        if !enabled {
            let toggled = self.inner.store(|s| s.set_scheduled_goal_enabled(id, false, None))?;
            self.inner.recount();
            return Ok(toggled);
        }
        let lang = self.inner.lang();
        loop {
            let sch = self.inner.read_store(|s| s.scheduled_goal(id))?;
            let cron = validate_cron(&sch.cron_expr, lang)?;
            let now = tower_store::system_now();
            let computed_next = next_run_or_err(&cron, now, lang)?;
            let updated = self.inner.store(|s| {
                let current = s.scheduled_goal(id)?;
                if current.cron_expr != sch.cron_expr {
                    return Ok(None);
                }
                let next = if current.enabled && current.next_run_at.is_some_and(|due| due <= now) {
                    current.next_run_at
                } else {
                    Some(computed_next)
                };
                s.set_scheduled_goal_enabled(id, true, next).map(Some)
            })?;
            if let Some(updated) = updated {
                self.inner.recount();
                return Ok(updated);
            }
        }
    }

    pub fn delete_scheduled_goal(&self, id: &str) -> Result<()> {
        self.inner.store(|s| s.delete_scheduled_goal(id))?;
        self.inner.recount();
        Ok(())
    }

    /// Manually triggers a scheduled goal immediately. A `manual:<minute>`
    /// checkpoint makes a second press in the same minute (a double click,
    /// the phone and the desktop together) create no second goal.
    pub async fn run_scheduled_goal_now(&self, id: &str) -> Result<GoalSummary> {
        let now = tower_store::system_now();
        let checkpoint = format!("manual:{}", now.div_euclid(60_000));
        // Read the current schedule and claim the manual checkpoint under the same lock
        // so the launched contract and expected deadline match the claimed state.
        let (sch, previous, claimed) = self.inner.store(|s| {
            let sch = s.scheduled_goal(id)?;
            let previous = s.schedule_checkpoint(id)?;
            let claimed = s.claim_schedule_checkpoint(id, &checkpoint)?;
            Ok((sch, previous, claimed))
        })?;
        if !claimed {
            return Err(invalid(tr!(
                self.inner.lang(),
                "这个定时目标刚刚已经运行过，请一分钟后再试",
                "This scheduled goal was just run; try again in a minute"
            )));
        }
        let next =
            sch.enabled.then(|| CronSchedule::parse(&sch.cron_expr).ok().and_then(|c| c.next_after(now))).flatten();
        let draft = match self.create_goal(scheduled_input(&sch, false)).await {
            Ok(goal) => goal,
            Err(e) => {
                // No goal was created: a retry in the same minute may go ahead.
                if let Err(e) =
                    self.inner.store(|s| s.release_schedule_checkpoint(id, &checkpoint, previous.as_deref()))
                {
                    tracing::warn!(schedule = %id, error = %e, "could not release a manual run's checkpoint");
                }
                return Err(e);
            }
        };
        // From here a goal exists, started or not: the minute stays claimed, so a retry makes no second one.
        if let Err(e) =
            self.inner.store(|s| s.record_schedule_run(id, now, &sch.cron_expr, sch.next_run_at, next, &draft.id))
        {
            tracing::warn!(schedule = %id, goal = %draft.id, error = %e, "could not record a manual scheduled run");
        }
        self.inner.recount();
        let ratified = self.ratify(&draft.id).await;
        self.inner.emit_goal_now(&draft.id);
        if let Err(e) = ratified {
            let id = &draft.id;
            return Err(invalid(tr!(
                self.inner.lang(),
                "已创建草稿 {id}，但未能开始：{e}",
                "Created draft {id} but could not start it: {e}"
            )));
        }
        self.inner.store(|s| s.summary(&draft.id))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn cron_parser_matches_standard_5_field_expressions() {
        let nightly = CronSchedule::parse("30 2 * * 1-5").unwrap();
        // 2026-11-23 is Monday (dow=1): 2026-11-23T02:30:00Z
        // Days from 1970-01-01 to 2026-11-23: verify via next_after from 2026-11-23T00:00:00Z.
        let base_ms: i64 = 1_795_392_000_000; // 2026-11-24T00:00:00Z (Tuesday)
        let next = nightly.next_after(base_ms).unwrap();
        let dt = utc_from_unix_minute(next / 60_000);
        assert_eq!((dt.hour, dt.minute), (2, 30));
        assert!((1..=5).contains(&dt.dow));

        let step = CronSchedule::parse("*/15 * * * *").unwrap();
        assert!(step.matches_minute(0));
        assert!(step.matches_minute(15));
        assert!(!step.matches_minute(7));

        assert!(CronSchedule::parse("bad cron").is_err());
        assert!(CronSchedule::parse("61 * * * *").is_err());
        assert!(CronSchedule::parse("*/0 * * * *").is_err());
    }

    pub(crate) async fn supervisor(tmp: &tempfile::TempDir) -> (Supervisor, String) {
        supervisor_with(tmp, Arc::new(crate::NullSink)).await
    }

    /// One whose updates the test sees.
    pub(crate) async fn supervisor_with(tmp: &tempfile::TempDir, sink: Arc<dyn crate::UiSink>) -> (Supervisor, String) {
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        tower_git::Git::default().init_with_commit(&repo, "init").unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        // A ratified goal starts a run: on the scripted engine, never a real one.
        let env = crate::shell_env::ShellEnv::from_pairs([
            ("PATH".to_string(), format!("{}:{}", tmp.path().join("bin").display(), std::env::var("PATH").unwrap())),
            ("HOME".to_string(), home.display().to_string()),
            ("PI_FAKE_SCENARIO".to_string(), "pass".to_string()),
        ]);
        let sup = Supervisor::start(
            crate::Config {
                paths: crate::Paths::new(tmp.path().join("tower-home")),
                extension_source: manifest.join("../../extensions/tower-goal"),
                env: Some(env),
                demo_engine: None,
            },
            sink,
        )
        .await
        .unwrap();
        let fake = manifest.join("tests/fixtures/fake_pi.py").display().to_string();
        sup.save_settings(tower_core::view::Settings { pi_path: fake, language: "en".into(), ..Default::default() })
            .unwrap();
        let p = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        (sup, p.id)
    }

    fn every_minute(sup: &Supervisor, project_id: &str, next_run_at: Option<Millis>) -> ScheduledGoal {
        let contract = tower_core::contract::Contract::quick("nightly", Some("true".into()), Lang::En);
        sup.inner
            .store(|s| {
                s.create_scheduled_goal(NewScheduledGoal {
                    project_id: project_id.into(),
                    title: "nightly".into(),
                    cron_expr: "* * * * *".into(),
                    contract_template: contract,
                    enabled: true,
                    next_run_at,
                    unattended_strict: true,
                })
            })
            .unwrap()
    }

    #[tokio::test]
    async fn a_slot_claimed_by_a_run_that_never_finished_does_not_stop_the_schedule() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        let now = tower_store::system_now();
        let slot = now - 60_000;
        let sch = every_minute(&sup, &pid, Some(slot));
        // An earlier poll claimed the slot, then Tower stopped before the
        // schedule moved on (a crash, or a launch whose result was lost).
        let checkpoint = format!("cron:{}", slot.div_euclid(60_000));
        assert!(sup.inner.store(|s| s.claim_schedule_checkpoint(&sch.id, &checkpoint)).unwrap());

        poll_due_schedules(&sup.inner).await.unwrap();

        let after = sup.inner.store(|s| s.scheduled_goal(&sch.id)).unwrap();
        assert!(after.next_run_at.is_some_and(|n| n > now), "the schedule moves on: {:?}", after.next_run_at);
        assert_eq!(after.last_goal_id, None, "the claimed slot is not run a second time");
        assert!(sup.inner.read_store(|s| s.summaries()).unwrap().is_empty());
    }

    #[tokio::test]
    async fn run_now_pressed_twice_in_a_minute_creates_one_goal() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        let sch = every_minute(&sup, &pid, None);

        let (a, b) = tokio::join!(sup.run_scheduled_goal_now(&sch.id), sup.run_scheduled_goal_now(&sch.id));

        assert_eq!([a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count(), 1, "{a:?} {b:?}");
        assert_eq!(sup.inner.read_store(|s| s.summaries()).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_run_now_whose_goal_was_created_but_not_started_keeps_its_minute() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        // A template that no longer ratifies (saved before a check it now fails): the goal is created as a draft,
        // then cannot start.
        let mut contract = tower_core::contract::Contract::quick("nightly", Some("true".into()), Lang::En);
        contract.criteria.clear();
        contract.intent.clear();
        let sch = sup
            .inner
            .store(|s| {
                s.create_scheduled_goal(NewScheduledGoal {
                    project_id: pid.clone(),
                    title: "nightly".into(),
                    cron_expr: "* * * * *".into(),
                    contract_template: contract,
                    enabled: true,
                    next_run_at: None,
                    unattended_strict: true,
                })
            })
            .unwrap();

        let first = sup.run_scheduled_goal_now(&sch.id).await.unwrap_err().to_string();
        assert!(sup.run_scheduled_goal_now(&sch.id).await.is_err());

        let goals = sup.inner.read_store(|s| s.summaries()).unwrap();
        assert_eq!(goals.len(), 1, "a retry in the same minute creates no second goal");
        // The error says a goal was made, and which, so it isn't taken for a run that made nothing.
        assert!(first.contains(&goals[0].id), "{first}");
        let after = sup.inner.store(|s| s.scheduled_goal(&sch.id)).unwrap();
        assert_eq!(after.last_goal_id.as_deref(), Some(goals[0].id.as_str()), "the run that created it is recorded");
    }

    #[tokio::test]
    async fn a_run_now_that_fails_gives_back_the_slot_the_scheduler_claimed() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        let contract = tower_core::contract::Contract::quick("nightly", Some("true".into()), Lang::En);
        // A title the goal cannot be created with: the launch fails.
        let sch = sup
            .inner
            .store(|s| {
                s.create_scheduled_goal(NewScheduledGoal {
                    project_id: pid.clone(),
                    title: String::new(),
                    cron_expr: "* * * * *".into(),
                    contract_template: contract,
                    enabled: true,
                    next_run_at: None,
                    unattended_strict: true,
                })
            })
            .unwrap();
        sup.inner.store(|s| s.claim_schedule_checkpoint(&sch.id, "cron:42")).unwrap();

        assert!(sup.run_scheduled_goal_now(&sch.id).await.is_err());

        let checkpoint = sup.inner.store(|s| s.schedule_checkpoint(&sch.id)).unwrap();
        assert_eq!(checkpoint.as_deref(), Some("cron:42"), "the scheduler's slot stays claimed");
    }

    #[tokio::test]
    async fn update_scheduled_goal_validates_recomputes_next_run_and_keeps_strict_enforcement() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        let contract = tower_core::contract::Contract::quick("Audit deps", Some("true".into()), Lang::En);
        let created = sup
            .create_scheduled_goal(NewScheduledGoalInput {
                project_id: pid.clone(),
                title: "Nightly audit".into(),
                cron_expr: "0 2 * * 1-5".into(),
                contract_template: contract.clone(),
                enabled: true,
                unattended_strict: true,
            })
            .unwrap();
        sup.inner
            .store(|s| {
                s.record_schedule_run(
                    &created.id,
                    12_345,
                    &created.cron_expr,
                    created.next_run_at,
                    created.next_run_at,
                    "G-0001",
                )
            })
            .unwrap();

        // Rejects empty title, invalid cron, and unratifiable contract template.
        assert!(
            sup.update_scheduled_goal(
                &created.id,
                UpdateScheduledGoalInput {
                    title: "   ".into(),
                    cron_expr: "0 3 * * *".into(),
                    contract_template: contract.clone(),
                    unattended_strict: true,
                },
            )
            .is_err()
        );
        assert!(
            sup.update_scheduled_goal(
                &created.id,
                UpdateScheduledGoalInput {
                    title: "Updated".into(),
                    cron_expr: "not a cron".into(),
                    contract_template: contract.clone(),
                    unattended_strict: true,
                },
            )
            .is_err()
        );
        let mut bad_contract = contract.clone();
        bad_contract.intent.clear();
        assert!(
            sup.update_scheduled_goal(
                &created.id,
                UpdateScheduledGoalInput {
                    title: "Updated".into(),
                    cron_expr: "0 3 * * *".into(),
                    contract_template: bad_contract,
                    unattended_strict: true,
                },
            )
            .is_err()
        );

        // Valid update on enabled schedule recomputes next_run_at and preserves history/id/enabled.
        let mut strict_contract = tower_core::contract::Contract::quick("Deep audit", Some("true".into()), Lang::En);
        strict_contract.autonomy = Autonomy::Autonomous;
        let updated = sup
            .update_scheduled_goal(
                &created.id,
                UpdateScheduledGoalInput {
                    title: "Daily audit".into(),
                    cron_expr: "15 4 * * *".into(),
                    contract_template: strict_contract,
                    unattended_strict: true,
                },
            )
            .unwrap();
        assert_eq!(updated.id, created.id);
        assert!(updated.enabled);
        assert_eq!(updated.last_run_at, Some(12_345));
        assert_eq!(updated.last_goal_id.as_deref(), Some("G-0001"));
        assert_eq!(updated.title, "Daily audit");
        assert_eq!(updated.cron_expr, "15 4 * * *");
        assert_eq!(updated.contract_template.intent, "Deep audit");
        let next = updated.next_run_at.expect("enabled schedule recomputes next_run_at");
        let dt = utc_from_unix_minute(next / 60_000);
        assert_eq!((dt.hour, dt.minute), (4, 15));
        // Unattended strict still forces Cautious autonomy even if template specifies Autonomous.
        assert_eq!(scheduled_input(&updated, true).contract.autonomy, Autonomy::Cautious);

        // Disabled schedule keeps next_run_at as None after edit.
        sup.toggle_scheduled_goal(&created.id, false).unwrap();
        let disabled = sup
            .update_scheduled_goal(
                &created.id,
                UpdateScheduledGoalInput {
                    title: "Paused audit".into(),
                    cron_expr: "0 6 * * *".into(),
                    contract_template: contract,
                    unattended_strict: false,
                },
            )
            .unwrap();
        assert!(!disabled.enabled);
        assert_eq!(disabled.next_run_at, None);
        assert!(!disabled.unattended_strict);
    }

    #[test]
    fn cron_step_addition_does_not_overflow() {
        let sched = CronSchedule::parse(&format!("1/{} * * * *", usize::MAX)).unwrap();
        assert!(sched.minutes[1]);
        assert!(!sched.minutes[0]);
        assert_eq!(sched.minutes.iter().filter(|&&b| b).count(), 1);
    }

    fn utc_ms(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> Millis {
        (days_from_civil(year, month, day) * 1440 + i64::from(hour) * 60 + i64::from(minute)) * 60_000
    }

    #[test]
    fn cron_next_after_handles_leap_day_and_rejects_impossible_dates() {
        let leap_day = CronSchedule::parse("0 0 29 2 *").unwrap();
        // More than 366 days ahead (2026-12-29 -> 2028-02-29).
        assert_eq!(leap_day.next_after(utc_ms(2026, 12, 29, 12, 0)), Some(utc_ms(2028, 2, 29, 0, 0)));
        // Exact match boundary advances 4 years to 2032-02-29.
        assert_eq!(leap_day.next_after(utc_ms(2028, 2, 29, 0, 0)), Some(utc_ms(2032, 2, 29, 0, 0)));
        // Across non-leap century year 2100 advances 8 years (2096-03-01 -> 2104-02-29).
        assert_eq!(leap_day.next_after(utc_ms(2096, 3, 1, 0, 0)), Some(utc_ms(2104, 2, 29, 0, 0)));

        // Impossible calendar dates never match.
        assert_eq!(CronSchedule::parse("0 0 31 2 *").unwrap().next_after(utc_ms(2026, 12, 29, 0, 0)), None);
        assert_eq!(CronSchedule::parse("0 0 30 2 *").unwrap().next_after(utc_ms(2026, 12, 29, 0, 0)), None);
        assert_eq!(CronSchedule::parse("0 0 31 4,6,9,11 *").unwrap().next_after(utc_ms(2026, 12, 29, 0, 0)), None);

        // POSIX OR semantics: restricted dom + dow still matches Mondays in February.
        let feb_monday = CronSchedule::parse("0 0 31 2 1").unwrap();
        assert_eq!(feb_monday.next_after(utc_ms(2026, 12, 29, 0, 0)), Some(utc_ms(2027, 2, 1, 0, 0)));
    }

    #[tokio::test]
    async fn schedule_deadlines_reject_unrunnable_preserve_working_and_support_leap_day() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        let contract = tower_core::contract::Contract::quick("Audit deps", Some("true".into()), Lang::En);

        // Create rejects impossible calendar dates whether enabled or disabled.
        for enabled in [true, false] {
            assert!(
                sup.create_scheduled_goal(NewScheduledGoalInput {
                    project_id: pid.clone(),
                    title: "Impossible".into(),
                    cron_expr: "0 0 31 2 *".into(),
                    contract_template: contract.clone(),
                    enabled,
                    unattended_strict: true,
                })
                .is_err()
            );
        }
        assert!(sup.scheduled_goals().unwrap().is_empty());

        // Create accepts a valid leap-day schedule with a concrete Feb 29 deadline.
        let leap = sup
            .create_scheduled_goal(NewScheduledGoalInput {
                project_id: pid.clone(),
                title: "Leap day audit".into(),
                cron_expr: "0 0 29 2 *".into(),
                contract_template: contract.clone(),
                enabled: true,
                unattended_strict: true,
            })
            .unwrap();
        let leap_dt = utc_from_unix_minute(leap.next_run_at.expect("leap schedule has deadline") / 60_000);
        assert_eq!((leap_dt.month, leap_dt.day, leap_dt.hour, leap_dt.minute), (2, 29, 0, 0));

        // Failed edit to an unrunnable expression preserves the existing expression and deadline.
        let working = sup
            .create_scheduled_goal(NewScheduledGoalInput {
                project_id: pid.clone(),
                title: "Daily audit".into(),
                cron_expr: "0 2 * * *".into(),
                contract_template: contract.clone(),
                enabled: true,
                unattended_strict: true,
            })
            .unwrap();
        assert!(
            sup.update_scheduled_goal(
                &working.id,
                UpdateScheduledGoalInput {
                    title: "Broken".into(),
                    cron_expr: "0 0 31 2 *".into(),
                    contract_template: contract.clone(),
                    unattended_strict: true,
                },
            )
            .is_err()
        );
        let unchanged = sup.inner.read_store(|s| s.scheduled_goal(&working.id)).unwrap();
        assert_eq!(unchanged.title, "Daily audit");
        assert_eq!(unchanged.cron_expr, "0 2 * * *");
        assert_eq!(unchanged.next_run_at, working.next_run_at);
        assert!(unchanged.enabled);

        // Editing to a valid leap-day schedule succeeds with a Feb 29 deadline.
        let edited_leap = sup
            .update_scheduled_goal(
                &working.id,
                UpdateScheduledGoalInput {
                    title: "Leap edit".into(),
                    cron_expr: "0 0 29 2 *".into(),
                    contract_template: contract.clone(),
                    unattended_strict: true,
                },
            )
            .unwrap();
        let edited_dt = utc_from_unix_minute(edited_leap.next_run_at.expect("leap edit has deadline") / 60_000);
        assert_eq!((edited_dt.month, edited_dt.day, edited_dt.hour, edited_dt.minute), (2, 29, 0, 0));

        // Re-enabling a disabled leap-day schedule restores a Feb 29 deadline.
        let paused = sup.toggle_scheduled_goal(&working.id, false).unwrap();
        assert_eq!(paused.next_run_at, None);
        let resumed = sup.toggle_scheduled_goal(&working.id, true).unwrap();
        let resumed_dt = utc_from_unix_minute(resumed.next_run_at.expect("re-enabled leap has deadline") / 60_000);
        assert_eq!((resumed_dt.month, resumed_dt.day, resumed_dt.hour, resumed_dt.minute), (2, 29, 0, 0));

        // Enabling a stored unrunnable schedule is rejected and leaves it disabled.
        let legacy_bad = sup
            .inner
            .store(|s| {
                s.create_scheduled_goal(NewScheduledGoal {
                    project_id: pid.clone(),
                    title: "Legacy impossible".into(),
                    cron_expr: "0 0 31 2 *".into(),
                    contract_template: contract.clone(),
                    enabled: false,
                    next_run_at: None,
                    unattended_strict: true,
                })
            })
            .unwrap();
        assert!(sup.toggle_scheduled_goal(&legacy_bad.id, true).is_err());
        let still_off = sup.inner.read_store(|s| s.scheduled_goal(&legacy_bad.id)).unwrap();
        assert!(!still_off.enabled);
        assert_eq!(still_off.next_run_at, None);

        // Editing title without changing cron preserves an unclaimed due occurrence.
        let due_at = tower_store::system_now() - 60_000;
        let due_sch = sup
            .inner
            .store(|s| {
                s.create_scheduled_goal(NewScheduledGoal {
                    project_id: pid,
                    title: "Due daily".into(),
                    cron_expr: "0 2 * * *".into(),
                    contract_template: contract.clone(),
                    enabled: true,
                    next_run_at: Some(due_at),
                    unattended_strict: true,
                })
            })
            .unwrap();
        let renamed = sup
            .update_scheduled_goal(
                &due_sch.id,
                UpdateScheduledGoalInput {
                    title: "Renamed due daily".into(),
                    cron_expr: "0 2 * * *".into(),
                    contract_template: contract,
                    unattended_strict: true,
                },
            )
            .unwrap();
        assert_eq!(renamed.next_run_at, Some(due_at));
    }

    #[tokio::test]
    async fn poller_revalidates_schedule_atomically_before_claiming_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, pid) = supervisor(&tmp).await;
        let now = tower_store::system_now();
        let due_at = now - 60_000;

        // 1. Edit after snapshot changes cron/contract and moves deadline into the future:
        // poller must neither claim the old slot nor launch the cached contract.
        let edited_sch = every_minute(&sup, &pid, Some(due_at));
        let edited_snapshot = sup.inner.read_store(|s| s.scheduled_goal(&edited_sch.id)).unwrap();
        let new_contract = tower_core::contract::Contract::quick("Updated contract", Some("true".into()), Lang::En);
        let edited = sup
            .update_scheduled_goal(
                &edited_sch.id,
                UpdateScheduledGoalInput {
                    title: "Rescheduled".into(),
                    cron_expr: "0 2 * * *".into(),
                    contract_template: new_contract.clone(),
                    unattended_strict: true,
                },
            )
            .unwrap();
        poll_due_schedule_snapshot(&sup.inner, &sup, edited_snapshot, now).await;
        assert!(sup.inner.read_store(|s| s.summaries()).unwrap().is_empty());
        assert_eq!(sup.inner.read_store(|s| s.schedule_checkpoint(&edited_sch.id)).unwrap(), None);
        assert_eq!(sup.inner.read_store(|s| s.scheduled_goal(&edited_sch.id)).unwrap().next_run_at, edited.next_run_at);

        // 2. Manual run after snapshot advances next_run_at: poller must not double-launch
        // the already-consumed occurrence even though manual:<min> != cron:<slot>.
        let manual_sch = every_minute(&sup, &pid, Some(due_at));
        let manual_snapshot = sup.inner.read_store(|s| s.scheduled_goal(&manual_sch.id)).unwrap();
        let manual_goal = sup.run_scheduled_goal_now(&manual_sch.id).await.unwrap();
        let cp_after_manual = sup.inner.read_store(|s| s.schedule_checkpoint(&manual_sch.id)).unwrap();
        poll_due_schedule_snapshot(&sup.inner, &sup, manual_snapshot, now).await;
        let goals = sup.inner.read_store(|s| s.summaries()).unwrap();
        assert_eq!(goals.len(), 1, "manual run must not be duplicated by stale poller snapshot");
        assert_eq!(goals[0].id, manual_goal.id);
        assert_eq!(
            sup.inner.read_store(|s| s.schedule_checkpoint(&manual_sch.id)).unwrap(),
            cp_after_manual,
            "stale poller must not overwrite manual checkpoint with cron:<slot>"
        );

        // 3. Title/contract-only edit after snapshot preserves the due slot: poller still
        // fires the occurrence, using the updated title and contract from the current row.
        let title_sch = every_minute(&sup, &pid, Some(due_at));
        let title_snapshot = sup.inner.read_store(|s| s.scheduled_goal(&title_sch.id)).unwrap();
        sup.update_scheduled_goal(
            &title_sch.id,
            UpdateScheduledGoalInput {
                title: "Fresh title".into(),
                cron_expr: "* * * * *".into(),
                contract_template: new_contract,
                unattended_strict: true,
            },
        )
        .unwrap();
        poll_due_schedule_snapshot(&sup.inner, &sup, title_snapshot, now).await;
        let goals = sup.inner.read_store(|s| s.summaries()).unwrap();
        assert_eq!(goals.len(), 2);
        let launched = goals.iter().find(|g| g.id != manual_goal.id).expect("due schedule launched");
        assert_eq!(launched.title, "Fresh title");
        let after_title = sup.inner.read_store(|s| s.scheduled_goal(&title_sch.id)).unwrap();
        assert_eq!(after_title.last_goal_id.as_deref(), Some(launched.id.as_str()));
        assert!(after_title.next_run_at.is_some_and(|n| n > now));

        // 4. Disabled after snapshot: poller must not claim or launch.
        let disabled_sch = every_minute(&sup, &pid, Some(due_at));
        let disabled_snapshot = sup.inner.read_store(|s| s.scheduled_goal(&disabled_sch.id)).unwrap();
        sup.toggle_scheduled_goal(&disabled_sch.id, false).unwrap();
        poll_due_schedule_snapshot(&sup.inner, &sup, disabled_snapshot, now).await;
        assert_eq!(sup.inner.read_store(|s| s.summaries()).unwrap().len(), 2);
        assert_eq!(sup.inner.read_store(|s| s.schedule_checkpoint(&disabled_sch.id)).unwrap(), None);
    }
}
