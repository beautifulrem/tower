//! Evidence counts only within the scope it was verified in (ADR-242, backend evolution WP3): the contract version,
//! the verification that produced it, the snapshot a human judged, and no run started since.
//!
//! Events are written as JSON, the form the log keeps, so these tests read the same on a Tower whose events have
//! fewer fields (unknown fields are ignored when read) and on one whose events have more.

use serde_json::{Value, json};
use tower_core::EventKind;
use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::i18n::Lang;
use tower_store::{NewGoal, NewProject, Store};

fn ev(v: Value) -> EventKind {
    serde_json::from_value(v).unwrap()
}

/// The key of the verification inputs a verification of this project records (F-092, WP8): no setup, no held-out
/// tests.
fn inputs() -> Value {
    json!(tower_store::inputs::key("", "", &[], None))
}

/// A goal with an executable criterion C1 (`pnpm test`) and a human criterion H1, ratified at version 1.
fn goal() -> (Store, String, Contract) {
    let mut s = Store::open_in_memory().unwrap();
    let p = s
        .add_project(NewProject {
            name: "web".into(),
            root: "/r/web".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let mut c = Contract::quick("fix the checkout", Some("pnpm test".into()), Lang::En);
    c.criteria.push(Criterion { id: "H1".into(), title: "the page looks right".into(), kind: CriterionKind::Human });
    let id = s.create_goal(NewGoal { project_id: p.id, title: "checkout".into(), contract: c.clone() }).unwrap().id;
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    (s, id, c)
}

fn pinned(s: &mut Store, id: &str, pin: &str) {
    s.append(id, ev(json!({"kind": "pinned", "pin": pin, "files": 1, "additions": 1, "deletions": 0}))).unwrap();
}

/// One verification of `pin` at contract `version` whose C1 passed, with `extra` events (findings, a flaky flag on
/// the result) before it finished.
fn verified(s: &mut Store, id: &str, pin: &str, version: u32, flaky: bool, extra: &[Value]) {
    pinned(s, id, pin);
    s.append(id, ev(json!({"kind": "verify_started", "pin": pin, "contract_version": version}))).unwrap();
    s.append(
        id,
        ev(json!({
            "kind": "criterion_result", "criterion": "C1", "pin": pin, "passed": true, "exit_code": 0,
            "duration_ms": 5, "output_tail": "ok", "contract_version": version, "command": "pnpm test",
            "flaky": flaky, "inputs": inputs(),
        })),
    )
    .unwrap();
    for e in extra {
        s.append(id, ev(e.clone())).unwrap();
    }
    s.append(
        id,
        ev(json!({
            "kind": "verify_finished", "pin": pin, "passed": true, "env_error": false, "contract_version": version,
            "inputs": inputs(),
        })),
    )
    .unwrap();
}

fn high_finding() -> Value {
    json!({"kind": "sentinel_hit", "sentinel": "assertions_replaced", "severity": 3, "title": "t", "detail": "d"})
}

/// F-010 (DOM-01, RT-10, PST-03, VER-11): an amendment changes what is being verified. The pass of the old C1
/// (another command) is not the new C1's, and the snapshot is no longer verified for this contract.
#[test]
fn an_amended_contract_does_not_inherit_the_verified_state_of_the_one_before() {
    let (mut s, id, mut c) = goal();
    verified(&mut s, &id, "aaa", 1, false, &[]);
    assert_eq!(s.summary(&id).unwrap().progress.verified, 1, "verified at version 1");
    assert_eq!(s.goal(&id).unwrap().verified_pin.as_deref(), Some("aaa"));

    c.version = 2;
    c.criteria[0].kind =
        CriterionKind::Exec { command: "pnpm test -- --runInBand integration".into(), timeout_secs: 600 };
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();

    let summary = s.summary(&id).unwrap();
    assert_eq!(summary.progress.verified, 0, "C1 at version 2 never ran");
    assert_eq!(summary.verified_pin, None, "the snapshot is not verified for version 2");
    assert_eq!(s.goal(&id).unwrap().verified_pin, None);
    let d = s.detail(&id).unwrap();
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", d.criteria[0].verified);
}

/// F-010, variant C: the contract was amended while a verification ran. That verification judged the contract it
/// read when it started; its finish does not verify the amended one.
#[test]
fn a_verification_of_the_contract_before_an_amendment_does_not_verify_the_amended_one() {
    let (mut s, id, mut c) = goal();
    pinned(&mut s, &id, "aaa");
    s.append(&id, ev(json!({"kind": "verify_started", "pin": "aaa", "contract_version": 1}))).unwrap();
    c.version = 2;
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    s.append(
        &id,
        ev(json!({
            "kind": "criterion_result", "criterion": "C1", "pin": "aaa", "passed": true, "exit_code": 0,
            "duration_ms": 5, "output_tail": "ok", "contract_version": 1, "command": "pnpm test", "inputs": inputs(),
        })),
    )
    .unwrap();
    s.append(
        &id,
        ev(json!({
            "kind": "verify_finished", "pin": "aaa", "passed": true, "env_error": false, "contract_version": 1,
            "inputs": inputs(),
        })),
    )
    .unwrap();

    assert_eq!(s.summary(&id).unwrap().progress.verified, 0);
    assert_eq!(s.goal(&id).unwrap().verified_pin, None);
}

/// F-011 (DOM-03): a human's check is a judgement of one snapshot. After a new snapshot it is not one of this.
#[test]
fn a_human_check_counts_only_on_the_snapshot_it_was_made_on() {
    let (mut s, id, _) = goal();
    pinned(&mut s, &id, "p1");
    s.append(
        &id,
        ev(json!({"kind": "human_check", "criterion": "H1", "checked": true, "pin": "p1", "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.human_done, 1);
    assert!(s.detail(&id).unwrap().criteria[1].human_checked);

    pinned(&mut s, &id, "p2");
    assert_eq!(s.summary(&id).unwrap().progress.human_done, 0, "checked on p1, not on p2");
    assert!(!s.detail(&id).unwrap().criteria[1].human_checked);
}

/// Review of F-011: a human's check is a judgement of one criterion as worded in one contract version. Reworded,
/// or replaced by another criterion that reuses the id (PST-03), on the same snapshot, it has not been judged.
#[test]
fn a_human_check_counts_only_for_the_contract_version_it_was_made_on() {
    let (mut s, id, mut c) = goal();
    pinned(&mut s, &id, "p1");
    s.append(
        &id,
        ev(json!({"kind": "human_check", "criterion": "H1", "checked": true, "pin": "p1", "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.human_done, 1);

    c.version = 2;
    c.criteria[1].title = "the page loads in under a second".into();
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.human_done, 0, "H1 at version 2 is another judgement");
    assert!(!s.detail(&id).unwrap().criteria[1].human_checked);

    // Checked again on the same snapshot, for this version, it counts.
    s.append(
        &id,
        ev(json!({"kind": "human_check", "criterion": "H1", "checked": true, "pin": "p1", "contract_version": 2})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.human_done, 1);
}

/// F-012 (VER-10): verification A on pin P passed with a high finding, so its pass is not evidence. Verifying the
/// same P again (B) forgets A's findings: A's pass must go with them, not be counted as clean while B runs or after
/// B ends early.
#[test]
fn a_pass_counts_only_with_the_findings_of_the_verification_that_produced_it() {
    let (mut s, id, _) = goal();
    verified(&mut s, &id, "ppp", 1, false, &[high_finding()]);
    let p = s.summary(&id).unwrap().progress;
    assert_eq!((p.verified, p.not_evidence), (0, Some(true)), "held by A's finding");

    // B starts on the same content-addressed pin and has produced nothing yet (or ended early).
    s.append(&id, ev(json!({"kind": "verify_started", "pin": "ppp", "contract_version": 1}))).unwrap();
    let p = s.summary(&id).unwrap().progress;
    assert_eq!(p.verified, 0, "A's pass is not B's evidence: {p:?}");
    let d = s.detail(&id).unwrap();
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", d.criteria[0].verified);
}

/// F-013 (VER-04): a criterion that failed once and passed on its rerun keeps that said, also when the held-out
/// tests re-run it in the same verification.
#[test]
fn a_flaky_pass_keeps_its_flag_through_the_verification() {
    let (mut s, id, _) = goal();
    let held_out_rerun = json!({
        "kind": "criterion_result", "criterion": "C1", "pin": "fff", "passed": true, "exit_code": 0,
        "duration_ms": 5, "output_tail": "ok", "held_out": false,
        "held_out_proof": {"ran": [], "not_ran": [], "unprovable": []},
        "contract_version": 1, "command": "pnpm test", "inputs": inputs(),
    });
    verified(&mut s, &id, "fff", 1, true, &[held_out_rerun]);
    let d = s.detail(&id).unwrap();
    assert_eq!(d.criteria[0].verified.as_ref().and_then(|v| v.flaky), Some(true), "{:?}", d.criteria[0].verified);
    let p = d.summary.progress;
    assert_eq!(p.verified, 1);
    assert!(p.qualified.is_some_and(|q| q.flaky), "the pass is counted with its caveat said: {p:?}");
}

/// F-014 (DOM-09): once a run has started after the verification, the workspace is no longer what was verified;
/// the pin only moves at the next snapshot, so the passes must stop counting when the run starts.
#[test]
fn a_run_started_after_the_verification_makes_its_passes_stale() {
    let (mut s, id, _) = goal();
    verified(&mut s, &id, "aaa", 1, false, &[]);
    assert_eq!(s.summary(&id).unwrap().progress.verified, 1);

    s.append(&id, ev(json!({"kind": "run_started", "run_no": 2, "purpose": "request_changes"}))).unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.verified, 0, "the agent is changing what was verified");
    let d = s.detail(&id).unwrap();
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", d.criteria[0].verified);
}

/// A disk-backed goal that completed run 1 with an observed pass on C1 and was verified on snapshot `p1` at contract
/// version 1 (in review). Returning the `TempDir` and path lets tests reopen the store to simulate a restart.
fn observed_and_verified_on_disk() -> (tempfile::TempDir, std::path::PathBuf, Store, String, Contract) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tower.db");
    let mut s = Store::open(&path).unwrap();
    let p = s
        .add_project(NewProject {
            name: "web".into(),
            root: "/r/web".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let mut c = Contract::quick("fix the checkout", Some("pnpm test".into()), Lang::En);
    c.criteria.push(Criterion { id: "H1".into(), title: "the page looks right".into(), kind: CriterionKind::Human });
    let id = s.create_goal(NewGoal { project_id: p.id, title: "checkout".into(), contract: c.clone() }).unwrap().id;
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    s.append(&id, ev(json!({"kind": "run_started", "run_no": 1, "purpose": "start", "start_pin": "p0"}))).unwrap();
    s.append(&id, ev(json!({"kind": "observed", "criterion": "C1", "passed": true}))).unwrap();
    // Active during the run before the submission is pinned.
    assert_eq!(s.summary(&id).unwrap().progress.observed, 1);
    assert!(s.detail(&id).unwrap().criteria[0].observed.as_ref().is_some_and(|o| o.passed));

    s.append(&id, ev(json!({"kind": "submitted", "summary": "done"}))).unwrap();
    s.append(&id, ev(json!({"kind": "run_ended", "run_no": 1, "outcome": "submitted", "end_pin": "p1"}))).unwrap();
    // Verification pins the submission snapshot `p1` produced by run 1; run 1's observation binds to `p1`.
    verified(&mut s, &id, "p1", 1, false, &[]);
    assert_eq!(s.summary(&id).unwrap().progress.observed, 1);
    assert!(s.detail(&id).unwrap().criteria[0].observed.as_ref().is_some_and(|o| o.passed));
    (dir, path, s, id, c)
}

/// An observation produced in run 1 stays active after run 1's submission is pinned, across a restart, and across a
/// re-verification of the same snapshot, until a new snapshot, edit, rollback, amendment, or run supersedes it.
#[test]
fn an_observation_survives_its_own_submission_pin_and_restart_until_superseded() {
    let (_dir, path, mut s, id, _) = observed_and_verified_on_disk();
    // Re-verifying the same snapshot `p1` does not supersede run 1's observation.
    pinned(&mut s, &id, "p1");
    drop(s);

    let mut reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 1);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.as_ref().is_some_and(|o| o.passed));

    // A new snapshot `p2` outside the run that produced the observation supersedes it.
    pinned(&mut reopened, &id, "p2");
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());
}

/// Scenario B (human edit + restart): editing the workspace supersedes prior observations and persists across restart.
#[test]
fn human_edit_supersedes_observations_across_restart() {
    let (_dir, path, mut s, id, _) = observed_and_verified_on_disk();
    s.append(&id, ev(json!({"kind": "human_edited", "files": ["src/checkout.ts"]}))).unwrap();
    pinned(&mut s, &id, "p2");
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());
}

/// Scenario C (rollback + restart): rolling back supersedes prior observations and persists across restart.
#[test]
fn rollback_supersedes_observations_across_restart() {
    let (_dir, path, mut s, id, _) = observed_and_verified_on_disk();
    pinned(&mut s, &id, "p0");
    s.append(&id, ev(json!({"kind": "rolled_back", "run_no": 1, "saved": "p1"}))).unwrap();
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());
}

/// Scenario D (contract amendment + restart): amending the contract supersedes prior observations across restart.
#[test]
fn contract_amendment_supersedes_observations_across_restart() {
    let (_dir, path, mut s, id, mut c) = observed_and_verified_on_disk();
    c.version = 2;
    c.criteria[0].kind = CriterionKind::Exec { command: "pnpm test -- --runInBand".into(), timeout_secs: 600 };
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());
}

/// Scenario E (new run started + restart): starting a new run supersedes prior observations across restart.
#[test]
fn new_run_supersedes_observations_across_restart() {
    let (_dir, path, mut s, id, _) = observed_and_verified_on_disk();
    s.append(&id, ev(json!({"kind": "run_started", "run_no": 2, "purpose": "rework", "start_pin": "p1"}))).unwrap();
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());
}

/// Out-of-order completion replay: a late `Observed` from run N arriving after run N+1 has started must neither
/// become active for run N+1 nor replace run N+1's own observation row, including across a database reopen.
#[test]
fn out_of_order_observation_from_older_run_does_not_replace_current_run_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tower.db");
    let mut s = Store::open(&path).unwrap();
    let p = s
        .add_project(NewProject {
            name: "web".into(),
            root: "/r/web".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let mut c = Contract::quick("fix the checkout", Some("pnpm test".into()), Lang::En);
    c.criteria.push(Criterion { id: "H1".into(), title: "the page looks right".into(), kind: CriterionKind::Human });
    let id = s.create_goal(NewGoal { project_id: p.id, title: "checkout".into(), contract: c.clone() }).unwrap().id;
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();

    // Run 1 starts and ends; run 2 starts before run 1's queued tool completion is appended.
    s.append(&id, ev(json!({"kind": "run_started", "run_no": 1, "purpose": "start", "start_pin": "p0"}))).unwrap();
    s.append(&id, ev(json!({"kind": "run_ended", "run_no": 1, "outcome": "paused", "end_pin": "p1"}))).unwrap();
    s.append(&id, ev(json!({"kind": "run_started", "run_no": 2, "purpose": "rework", "start_pin": "p1"}))).unwrap();

    // Late pass from run 1 arrives while run 2 has not observed C1 yet: must not count for run 2.
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.is_none());

    // Run 2 observes a failing C1; another late pass from run 1 must not overwrite run 2's own row.
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": false, "run_no": 2, "contract_version": 1})),
    )
    .unwrap();
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.as_ref().is_some_and(|o| !o.passed));
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.as_ref().is_some_and(|o| !o.passed));
}

