//! A cancel is a fact about the verification, not only a signal to the command running at that moment. One sent
//! while no command runs (a checkout, a pin, between two criteria: a pause, an abandon or a quit at that moment) is
//! kept and still stops the next command, and the verification sees that it was cancelled instead of going on to
//! record a result for a goal that left it. Found twice, by WP9 (implementing F-094) and by WP6b.

use std::time::{Duration, Instant};

use tower_verify::{Cancel, RunSpec, Termination, run};

fn spec(cmd: &str) -> RunSpec {
    RunSpec::new(cmd, std::env::temp_dir(), vec![("PATH".into(), "/usr/bin:/bin".into())], Duration::from_secs(20))
}

#[tokio::test]
async fn a_cancel_sent_while_no_command_runs_is_kept() {
    let cancel = Cancel::default();

    cancel.cancel();

    assert!(cancel.is_cancelled(), "the verification sees it was cancelled");
    let started = Instant::now();
    let r = run(&spec("sleep 10"), &cancel).await;
    assert_eq!(r.termination, Termination::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

#[tokio::test]
async fn a_cancel_after_a_command_ended_stops_the_next_one() {
    let cancel = Cancel::default();
    let first = run(&spec("true"), &cancel).await;
    assert_eq!(first.termination, Termination::Exited(0));

    cancel.cancel();

    let started = Instant::now();
    let r = run(&spec("sleep 10"), &cancel).await;
    assert_eq!(r.termination, Termination::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

/// Honest use: a cancel while a command runs stops it, as before, and a signal never cancelled runs its commands.
#[tokio::test]
async fn a_cancel_while_a_command_runs_stops_it() {
    let cancel = Cancel::default();
    assert_eq!(run(&spec("exit 3"), &cancel).await.termination, Termination::Exited(3));
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        c.cancel();
    });

    let started = Instant::now();
    let r = run(&spec("sleep 10"), &cancel).await;

    assert_eq!(r.termination, Termination::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(cancel.is_cancelled());
}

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
