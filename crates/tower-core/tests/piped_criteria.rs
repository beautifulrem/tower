//! F-021 (backend evolution WP4): a criterion whose command pipes its
//! output is decided by every command of the pipe (pipefail), and the
//! contract says so when it is written. Public API only, so this runs
//! against the rules as they were and as they are.

use tower_core::contract::{Contract, ContractIssue, Criterion, CriterionKind};
use tower_core::i18n::Lang;

fn contract(command: &str) -> Contract {
    let mut c = Contract::quick("fix it", None, Lang::En);
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "the tests pass".into(),
        kind: CriterionKind::Exec { command: command.into(), timeout_secs: 60 },
    }];
    c
}

fn pipe_warning(command: &str) -> Option<String> {
    contract(command).validate(Lang::En).into_iter().find_map(|i| match i {
        ContractIssue::Warning { message, .. } if message.contains("pipe") => Some(message),
        _ => None,
    })
}

/// F-021: a criterion that pipes its output says, when it is written, that
/// every command of the pipe decides the verdict (pipefail) — and that one
/// that stops reading early makes the writer fail.
#[test]
fn criteria_that_pipe_their_output_are_warned_about() {
    for command in ["npm test | tail -5", "npm test 2>&1 | tail -5", "cargo test |& tee log", "pytest|tail"] {
        let w = pipe_warning(command).unwrap_or_else(|| panic!("{command}: no warning"));
        assert!(w.contains("C1"), "{w}");
    }
    for command in [
        "npm test",
        "npm test || exit 1",
        "npm test && npm run lint",
        "grep -q 'a|b' notes.txt && npm test",
        "node -e \"console.log('a|b')\"",
        "printf '%s\\n' a\\|b",
    ] {
        assert_eq!(pipe_warning(command), None, "{command}");
    }
}
