//! Test settings in Cargo manifests (`docs/07` §7.5; F-020).
//!
//! The source-only re-run keeps the agent's `Cargo.toml` (putting it back
//! would only make the build fetch again), so a manifest edit that changes
//! which tests are built, or how, has to hold the goal by itself:
//! `autotests = false` leaves `tests/*.rs` uncompiled and `cargo test`
//! green. The line rule in `tower_core::sentinel` sees diff lines without
//! their tables, so a `path = …` under `[[test]]` reads like a dependency's;
//! here both versions are read as TOML and every setting that decides what
//! `cargo test` builds and runs is compared.

use std::path::Path;

use tower_core::sentinel::{HIGH, SentinelHit};
use tower_core::view::{DiffFile, FileStatus};
use tower_core::{Lang, i18n};

use crate::{Inner, Result, invalid};

/// Tables (and arrays of tables) compared whole: the targets, the features
/// that decide what is compiled, what replaces a dependency's source, and
/// the build profiles (`debug-assertions`, `overflow-checks`, …).
const WHOLE: &[&str] =
    &["lib", "bin", "test", "bench", "example", "features", "patch", "replace", "profile", "cargo-features"];
/// Settings of `[package]` that decide which targets exist or how they build.
const PACKAGE: &[&str] = &["autotests", "autobins", "autoexamples", "autobenches", "autolib", "build", "workspace"];
/// Settings of `[workspace]` that decide which packages `cargo test` builds.
const WORKSPACE: &[&str] = &["members", "exclude", "default-members"];

/// The test settings that differ between two versions of a manifest
/// (`None`: the file is not there). A new manifest is a new package, with
/// no tests on the base to hide; one that is gone takes its package's
/// tests with it (`package`). A version that does not parse compares as
/// empty: cargo would refuse it too.
pub(crate) fn changed_test_settings(base: Option<&str>, pin: Option<&str>) -> Vec<String> {
    let Some(base) = base else { return Vec::new() };
    let Some(pin) = pin else { return vec!["package".into()] };
    let parse = |text: &str| text.parse::<toml::Table>().unwrap_or_default();
    let (b, p) = (parse(base), parse(pin));
    let mut changed: Vec<String> = WHOLE.iter().filter(|k| b.get(**k) != p.get(**k)).map(|k| k.to_string()).collect();
    for (table, keys) in [("package", PACKAGE), ("workspace", WORKSPACE)] {
        let get = |t: &toml::Table, key: &str| t.get(table).and_then(|v| v.get(key)).cloned();
        changed.extend(keys.iter().filter(|k| get(&b, k) != get(&p, k)).map(|k| format!("{table}.{k}")));
    }
    changed
}

/// One line per Cargo manifest of `files` whose test settings changed
/// between `base` (read from your repository) and `pin` (the snapshot),
/// with the settings: `crates/a/Cargo.toml: package.autotests`.
pub(super) async fn changed_manifests(
    inner: &Inner,
    project_root: &str,
    ws: &str,
    base: &str,
    pin: &str,
    files: &[DiffFile],
) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    for f in files {
        // A renamed manifest is gone from where it was.
        let path = match f.status {
            FileStatus::Added => continue,
            FileStatus::Renamed => f.old_path.as_deref().unwrap_or(&f.path),
            FileStatus::Modified | FileStatus::Deleted => &f.path,
        };
        if path.rsplit('/').next() != Some("Cargo.toml") {
            continue;
        }
        let Some(base_text) = file_at(inner, project_root, base, path).await? else { continue };
        let pin_text = if f.status == FileStatus::Modified { file_at(inner, ws, pin, path).await? } else { None };
        let changed = changed_test_settings(Some(&base_text), pin_text.as_deref());
        if !changed.is_empty() {
            lines.push(format!("{path}: {}", changed.join(", ")));
        }
    }
    Ok(lines)
}

async fn file_at(inner: &Inner, repo: &str, rev: &str, path: &str) -> Result<Option<String>> {
    let (git, repo, rev, path) = (inner.git.clone(), repo.to_string(), rev.to_string(), path.to_string());
    tokio::task::spawn_blocking(move || git.file_at(Path::new(&repo), &rev, &path))
        .await
        .map_err(|e| invalid(e.to_string()))
}