/// First pin different from run-end snapshot replay: if the workspace changed after a run ended at `p1` so the first
/// later `Pinned` records `p2`, run 1's pending observation is superseded instead of bound to `p2`, including after
/// reopening the database.
#[test]
fn first_pin_different_from_run_end_snapshot_supersedes_observation_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tower.db");
    let mut s = Store::open(&path).unwrap();
    let p = s
        .add_project(NewProject {
            name: "web".into(),
            root: "/r/web".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let mut c = Contract::quick("fix the checkout", Some("pnpm test".into()), Lang::En);
    c.criteria.push(Criterion { id: "H1".into(), title: "the page looks right".into(), kind: CriterionKind::Human });
    let id = s.create_goal(NewGoal { project_id: p.id, title: "checkout".into(), contract: c.clone() }).unwrap().id;
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();

    s.append(&id, ev(json!({"kind": "run_started", "run_no": 1, "purpose": "start", "start_pin": "p0"}))).unwrap();
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 1);
    assert!(s.detail(&id).unwrap().criteria[0].observed.as_ref().is_some_and(|o| o.passed));

    s.append(&id, ev(json!({"kind": "submitted", "summary": "done"}))).unwrap();
    s.append(&id, ev(json!({"kind": "run_ended", "run_no": 1, "outcome": "submitted", "end_pin": "p1"}))).unwrap();

    // Workspace changed externally before verification pinned it: first pin is `p2`, not run 1's `end_pin` (`p1`).
    pinned(&mut s, &id, "p2");
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.is_none());
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());
}

