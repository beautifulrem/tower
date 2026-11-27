//! The goal's budget across its runs (F-039): spend and running time add up
//! over every run and resume, and a spend the engine never measured is
//! recorded as unknown, never as $0.
//!
//! An engine reports one running count: Pi the cost of its whole session (a
//! resumed session includes the runs before), the ACP bridge what its process
//! saw. Neither is the goal's spend. Each run therefore takes the count at its
//! start as a baseline and adds only what the count grew by to what the goal
//! had spent before it.

use super::*;

/// One run's share of the goal's spend.
#[derive(Debug, Default, Clone, Copy)]
pub struct Ledger {
    /// The goal's spend before this run.
    carried: f64,
    /// The engine's count when the run started (none: it gave none, taken as 0).
    base: Option<f64>,
    /// What the count grew by since: never less than the most it grew by.
    spent: f64,
    /// The engine was asked for its count at least once this run.
    checked: bool,
    /// It answered with a number at least once this run.
    measured: bool,
    /// The goal already carries the mark that its spend is not all measured.
    marked: bool,
}

impl Ledger {
    pub fn new(carried: f64) -> Self {
        Self { carried, ..Self::default() }
    }

    /// The engine's count before the run's first message.
    pub fn start(&mut self, base: Option<f64>) {
        self.base = base.filter(|b| b.is_finite());
    }

    /// The engine's count now (none: it does not know its cost). Returns the goal's measured spend.
    pub fn observe(&mut self, count: Option<f64>) -> f64 {
        self.checked = true;
        if let Some(c) = count.filter(|c| c.is_finite()) {
            self.measured = true;
            self.spent = self.spent.max(c - self.base.unwrap_or(0.0));
        }
        self.total()
    }

    /// The goal's measured spend: before this run, and in it.
    pub fn total(&self) -> f64 {
        self.carried + self.spent
    }

    /// The engine was asked and never gave a number: this run's spend is unknown.
    pub fn unmeasured(&self) -> bool {
        self.checked && !self.measured
    }
}

/// Takes the engine's count before the run's first message: the run's spend is
/// what it grows by. The caps are held at the first message end, as for any
/// run: a check before the message would pause the run with its opening
/// message (a rework's failures, the human's notes) unsent and lost.
pub(super) async fn baseline(run: &Run) {
    let base = match run.engine.session_stats().await {
        Ok(stats) => stats.get("cost").and_then(Value::as_f64),
        Err(_) => None,
    };
    run.flags().ledger.start(base);
}

/// The engine's count may have moved (a message or a turn ended): the goal's
/// spend is brought up to date and held against its caps.
pub(super) async fn check_budget(inner: &Arc<Inner>, run: &Arc<Run>) -> Result<()> {
    let g = run.goal_id.as_str();
    let Ok(stats) = run.engine.session_stats().await else { return Ok(()) };
    let count = stats.get("cost").and_then(Value::as_f64);
    let (total, mark) = {
        let mut f = run.flags();
        let total = f.ledger.observe(count);
        let mark = f.ledger.unmeasured() && !std::mem::replace(&mut f.ledger.marked, true);
        (total, mark)
    };
    let rec = inner.store(|s| s.goal(g))?;
    if mark {
        // Sticky on the goal: what a run did not measure stays unknown in every total after it.
        inner.append(g, EventKind::CostUpdated { total_usd: total, unmeasured: Some(true) })?;
    } else if (total - rec.cost_usd).abs() > 1e-9 {
        inner.append(g, EventKind::CostUpdated { total_usd: total, unmeasured: None })?;
    }
    enforce(inner, run, &rec, total);
    Ok(())
}

/// Pauses the run (once) when the goal's measured spend reached a cap. Caps act
/// on what was measured: an unknown spend is never taken as under a cap for an
/// automatic rework (`verify`), and the wall-clock cap bounds such a run.
fn enforce(inner: &Arc<Inner>, run: &Arc<Run>, rec: &tower_store::GoalRecord, total: f64) {
    let budget = rec.contract.budget;
    let reason = if total >= budget.hard_usd {
        Some(PauseReason::BudgetHardCap)
    } else if total >= budget.soft_usd {
        Some(PauseReason::BudgetSoftCap)
    } else {
        None
    };
    let Some(reason) = reason else { return };
    let first = {
        let mut f = run.flags();
        f.stopping.is_none()
            && !f.submitted
            && f.blocked_report.is_none()
            && !std::mem::replace(&mut f.over_budget, true)
    };
    if first {
        let inner = inner.clone();
        let g = run.goal_id.clone();
        let detail = tower_core::i18n::PauseNote::Spent { cents: (total * 100.0).round() as u64 }.encode();
        tokio::spawn(async move {
            let r = pause(&inner, &g, reason, &detail).await;
            report(&inner, &g, r).await;
        });
    }
}

/// Ends the run with how long it ran, which adds to the goal's wall clock.
pub(super) async fn end(inner: &Arc<Inner>, run: &Run, outcome: &str) -> Result<()> {
    let briefed = run.flags().briefed;
    let ran_ms = u64::try_from(run.started.elapsed().as_millis()).unwrap_or(u64::MAX);
    end_run(inner, &run.goal_id, run.run_no, outcome, briefed, Some(ran_ms)).await
}

/// How long a run cut short by Tower quitting ran, from its trace: its start to
/// the last thing recorded. None when its end is already recorded (counted then).
pub(crate) fn ran_ms_from_trace(inner: &Inner, goal: &str) -> Option<u64> {
    let started = inner.store(|s| s.last_event(goal, "run_started")).ok().flatten()?;
    let ended = inner.store(|s| s.last_event(goal, "run_ended")).ok().flatten();
    if ended.is_some_and(|e| e.seq > started.seq) {
        return None;
    }
    let last = inner.store(|s| s.trace(goal, None, 1)).ok()?.into_iter().next()?;
    u64::try_from(last.at - started.at).ok()
}

#[cfg(test)]
mod tests {
    use super::Ledger;

    #[test]
    fn a_run_adds_only_what_the_engines_count_grew_by() {
        // A resumed Pi session already counted $0.50 of the goal's $0.50.
        let mut l = Ledger::new(0.5);
        l.start(Some(0.5));
        assert!((l.observe(Some(0.75)) - 0.75).abs() < 1e-9);
        // A count that drops (an engine that restarted its count) takes nothing back.
        assert!((l.observe(Some(0.6)) - 0.75).abs() < 1e-9);
        assert!(!l.unmeasured());
    }

    #[test]
    fn a_count_without_a_baseline_is_all_this_runs() {
        let mut l = Ledger::new(1.0);
        l.start(None);
        assert!((l.observe(Some(0.25)) - 1.25).abs() < 1e-9);
    }

    #[test]
    fn a_run_whose_engine_never_gives_a_number_is_unmeasured() {
        let mut l = Ledger::new(0.4);
        l.start(None);
        assert!(!l.unmeasured(), "not asked yet");
        assert!((l.observe(None) - 0.4).abs() < 1e-9);
        assert!(l.unmeasured());
        l.observe(Some(f64::NAN));
        assert!(l.unmeasured(), "a count that is not a number is none");
        l.observe(Some(0.1));
        assert!(!l.unmeasured());
    }
}
