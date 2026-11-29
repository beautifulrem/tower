//! What the assertion-identity guard reported on the agent's snapshot
//! (see `guard`).

use tower_core::view::CanaryState;

use super::checks::sentinel_hit;
use super::guard::{self, Coverage, Phase};
use super::{Bench, Exec, Found};
use crate::Result;
use crate::verify::append_hit;

impl Bench<'_> {
    /// The invariant Tower checks while the criteria run: the assertion
    /// entry points and the runners' globals the tests use are the
    /// library's own objects. A break is high severity; a command the
    /// guard cannot cover is said so rather than passed over.
    ///
    /// "Assertions untouched" stands for a criterion only when the guard
    /// reported from that criterion's own runs (F-022): no guard at all, a
    /// runner that never armed it, or a script Tower does not know whose
    /// pass would otherwise read as checked, each say the check did not
    /// cover it.
    pub(super) fn assertion_identity(&self, criteria: &[Exec]) -> Result<Found> {
        let (inner, goal, lang) = (self.inner, self.goal, self.inner.lang());
        let report = self.guard.as_ref().map(|g| g.read(Phase::Pin)).unwrap_or_default();
        let mut found = Vec::new();
        if report.broken() {
            let hit = sentinel_hit("assertions_replaced", report.detail(lang), lang);
            append_hit(inner, goal, &hit)?;
            found.push(hit);
            return Ok(found);
        }
        let intact: Vec<String> = inner
            .store(|s| s.detail(goal))?
            .criteria
            .into_iter()
            .filter(|c| c.canary == Some(CanaryState::Intact))
            .map(|c| c.criterion.id)
            .collect();
        // Honest about coverage: a compiled language has no hook to load a
        // check before the test code, a guarded runner that reported nothing
        // was not checked, and any multi-process run where `finished < started`
        // (at least one armed process exited without submitting its revealed
        // nonce verdict) must be flagged — never masked by another process.
        let incomplete = report.incomplete();
        let mut gaps: Vec<(String, Coverage)> = Vec::new();
        for (c, command, _) in criteria {
            let coverage = guard::coverage(command);
            let (armed, reported) = self.guard.as_ref().map_or((0, 0), |g| g.reported(command));
            let gap = match coverage {
                Coverage::NoHook(_) => true,
                Coverage::Guarded => armed == 0 || report.finished == 0 || incomplete,
                Coverage::Unknown => intact.contains(&c.id) && (armed == 0 || reported < armed),
            };
            // Said as for a runner the guard loads into: it reported no verdict.
            let coverage = if coverage == Coverage::Unknown { Coverage::Guarded } else { coverage };
            if gap && !gaps.iter().any(|(seen, _)| seen == command) {
                gaps.push((command.clone(), coverage));
            }
        }
        if let Some(detail) = guard::unchecked_detail_for(&gaps, report.started, report.finished, lang) {
            let hit = tower_core::sentinel::SentinelHit {
                sentinel: "assertion_identity_unchecked".into(),
                severity: 2,
                title: tower_core::i18n::sentinel_title("assertion_identity_unchecked", lang)
                    .unwrap_or_default()
                    .into(),
                detail,
            };
            append_hit(inner, goal, &hit)?;
            found.push(hit);
        }
        Ok(found)
    }
}
