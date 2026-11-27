//! A cancel is kept until the verification it belongs to ends. One sent while no command runs (a checkout, a pin,
//! between two criteria: a pause, an abandon or a quit at that moment) still stops the next command, and the
//! verification sees that it was cancelled instead of going on to record a result for a goal that left it.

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
