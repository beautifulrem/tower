//! What the assertion-identity guard reported on the agent's snapshot
//! (see `guard`).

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
    pub(super) fn assertion_identity(&self, criteria: &[Exec]) -> Result<Found> {
        let (inner, goal, lang) = (self.inner, self.goal, self.inner.lang());
        let Some(guard) = &self.guard else { return Ok(Vec::new()) };
        let report = guard.read(Phase::Pin);
        let mut found = Vec::new();
        if report.broken() {
            let hit = sentinel_hit("assertions_replaced", report.detail(lang), lang);
            append_hit(inner, goal, &hit)?;
            found.push(hit);
            return Ok(found);
        }
        // Honest about coverage: a compiled language has no hook to load a
        // check before the test code, a guarded runner that reported nothing
        // was not checked, and any multi-process run where `finished < started`
        // (at least one armed process exited without submitting its revealed
        // nonce verdict) must be flagged — never masked by another process.
        let incomplete = report.incomplete();
        let gaps: Vec<(String, Coverage)> = criteria
            .iter()
            .map(|(_, command, _)| (command.clone(), guard::coverage(command)))
            .filter(|(_, c)| {
                matches!(c, Coverage::NoHook(_)) || (*c == Coverage::Guarded && (report.finished == 0 || incomplete))
            })
            .collect();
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
