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

/// What the engine says it has spent.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Count {
    /// Its running count (none: it cannot price what it spends).
    pub usd: Option<f64>,
    /// Whether the count may leave out a call, when the engine says (the ACP
    /// bridge does; Pi does not). Read when the run stops: a call cut short
    /// then that the engine did not price. At a message end it is the next
    /// call, already sent and priced when it ends.
    pub short: Option<bool>,
}

impl Count {
    pub(super) fn of(stats: &Value) -> Self {
        Self {
            usd: stats.get("cost").and_then(Value::as_f64).filter(|c| c.is_finite()),
            short: stats.get("costPending").and_then(Value::as_bool),
        }
    }
}

/// One run's share of the goal's spend.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Ledger {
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
    /// A call to the model may be under way: one started since the count was
    /// last read at a message or turn end.
    open: bool,
    /// Something this run spent will never be in the engine's count: a call
    /// cut short that the engine did not price.
    lost: bool,
    /// The goal already carries the mark that its spend is not all measured.
    marked: bool,
}

impl Ledger {
    pub(super) fn new(carried: f64) -> Self {
        Self { carried, ..Self::default() }
    }

    /// The engine's count before the run's first message.
    pub(super) fn start(&mut self, base: Option<f64>) {
        self.base = base.filter(|b| b.is_finite());
    }

    /// A message went to the engine, or it started a turn: it may be spending.
    pub(super) fn begin(&mut self) {
        self.open = true;
    }

    /// The engine's count at a message or turn end, which covers every call
    /// that ended. Returns the goal's measured spend.
    pub(super) fn observe(&mut self, count: Count) -> f64 {
        self.checked = true;
        if let Some(c) = count.usd.filter(|c| c.is_finite()) {
            self.measured = true;
            self.spent = self.spent.max(c - self.base.unwrap_or(0.0));
        }
        self.open = false;
        self.total()
    }

    /// The engine's count once it was told to stop (none: it did not answer).
    /// A call it cut short is in the count only if the engine says so (the
    /// bridge, also for a call whose end was read before the stop), or, for
    /// an engine that does not say, if the count grew: an engine prices a call
    /// when it ends, and one cut short may never be.
    pub(super) fn stopped(&mut self, count: Option<Count>) {
        let open = self.open;
        let Some(count) = count else {
            self.lost |= open;
            return;
        };
        let before = self.spent;
        if count.usd.is_some() || open {
            self.observe(count);
        }
        self.lost |= match count.short {
            Some(short) => short,
            None => open && self.spent <= before,
        };
    }

    /// The engine died: a call under way was never priced.
    pub(super) fn crashed(&mut self) {
        self.lost |= self.open;
    }

    /// The goal's measured spend: before this run, and in it.
    pub(super) fn total(&self) -> f64 {
        self.carried + self.spent
    }

    /// The engine was asked and never gave a number, or a call it made was
    /// never priced: this run's spend is not all known.
    pub(super) fn unmeasured(&self) -> bool {
        (self.checked && !self.measured) || self.lost
    }
}

/// Takes the engine's count before the run's first message: the run's spend is
/// what it grows by. The caps are held at the first message end, as for any
/// run: a check before the message would pause the run with its opening
/// message (a rework's failures, the human's notes) unsent and lost.
pub(super) async fn baseline(run: &Run) {
    let base = match run.engine.session_stats().await {
        Ok(stats) => Count::of(&stats).usd,
        Err(_) => None,
    };
    run.flags().ledger.start(base);
}

/// The engine's count may have moved (a message or a turn ended): the goal's
/// spend is brought up to date and held against its caps.
pub(super) async fn check_budget(inner: &Arc<Inner>, run: &Arc<Run>) -> Result<()> {
    let Ok(stats) = run.engine.session_stats().await else { return Ok(()) };
    let total = run.flags().ledger.observe(Count::of(&stats));
    let rec = record(inner, run)?;
    enforce(inner, run, &rec, total);
    Ok(())
}

/// The run is being stopped and its engine was told to stop: what it spent up
/// to there, as far as the engine knows it, is the goal's (F-039, review
/// round 1). Read before the engine's input closes, briefly: an engine that
/// does not answer leaves a call under way unknown.
pub(super) async fn stopped(inner: &Arc<Inner>, run: &Arc<Run>) {
    let stats = tokio::time::timeout(Duration::from_secs(2), run.engine.session_stats()).await;
    let count = stats.ok().and_then(Result::ok).map(|s| Count::of(&s));
    run.flags().ledger.stopped(count);
    if let Err(e) = record(inner, run) {
        tracing::warn!(goal = %run.goal_id, error = %e, "could not record what a stopped run spent");
    }
}

/// The engine died: what a call under way spent is unknown.
pub(super) fn crashed(inner: &Arc<Inner>, run: &Arc<Run>) -> Result<()> {
    run.flags().ledger.crashed();
    record(inner, run).map(|_| ())
}

