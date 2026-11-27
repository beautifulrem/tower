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

/// Review round 1 of WP9: a cancel that lands while `run` starts its command
/// (after its first look at the cancel, before it listened for one) was
/// seen by nobody, and the command ran on to its timeout. Swept across the
/// start of a command, every cancel stops it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_while_a_command_starts_still_stops_it() {
    use std::time::{Duration, Instant};
    use tower_verify::{RunSpec, Termination, run};
    let dir = tempfile::tempdir().unwrap();
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    for step in 0..80u64 {
        let cancel = Cancel::default();
        let signal = cancel.clone();
        let delay = Duration::from_micros(step * 50);
        let canceller = std::thread::spawn(move || {
            let t = Instant::now();
            while t.elapsed() < delay {
                std::hint::spin_loop();
            }
            signal.cancel();
        });
        let spec = RunSpec::new("sleep 30", dir.path(), env.clone(), Duration::from_secs(2));
        let r = run(&spec, &cancel).await;
        canceller.join().unwrap();
        assert_eq!(r.termination, Termination::Cancelled, "a cancel {delay:?} into the start was not heard");
    }
}