/// Ended run without an end snapshot: observations from a run that ended with `end_pin = None` must not count in
/// progress or detail, neither immediately on run end nor when a late completion arrives before or after an unrelated
/// `Pinned` snapshot, including across restart.
#[test]
fn ended_run_without_end_pin_keeps_observations_out_of_progress_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tower.db");
    let mut s = Store::open(&path).unwrap();
    let p = s
        .add_project(NewProject {
            name: "web".into(),
            root: "/r/web".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let mut c = Contract::quick("fix the checkout", Some("pnpm test".into()), Lang::En);
    c.criteria.push(Criterion { id: "H1".into(), title: "the page looks right".into(), kind: CriterionKind::Human });
    let id = s.create_goal(NewGoal { project_id: p.id, title: "checkout".into(), contract: c.clone() }).unwrap().id;
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();

    // Run 1 records an observation while active, then ends with no end_pin (snapshot failed or no workspace).
    s.append(&id, ev(json!({"kind": "run_started", "run_no": 1, "purpose": "start", "start_pin": "p0"}))).unwrap();
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 1);

    s.append(&id, ev(json!({"kind": "run_ended", "run_no": 1, "outcome": "stopped"}))).unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.is_none());

    // A late completion from run 1 arriving with no pin still stays out of progress.
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.is_none());

    // An unrelated pin `p2` arrives, then another late completion from run 1 arrives: must not inherit `g.pin` (`p2`).
    pinned(&mut s, &id, "p2");
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.is_none());
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());
}