/// Writes the goal's spend as the run's ledger has it, and the mark when part
/// of it is not measured. Sticky on the goal: what a run did not measure stays
/// unknown in every total after it.
fn record(inner: &Arc<Inner>, run: &Arc<Run>) -> Result<tower_store::GoalRecord> {
    let g = run.goal_id.as_str();
    let (total, mark) = {
        let mut f = run.flags();
        let mark = f.ledger.unmeasured() && !std::mem::replace(&mut f.ledger.marked, true);
        (f.ledger.total(), mark)
    };
    let rec = inner.store(|s| s.goal(g))?;
    if mark {
        inner.append(g, EventKind::CostUpdated { total_usd: total, unmeasured: Some(true) })?;
    } else if (total - rec.cost_usd).abs() > 1e-9 {
        inner.append(g, EventKind::CostUpdated { total_usd: total, unmeasured: None })?;
    }
    Ok(rec)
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
    let (briefed, unopened) = {
        let flags = run.flags();
        (flags.briefed, !flags.opened)
    };
    let ran_ms = u64::try_from(run.started.elapsed().as_millis()).unwrap_or(u64::MAX);
    end_run(inner, &run.goal_id, run.run_no, outcome, briefed, unopened, Some(ran_ms)).await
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
    use super::{Count, Ledger};

    fn usd(c: f64) -> Count {
        Count { usd: Some(c), short: None }
    }

    const NONE: Count = Count { usd: None, short: None };

    #[test]
    fn a_run_adds_only_what_the_engines_count_grew_by() {
        // A resumed Pi session already counted $0.50 of the goal's $0.50.
        let mut l = Ledger::new(0.5);
        l.start(Some(0.5));
        assert!((l.observe(usd(0.75)) - 0.75).abs() < 1e-9);
        // A count that drops (an engine that restarted its count) takes nothing back.
        assert!((l.observe(usd(0.6)) - 0.75).abs() < 1e-9);
        assert!(!l.unmeasured());
    }

    #[test]
    fn a_count_without_a_baseline_is_all_this_runs() {
        let mut l = Ledger::new(1.0);
        l.start(None);
        assert!((l.observe(usd(0.25)) - 1.25).abs() < 1e-9);
    }

    #[test]
    fn a_run_whose_engine_never_gives_a_number_is_unmeasured() {
        let mut l = Ledger::new(0.4);
        l.start(None);
        assert!(!l.unmeasured(), "not asked yet");
        assert!((l.observe(NONE) - 0.4).abs() < 1e-9);
        assert!(l.unmeasured());
        l.observe(usd(f64::NAN));
        assert!(l.unmeasured(), "a count that is not a number is none");
        l.observe(usd(0.1));
        assert!(!l.unmeasured());
    }

    #[test]
    fn a_call_cut_short_is_unknown_unless_the_engine_priced_it() {
        // The bridge says whether its count leaves out the prompt it cut short.
        let mut l = Ledger::new(0.0);
        l.begin();
        l.stopped(Some(Count { usd: Some(0.6), short: Some(true) }));
        assert!((l.total() - 0.6).abs() < 1e-9, "what it had counted is kept");
        assert!(l.unmeasured());
        let mut l = Ledger::new(0.0);
        l.begin();
        l.stopped(Some(Count { usd: Some(0.3), short: Some(false) }));
        assert!((l.total() - 0.3).abs() < 1e-9);
        assert!(!l.unmeasured(), "priced after the cancel");
        // An engine that does not say: a count that grew priced the call; one that did not, did not.
        let mut l = Ledger::new(0.0);
        l.observe(usd(0.2));
        l.begin();
        l.stopped(Some(usd(0.25)));
        assert!(!l.unmeasured());
        let mut l = Ledger::new(0.0);
        l.observe(usd(0.2));
        l.begin();
        l.stopped(Some(usd(0.2)));
        assert!(l.unmeasured());
        // No answer while a call was under way.
        let mut l = Ledger::new(0.0);
        l.begin();
        l.stopped(None);
        assert!(l.unmeasured());
    }

    #[test]
    fn a_run_stopped_between_calls_stays_measured() {
        let mut l = Ledger::new(0.1);
        l.begin();
        l.observe(usd(0.2));
        l.stopped(Some(usd(0.2)));
        assert!(!l.unmeasured());
        l.stopped(None);
        assert!(!l.unmeasured(), "nothing was under way");
        l.crashed();
        assert!(!l.unmeasured());
        assert!((l.total() - 0.3).abs() < 1e-9);
        // Stopped before anything was sent.
        let mut l = Ledger::new(0.0);
        l.stopped(Some(NONE));
        assert!(!l.unmeasured());
    }

    #[test]
    fn a_prompt_already_sent_at_a_message_end_is_not_lost() {
        // The bridge sent a queued note as soon as the prompt before it ended:
        // the count read at that end has the next prompt under way, priced
        // when it ends.
        let mut l = Ledger::new(0.0);
        l.begin();
        l.observe(Count { usd: Some(0.3), short: Some(true) });
        l.begin();
        l.observe(Count { usd: Some(0.6), short: Some(false) });
        assert!(!l.unmeasured());
        assert!((l.total() - 0.6).abs() < 1e-9);
        // Stopped in the middle of the second: the bridge did not price it.
        let mut l = Ledger::new(0.0);
        l.begin();
        l.observe(Count { usd: Some(0.3), short: Some(true) });
        l.begin();
        l.stopped(Some(Count { usd: Some(0.3), short: Some(true) }));
        assert!(l.unmeasured());
        // A cancelled prompt whose end was read before the stop: still unpriced.
        let mut l = Ledger::new(0.0);
        l.begin();
        l.observe(Count { usd: Some(0.3), short: Some(true) });
        l.stopped(Some(Count { usd: Some(0.3), short: Some(true) }));
        assert!(l.unmeasured());
    }

    #[test]
    fn an_engine_that_dies_during_a_call_leaves_it_unknown() {
        let mut l = Ledger::new(0.0);
        l.observe(usd(0.2));
        l.begin();
        l.crashed();
        assert!(l.unmeasured());
    }
}
