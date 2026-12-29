//! Verification freshness checks (Invariant I2): a snapshot counts as verified
//! only for its exact git pin, current contract version, and verification inputs.

use std::path::Path;

use tower_core::{Lang, tr};
use tower_store::GoalRecord;

use super::read_held_out_digest;
use crate::{Inner, Result, invalid};

pub(crate) fn not_verified(lang: Lang) -> crate::Error {
    invalid(tr!(
        lang,
        "当前快照没有通过验证，请重新验证",
        "The current snapshot has not passed verification; verify again"
    ))
}

pub(crate) fn workspace_changed(lang: Lang) -> crate::Error {
    invalid(tr!(
        lang,
        "工作区在验证之后发生了变化，请重新验证",
        "The workspace changed after verification; verify again"
    ))
}

/// Checks that `pin` is still the live workspace snapshot and was verified for
/// the current contract version and verification inputs (Invariant I2).
pub(crate) async fn ensure_verified(
    inner: &Inner,
    goal: &str,
    rec: GoalRecord,
    ws: &str,
    base: &str,
    pin: &str,
) -> Result<(GoalRecord, bool)> {
    let lang = inner.lang();
    let has_machine = rec.contract.machine_criteria().next().is_some();
    // The held-out tests as they are now, read where they live (F-092): a verification that ran with others has
    // not verified the snapshot for these.
    let rec = if has_machine {
        let holdout = inner.store(|s| s.project(&rec.project_id))?.holdout_files;
        read_held_out_digest(inner, &rec.project_id, &rec.project_root, &holdout).await?;
        inner.store(|s| s.goal(goal))?
    } else {
        rec
    };
    // Verified for this contract as it is now: an amendment since the verification (or a verification an older
    // Tower recorded, with no version) has verified nothing of it, criteria or not (ADR-242). The same for the
    // verification inputs: the setup in effect, the held-out patterns and the held-out tests (F-092).
    let this_contract = rec.verified_version == Some(rec.contract.version);
    let these_inputs = rec.of_these_inputs(rec.verified_inputs.as_deref());
    if !this_contract || !these_inputs || rec.pin.as_deref() != Some(pin) || rec.verified_now() != Some(pin) {
        return Err(not_verified(lang));
    }
    let git = inner.git.clone();
    let (ws2, base2) = (ws.to_string(), base.to_string());
    let now = tokio::task::spawn_blocking(move || git.snapshot(Path::new(&ws2), &base2))
        .await
        .map_err(|e| invalid(e.to_string()))??;
    if now.pin != pin {
        return Err(workspace_changed(lang));
    }
    Ok((rec, has_machine))
}