/// Late observation after rollback and undo: rolling back invalidates run 1's observation scope, and undoing the
/// rollback brings back `p1` without changing `run_no` or `contract.version`. A late completion with the same run
/// number and version must not replace the row or reactivate the observation, including after restart.
#[test]
fn late_observation_after_rollback_and_undo_stays_invalidated_across_restart() {
    let (_dir, path, mut s, id, _) = observed_and_verified_on_disk();

    // Roll back to `p0`, then undo the rollback so `goals.pin` is `p1` again while `run_no` is still 1.
    pinned(&mut s, &id, "p0");
    s.append(&id, ev(json!({"kind": "human_edited", "files": ["src/checkout.ts"]}))).unwrap();
    s.append(&id, ev(json!({"kind": "rolled_back", "run_no": 1, "saved": "p1"}))).unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.is_none());

    pinned(&mut s, &id, "p1");
    s.append(&id, ev(json!({"kind": "human_edited", "files": ["src/checkout.ts"]}))).unwrap();
    s.append(&id, ev(json!({"kind": "note", "text": "undid rollback", "tower": true, "undid_rollback": true})))
        .unwrap();

    // Late completion with the same run_no=1 and contract_version=1 must stay invalidated.
    s.append(
        &id,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id).unwrap().progress.observed, 0);
    assert!(s.detail(&id).unwrap().criteria[0].observed.is_none());
    drop(s);

    // After restart, the scope remains invalidated and another late completion still cannot reactivate it.
    let mut reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());

    reopened
        .append(
            &id,
            ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
        )
        .unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.is_none());

    // Starting a fresh run 2 opens a new observation scope that counts normally.
    reopened
        .append(&id, ev(json!({"kind": "run_started", "run_no": 2, "purpose": "rework", "start_pin": "p1"})))
        .unwrap();
    reopened
        .append(
            &id,
            ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 2, "contract_version": 1})),
        )
        .unwrap();
    assert_eq!(reopened.summary(&id).unwrap().progress.observed, 1);
    assert!(reopened.detail(&id).unwrap().criteria[0].observed.as_ref().is_some_and(|o| o.passed));
}

