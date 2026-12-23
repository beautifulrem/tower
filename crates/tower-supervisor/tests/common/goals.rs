//! Reading a goal, and waiting for it to reach a state.

use std::time::Duration;

use tower_core::view::GoalSummary;
use tower_supervisor::Supervisor;

const STEP: Duration = Duration::from_millis(50);

pub(crate) fn summary(sup: &Supervisor, id: &str) -> GoalSummary {
    sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap()
}

/// The goal once `pred` holds. Panics with its trace when that takes longer than `within`, counted in waits, so a busy
/// machine's slow reads do not use it up.
pub(crate) async fn wait_for(
    sup: &Supervisor,
    id: &str,
    within: Duration,
    pred: impl Fn(&GoalSummary) -> bool,
) -> GoalSummary {
    for _ in 0..within.as_millis() / STEP.as_millis() {
        let g = summary(sup, id);
        if pred(&g) {
            return g;
        }
        tokio::time::sleep(STEP).await;
    }
    panic!(
        "goal never reached the expected state: {:#?}\ntrace: {:#?}",
        summary(sup, id),
        sup.trace(id, None, 80).unwrap()
    );
}
