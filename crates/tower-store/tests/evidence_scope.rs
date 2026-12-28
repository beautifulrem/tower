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
    assert_eq!(s.summary(&id).unwrap().verified_pin.as_deref(), Some("aaa"));

    s.append(&id, ev(json!({"kind": "run_started", "run_no": 2, "purpose": "request_changes"}))).unwrap();
    let summary = s.summary(&id).unwrap();
    assert_eq!(summary.progress.verified, 0, "the agent is changing what was verified");
    assert_eq!(summary.verified_pin, None, "verified_pin cleared on run_started");
    let rec = s.goal(&id).unwrap();
    assert_eq!((rec.verified_pin, rec.verified_version, rec.verified_inputs), (None, None, None));
    let d = s.detail(&id).unwrap();
    assert!(d.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", d.criteria[0].verified);
}

/// Replay A1: starting a new verification on already-verified snapshot P1 clears persisted verification columns
/// so reopening the Store never reports P1 as verified while all criteria are stale.
#[test]
fn verify_started_clears_verified_pin_across_store_reopen() {
    use tower_core::lifecycle::Transition;

    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("tower.db");
    let mut s = Store::open(&db).unwrap();
    let p = s
        .add_project(NewProject {
            name: "web".into(),
            root: "/r/web".into(),
            base_branch: "main".into(),
            test_command: None,
        })
        .unwrap();
    let c = Contract::quick("fix the checkout", Some("pnpm test".into()), Lang::En);
    let id = s.create_goal(NewGoal { project_id: p.id, title: "checkout".into(), contract: c.clone() }).unwrap().id;
    s.append(&id, ev(json!({"kind": "contract_ratified", "contract": c}))).unwrap();
    s.transition(&id, Transition::Ratify, None, "").unwrap();
    s.transition(&id, Transition::RunStarted, None, "").unwrap();
    s.transition(&id, Transition::Submitted, None, "").unwrap();
    s.transition(&id, Transition::VerifyStarted, None, "").unwrap();
    verified(&mut s, &id, "p1", 1, false, &[]);
    s.transition(&id, Transition::VerifyPassed, None, "").unwrap();
    assert_eq!(s.summary(&id).unwrap().verified_pin.as_deref(), Some("p1"));
    assert_eq!(s.summary(&id).unwrap().progress.verified, 1);

    // Re-verification starts on P1 and is interrupted before VerifyFinished.
    s.append(&id, ev(json!({"kind": "verify_started", "pin": "p1", "contract_version": 1}))).unwrap();
    drop(s);

    // Reopen Store from disk.
    let s = Store::open(&db).unwrap();
    let summary = s.summary(&id).unwrap();
    assert_eq!(summary.verified_pin, None, "verified_pin must be cleared on VerifyStarted");
    assert_eq!(summary.progress.verified, 0, "no criteria verified while re-verification is in flight");
    let rec = s.goal(&id).unwrap();
    assert_eq!((rec.verified_pin, rec.verified_version, rec.verified_inputs), (None, None, None));
    let detail = s.detail(&id).unwrap();
    assert!(detail.criteria[0].verified.as_ref().is_some_and(|v| v.stale), "{:?}", detail.criteria[0].verified);
}