/// Delayed observation after a foreign snapshot is pinned: if run 1 ended at `p1` and a foreign snapshot `p2` was
/// pinned before a delayed completion from run 1 arrived, the insert is marked `superseded = 1` so returning to `p1`
/// later cannot reactivate it (including across restart). Conversely, when only the run's own `end_pin` (`p1`) was
/// pinned after `run_ended`, a delayed completion still counts.
#[test]
fn delayed_observation_after_foreign_pin_stays_superseded_even_if_end_pin_restored_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tower.db");
    let mut s = Store::open(&path).unwrap();
    let p = s
        .add_project(NewProject {
            name: "web".into(),
            root: "/r/web".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let mut c = Contract::quick("fix the checkout", Some("pnpm test".into()), Lang::En);
    c.criteria.push(Criterion { id: "H1".into(), title: "the page looks right".into(), kind: CriterionKind::Human });

    // Goal A: foreign pin `p2` intervenes after run 1 ended at `p1`, then `p1` is pinned again.
    let id_a = s
        .create_goal(NewGoal { project_id: p.id.clone(), title: "checkout-a".into(), contract: c.clone() })
        .unwrap()
        .id;
    s.append(&id_a, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    s.append(&id_a, ev(json!({"kind": "run_started", "run_no": 1, "purpose": "start", "start_pin": "p0"}))).unwrap();
    s.append(&id_a, ev(json!({"kind": "submitted", "summary": "done"}))).unwrap();
    s.append(&id_a, ev(json!({"kind": "run_ended", "run_no": 1, "outcome": "submitted", "end_pin": "p1"}))).unwrap();

    // Foreign snapshot `p2` is pinned, then delayed completion from run 1 arrives.
    pinned(&mut s, &id_a, "p2");
    s.append(
        &id_a,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id_a).unwrap().progress.observed, 0);
    assert!(s.detail(&id_a).unwrap().criteria[0].observed.is_none());

    // Even if the workspace is externally restored to `p1` (without HumanEdited/RolledBack), the observation stays superseded.
    pinned(&mut s, &id_a, "p1");
    assert_eq!(s.summary(&id_a).unwrap().progress.observed, 0);
    assert!(s.detail(&id_a).unwrap().criteria[0].observed.is_none());

    // Another delayed completion from run 1 arriving after `p1` was restored also stays superseded.
    s.append(
        &id_a,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id_a).unwrap().progress.observed, 0);
    assert!(s.detail(&id_a).unwrap().criteria[0].observed.is_none());

    // Goal B: only run 1's own submission pin `p1` is pinned after `run_ended`; delayed completion still counts.
    let id_b = s.create_goal(NewGoal { project_id: p.id, title: "checkout-b".into(), contract: c.clone() }).unwrap().id;
    s.append(&id_b, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    s.append(&id_b, ev(json!({"kind": "run_started", "run_no": 1, "purpose": "start", "start_pin": "p0"}))).unwrap();
    s.append(&id_b, ev(json!({"kind": "submitted", "summary": "done"}))).unwrap();
    s.append(&id_b, ev(json!({"kind": "run_ended", "run_no": 1, "outcome": "submitted", "end_pin": "p1"}))).unwrap();
    pinned(&mut s, &id_b, "p1");
    s.append(
        &id_b,
        ev(json!({"kind": "observed", "criterion": "C1", "passed": true, "run_no": 1, "contract_version": 1})),
    )
    .unwrap();
    assert_eq!(s.summary(&id_b).unwrap().progress.observed, 1);
    assert!(s.detail(&id_b).unwrap().criteria[0].observed.as_ref().is_some_and(|o| o.passed));
    drop(s);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.summary(&id_a).unwrap().progress.observed, 0);
    assert!(reopened.detail(&id_a).unwrap().criteria[0].observed.is_none());
    assert_eq!(reopened.summary(&id_b).unwrap().progress.observed, 1);
    assert!(reopened.detail(&id_b).unwrap().criteria[0].observed.as_ref().is_some_and(|o| o.passed));
}
