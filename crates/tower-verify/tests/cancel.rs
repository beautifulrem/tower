//! WP9 (found implementing F-094): a cancel is a fact about the verification,
//! not only a signal to the command running at that moment. Sent while no
//! command ran (between two criteria, before the first), it was dropped: the
//! verification went on and judged a goal you had paused.

use tower_verify::Cancel;

#[test]
fn a_cancel_while_no_command_runs_still_holds() {
    let cancel = Cancel::default();
    let seen_by = cancel.clone();
    assert!(!seen_by.is_cancelled());
    cancel.cancel();
    assert!(cancel.is_cancelled(), "the cancel was dropped: no command was running to hear it");
    assert!(seen_by.is_cancelled(), "a clone of the signal did not see the cancel");
}
