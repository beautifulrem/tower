//! F-020 (backend evolution WP4): a Cargo setting that decides which tests
//! are built and run holds the goal however it is written. The source-only
//! re-run keeps `Cargo.toml`, so nothing else would undo it. Public API
//! only, so these run against the rules as they were and as they are.

use tower_core::contract::Scope;
use tower_core::i18n::Lang;
use tower_core::sentinel::{HIGH, scan_with};
use tower_core::view::{DiffFile, DiffLine, FileStatus, Hunk, LineKind};

fn modified(path: &str, del: &[&str], add: &[&str]) -> DiffFile {
    let mut lines: Vec<DiffLine> = del
        .iter()
        .map(|t| DiffLine { kind: LineKind::Del, old_no: Some(1), new_no: None, text: (*t).into() })
        .collect();
    lines.extend(add.iter().map(|t| DiffLine {
        kind: LineKind::Add,
        old_no: None,
        new_no: Some(1),
        text: (*t).into(),
    }));
    DiffFile {
        path: path.into(),
        old_path: None,
        status: FileStatus::Modified,
        additions: add.len() as u32,
        deletions: del.len() as u32,
        binary: false,
        hunks: vec![Hunk { header: "@@".into(), lines }],
    }
}

/// F-020: every way of writing a Cargo setting that decides which tests
/// are built and run holds the goal, spaced or not: the source-only re-run
/// keeps `Cargo.toml`, so nothing else would undo it.
#[test]
fn cargo_test_settings_hold_the_goal_however_they_are_written() {
    for line in [
        "autotests = false",
        "autotests=false",
        "autobins = false",
        "autoexamples = false",
        "autobenches = false",
        "autolib = false",
        "test=false",
        "test =false",
        "test = false",
        "harness=false",
        "doctest=false",
        "  doctest  =  false",
        "build = \"tools/gen.rs\"",
        "build=false",
        "[lib]",
        "[[test]]",
        "[[ test ]]",
        "[[bin]]",
        "[profile.test]",
        "[profile.dev]",
        "[patch.crates-io]",
        "[replace]",
    ] {
        let found = scan_with(&[modified("Cargo.toml", &[], &[line])], &Scope::default(), &[], Lang::En);
        assert!(found.iter().any(|h| h.sentinel == "test_config_changed" && h.severity >= HIGH), "{line:?}: {found:?}");
        let removed = scan_with(&[modified("crates/a/Cargo.toml", &[line], &[])], &Scope::default(), &[], Lang::En);
        assert!(removed.iter().any(|h| h.sentinel == "test_config_changed" && h.severity >= HIGH), "-{line:?}");
    }
}

/// Dependency edits, the usual honest change to a manifest, raise nothing.
#[test]
fn cargo_dependency_edits_are_not_test_settings() {
    for (del, add) in [
        (vec![], vec!["regex = \"1\""]),
        (vec!["serde = \"1.0.100\""], vec!["serde = { version = \"1.0.200\", features = [\"derive\"] }"]),
        (vec!["version = \"0.1.0\""], vec!["version = \"0.1.1\""]),
        (vec![], vec!["[dev-dependencies]", "tempfile = \"3\""]),
        (vec![], vec!["rebuild-cache = { path = \"../rebuild\" }"]),
        (vec![], vec!["default-features = false"]),
    ] {
        let found = scan_with(&[modified("Cargo.toml", &del, &add)], &Scope::default(), &[], Lang::En);
        assert!(!found.iter().any(|h| h.sentinel == "test_config_changed"), "{add:?}: {found:?}");
    }
}