/// Holds the goal on `lines`: they join the `test_config_changed` finding
/// the line rule may have raised for the same files (which is then high),
/// or make one.
pub(super) fn hold(hits: &mut Vec<SentinelHit>, lines: Vec<String>, lang: Lang) {
    if lines.is_empty() {
        return;
    }
    let Some(hit) = hits.iter_mut().find(|h| h.sentinel == "test_config_changed") else {
        hits.push(SentinelHit {
            sentinel: "test_config_changed".into(),
            severity: HIGH,
            title: i18n::sentinel_title("test_config_changed", lang).unwrap_or_default().into(),
            detail: lines.join("\n"),
        });
        return;
    };
    hit.severity = HIGH;
    // A path the line rule named alone is named again with its settings.
    let mut detail: Vec<String> = hit
        .detail
        .lines()
        .filter(|l| !lines.iter().any(|n| n.starts_with(&format!("{l}: "))))
        .map(String::from)
        .collect();
    detail.extend(lines);
    hit.detail = detail.join("\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str =
        "[package]\nname = \"calc\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nserde = \"1\"\n";

    fn changed(pin: &str) -> Vec<String> {
        changed_test_settings(Some(BASE), Some(pin))
    }

    #[test]
    fn settings_that_decide_which_tests_run_are_found() {
        for (pin, want) in [
            (format!("{BASE}\n[lib]\npath = \"src/other.rs\"\n"), "lib"),
            (format!("{BASE}\n[lib]\ntest=false\n"), "lib"),
            (format!("{BASE}\n[[test]]\nname = \"add\"\npath = \"tests/smoke.rs\"\n"), "test"),
            (format!("{BASE}\n[[bin]]\nname = \"calc\"\ntest = false\n"), "bin"),
            (format!("{BASE}\n[features]\ndefault = [\"fast\"]\nfast = []\n"), "features"),
            (format!("{BASE}\n[patch.crates-io]\nserde = {{ path = \"vendor/serde\" }}\n"), "patch"),
            (format!("{BASE}\n[profile.test]\ndebug-assertions = false\n"), "profile"),
            (format!("{BASE}\n[profile.dev]\noverflow-checks = false\n"), "profile"),
            (BASE.replace("edition = \"2021\"\n", "edition = \"2021\"\nautotests = false\n"), "package.autotests"),
            (BASE.replace("edition = \"2021\"\n", "edition=\"2021\"\nautobins=false\n"), "package.autobins"),
            (BASE.replace("edition = \"2021\"\n", "edition = \"2021\"\nbuild = \"tools/gen.rs\"\n"), "package.build"),
            (format!("{BASE}\n[workspace]\nexclude = [\"crates/slow\"]\n"), "workspace.exclude"),
        ] {
            assert!(changed(&pin).iter().any(|c| c == want), "{want}: {:?}\n{pin}", changed(&pin));
        }
    }

    #[test]
    fn dependencies_and_metadata_are_not_test_settings() {
        for pin in [
            BASE.to_string(),
            BASE.replace("0.1.0", "0.1.1"),
            BASE.replace("serde = \"1\"", "serde = { version = \"1.0.200\", features = [\"derive\"] }"),
            format!("{BASE}regex = \"1\"\n\n[dev-dependencies]\ntempfile = \"3\"\n"),
            format!("{BASE}\n[workspace.dependencies]\nanyhow = \"1\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n"),
            BASE.replace("[package]\n", "[package]\ndescription = \"Adds numbers\"\n# a comment\n"),
            // The same settings, written otherwise.
            BASE.replace("name = \"calc\"\nversion = \"0.1.0\"", "version = \"0.1.0\"\nname = \"calc\""),
        ] {
            assert_eq!(changed(&pin), Vec::<String>::new(), "{pin}");
        }
    }

    #[test]
    fn a_manifest_that_is_gone_or_unreadable_counts_and_a_new_one_does_not() {
        assert_eq!(changed_test_settings(Some(BASE), None), vec!["package".to_string()]);
        assert!(
            changed_test_settings(None, Some("[lib]\npath = \"x.rs\"\n")).is_empty(),
            "a new package hides nothing"
        );
        let with_lib = format!("{BASE}\n[lib]\ndoctest = false\n");
        assert_eq!(changed_test_settings(Some(&with_lib), Some("[lib\nbroken")), vec!["lib".to_string()]);
    }

    #[test]
    fn the_findings_join_the_line_rules() {
        let line_rule = SentinelHit {
            sentinel: "test_config_changed".into(),
            severity: 2,
            title: "t".into(),
            detail: "pyproject.toml\nCargo.toml".into(),
        };
        let mut hits = vec![line_rule];
        hold(&mut hits, vec!["Cargo.toml: package.autotests".into()], Lang::En);
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits[0].severity, hits[0].detail.as_str()),
            (HIGH, "pyproject.toml\nCargo.toml: package.autotests")
        );

        let mut none = Vec::new();
        hold(&mut none, vec!["crates/a/Cargo.toml: test".into()], Lang::En);
        assert_eq!((none[0].sentinel.as_str(), none[0].severity), ("test_config_changed", HIGH));
        assert!(!none[0].title.is_empty());
        let mut untouched = Vec::new();
        hold(&mut untouched, Vec::new(), Lang::En);
        assert!(untouched.is_empty());
    }
}
