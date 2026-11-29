//! Test settings in Cargo manifests (`docs/07` §7.5; F-020).
//!
//! The source-only re-run keeps the agent's `Cargo.toml` (putting it back
//! would only make the build fetch again), so a manifest edit that changes
//! which tests are built, or how, has to hold the goal by itself:
//! `autotests = false` leaves `tests/*.rs` uncompiled and `cargo test`
//! green. The line rule in `tower_core::sentinel` sees diff lines without
//! their tables, so a `path = …` under `[[test]]` reads like a dependency's;
//! here both versions are read as TOML and every setting that decides what
//! `cargo test` builds and runs is compared. What only adds (a binary of its
//! own file, a feature that neither `default` nor the package's
//! dev-dependency on itself turns on, a workspace member) is not a test
//! setting, and for a manifest read whole on both sides this reading
//! replaces the line rule's. That dependency is read with the
//! `[workspace.dependencies]` entry it inherits from the same manifest; one
//! inherited from a root elsewhere leaves the manifest not read whole and
//! makes any feature added beside it count. That root's entry, a renamed
//! dependency resolved there, and another manifest asking for the feature
//! are not read here.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use toml::{Table, Value};
use tower_core::sentinel::{HIGH, SentinelHit};
use tower_core::view::{DiffFile, FileStatus};
use tower_core::{Lang, i18n};

use crate::{Inner, Result, invalid};

/// Tables (and arrays of tables) compared whole: the library and the test
/// targets (a new `[[test]]` may take the name of a test cargo found by
/// itself), what replaces a dependency's source, and unstable features.
const WHOLE: &[&str] = &["lib", "test", "patch", "replace", "cargo-features"];
/// Targets compared one by one, by name, with the `[package]` setting that
/// turns their discovery off.
const TARGETS: &[(&str, &str)] = &[("bin", "autobins"), ("example", "autoexamples"), ("bench", "autobenches")];
/// Besides its file (`path`), what decides whether a target's tests are
/// built and run.
const TARGET_TESTS: &[&str] = &["test", "harness", "doctest", "required-features"];
/// Profile settings a test can observe, wherever they are in a profile (its
/// per-package overrides too); `lto` or `opt-level` it cannot.
const PROFILE_KEYS: &[&str] = &["debug-assertions", "overflow-checks", "inherits", "rustflags"];
/// Settings of `[package]` that decide which targets exist or how they build.
const PACKAGE: &[&str] = &["autotests", "autobins", "autoexamples", "autobenches", "autolib", "build", "workspace"];

/// The test settings that differ between two versions of a manifest
/// (`None`: the file is not there). A new manifest is a new package, with
/// no tests on the base to hide; one that is gone, or no package any more,
/// takes its package's tests with it (`package`). A version that does not parse compares as
/// empty: cargo would refuse it too. `at_base` says whether a file (from
/// the manifest's directory) is at the base, for the targets the pin adds
/// ([`files_to_look_up`] lists the ones it is asked about).
pub(crate) fn changed_test_settings(
    base: Option<&str>,
    pin: Option<&str>,
    at_base: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let Some(base) = base else { return Vec::new() };
    let Some(pin) = pin else { return vec!["package".into()] };
    let parse = |text: &str| text.parse::<Table>().unwrap_or_default();
    let (b, p) = (parse(base), parse(pin));
    let mut changed: Vec<String> = WHOLE.iter().filter(|k| b.get(**k) != p.get(**k)).map(|k| k.to_string()).collect();
    for (kind, auto) in TARGETS {
        if targets_changed(&b, &p, kind, auto, at_base) {
            changed.push(kind.to_string());
        }
    }
    if features_changed(&b, &p) {
        changed.push("features".into());
    }
    if profile_settings(&b) != profile_settings(&p) {
        changed.push("profile".into());
    }
    // A root that is a package no more (a virtual workspace) takes its tests away.
    if package(&b).is_some() && package(&p).is_none() {
        changed.push("package".into());
    }
    let setting = |t: &Table, key: &str| package(t).and_then(|v| v.get(key)).cloned();
    changed.extend(PACKAGE.iter().filter(|k| setting(&b, k) != setting(&p, k)).map(|k| format!("package.{k}")));
    // Members gone, members newly excluded, or fewer that `cargo test` builds.
    let list = |t: &Table, key: &str| -> Option<BTreeSet<String>> {
        let items = t.get("workspace")?.get(key)?.as_array()?;
        Some(items.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).collect())
    };
    let all = |t: &Table, key: &str| list(t, key).unwrap_or_default();
    if !all(&b, "members").is_subset(&all(&p, "members")) {
        changed.push("workspace.members".into());
    }
    if !all(&p, "exclude").is_subset(&all(&b, "exclude")) {
        changed.push("workspace.exclude".into());
    }
    // With no `default-members`, cargo tests the root package alone, or
    // every member of a virtual root (all it had, and more).
    let fewer = match (list(&b, "default-members"), list(&p, "default-members")) {
        (was, Some(now)) => was.is_none_or(|was| !was.is_subset(&now)),
        (Some(was), None) => package(&p).is_some() && was.iter().any(|m| !normal(m).is_empty()),
        (None, None) => false,
    };
    if fewer {
        changed.push("workspace.default-members".into());
    }
    changed
}

/// The files [`changed_test_settings`] asks `at_base` about: where cargo
/// would find each target the pin adds by itself, and where it points.
pub(crate) fn files_to_look_up(base: &str, pin: &str) -> Vec<String> {
    let (Ok(b), Ok(p)) = (base.parse::<Table>(), pin.parse::<Table>()) else { return Vec::new() };
    let mut paths = Vec::new();
    for (kind, _) in TARGETS {
        let known = targets(&b, kind);
        for (name, t) in targets(&p, kind).into_iter().filter(|(n, _)| !known.contains_key(n)) {
            paths.extend(found_by_cargo(&p, kind, &name));
            paths.extend(t.get("path").and_then(Value::as_str).map(normal));
        }
    }
    paths
}

/// Whether the `kind` targets changed in a way that may leave a test out:
/// one is gone or renamed, its file or test settings changed, discovery
/// was turned off (in edition 2015 the first explicit target does that),
/// or a new one takes the place of one cargo found by itself (its name,
/// another file) or of a file at the base with settings of its own.
fn targets_changed(b: &Table, p: &Table, kind: &str, auto: &str, at_base: &dyn Fn(&str) -> bool) -> bool {
    let (was, now) = (targets(b, kind), targets(p, kind));
    let altered = was.iter().any(|(name, w)| {
        now.get(name).is_none_or(|n| ["path"].iter().chain(TARGET_TESTS).any(|k| w.get(*k) != n.get(*k)))
    });
    let off = discovers(b, auto, was.len()) && !discovers(p, auto, now.len());
    let replaces = now.iter().filter(|(name, _)| !was.contains_key(*name)).any(|(name, t)| {
        let found: Vec<String> = found_by_cargo(p, kind, name).into_iter().filter(|f| at_base(f)).collect();
        let path = t.get("path").and_then(Value::as_str).map(normal);
        let shadows = path.as_ref().is_some_and(|own| found.iter().any(|f| f != own));
        let file = path.or_else(|| found.first().cloned());
        let settings = TARGET_TESTS.iter().any(|k| t.contains_key(*k));
        // A path that leaves the package or starts at `/` may name any file.
        let anywhere = |f: &str| f.starts_with('/') || f.split('/').any(|c| c == "..");
        shadows || settings && file.is_some_and(|f| anywhere(&f) || at_base(&f))
    });
    altered || off || replaces
}

/// The explicit targets of `kind`, by name (by position when unnamed).
fn targets<'a>(t: &'a Table, kind: &str) -> BTreeMap<String, &'a Table> {
    let Some(items) = t.get(kind).and_then(Value::as_array) else { return BTreeMap::new() };
    items
        .iter()
        .enumerate()
        .filter_map(|(i, v)| {
            v.as_table().map(|t| (t.get("name").and_then(Value::as_str).map_or(format!("#{i}"), String::from), t))
        })
        .collect()
}

/// The package's table: `[package]`, or `[project]`, the old name cargo
/// still reads (with a warning) when there is no `[package]`.
fn package(t: &Table) -> Option<&Value> {
    t.get("package").or_else(|| t.get("project"))
}

/// Where cargo finds a `kind` target called `name` by itself.
fn found_by_cargo(t: &Table, kind: &str, name: &str) -> Vec<String> {
    let dir = match kind {
        "bin" => "src/bin",
        "example" => "examples",
        _ => "benches",
    };
    let own = package(t).and_then(|p| p.get("name")).and_then(Value::as_str);
    let main = (kind == "bin" && own == Some(name)).then(|| "src/main.rs".to_string());
    main.into_iter().chain([format!("{dir}/{name}.rs"), format!("{dir}/{name}/main.rs")]).collect()
}

/// A target's path as cargo compares it (`./src//main.rs` is `src/main.rs`).
fn normal(path: &str) -> String {
    let parts = Path::new(path).components().filter(|c| !matches!(c, std::path::Component::CurDir));
    parts.collect::<std::path::PathBuf>().to_string_lossy().into_owned()
}

/// Whether cargo looks for targets of a kind by itself: the setting, or by
/// default, except in edition 2015 (with no edition given too) once one is
/// declared. An inherited edition (`edition.workspace`) is a later one.
fn discovers(t: &Table, auto: &str, declared: usize) -> bool {
    let package = package(t);
    if let Some(on) = package.and_then(|p| p.get(auto)).and_then(Value::as_bool) {
        return on;
    }
    let edition = package.and_then(|p| p.get("edition"));
    declared == 0 || edition.is_some_and(|e| e.as_str() != Some("2015"))
}

fn features(t: &Table) -> Table {
    t.get("features").and_then(Value::as_table).cloned().unwrap_or_default()
}

/// Whether the features `cargo test` builds with may differ: a feature that
/// was there changed or is gone, what `default` turns on, the package's
/// dev-dependencies on itself, or what they turn on. `default` and those
/// dependencies are compared each by itself: `cargo test
/// --no-default-features` builds with the second alone (F-102). Next to
/// one that inherits from a root elsewhere, which may turn on any feature,
/// a new feature counts too.
fn features_changed(b: &Table, p: &Table) -> bool {
    let (fb, fp) = (features(b), features(p));
    let (db, dp) = (self_dev_dependencies(b), self_dev_dependencies(p));
    let asked = |deps: &BTreeMap<String, SelfDev>| deps.values().flat_map(SelfDev::features).collect::<Vec<_>>();
    let unread = dp.values().any(|d| d.elsewhere);
    fb.iter().any(|(k, v)| fp.get(k) != Some(v))
        || unread && fp.keys().any(|k| !fb.contains_key(k))
        || turned_on(&fb, vec!["default".into()]) != turned_on(&fp, vec!["default".into()])
        || db != dp
        || turned_on(&fb, asked(&db)) != turned_on(&fp, asked(&dp))
}

/// What `names` turn on, followed through the features they name.
fn turned_on(features: &Table, names: Vec<String>) -> BTreeSet<String> {
    let mut next = names;
    let mut on = BTreeSet::new();
    while let Some(name) = next.pop() {
        if on.insert(name.clone()) {
            let list = features.get(&name).and_then(Value::as_array).into_iter().flatten();
            next.extend(list.filter_map(Value::as_str).map(String::from));
        }
    }
    on
}

/// A dev-dependency of the package on itself as cargo is given it: the
/// entry, the `[workspace.dependencies]` entry it inherits (`workspace =
/// true`) when that is in this manifest, and whether it inherits from a
/// workspace root in another manifest instead.
#[derive(PartialEq)]
struct SelfDev<'a> {
    entry: &'a Value,
    inherited: Option<&'a Value>,
    elsewhere: bool,
}

impl SelfDev<'_> {
    /// The features it asks for, its own and the inherited entry's.
    fn features(&self) -> impl Iterator<Item = String> + '_ {
        let lists = [Some(self.entry), self.inherited].into_iter().flatten().filter_map(|v| v.get("features"));
        lists.filter_map(Value::as_array).flatten().filter_map(Value::as_str).map(String::from)
    }
}

/// The package's dev-dependencies on itself, by where they are
/// (`dev-dependencies.calc`, `target.cfg(unix).dev-dependencies.me`): an
/// entry that, itself or through the entry it inherits, names the package
/// (by its key or `package`) or points at its own directory. They are
/// compared whole, inherited entry and all, so whatever cargo makes of
/// features added on top of an inherited entry, of `default-features` or of
/// a rename, a change shows.
fn self_dev_dependencies(t: &Table) -> BTreeMap<String, SelfDev<'_>> {
    let own = package(t).and_then(|p| p.get("name")).and_then(Value::as_str);
    // A manifest with `[workspace]` is its workspace's root: what its entries inherit is here.
    let root = t.get("workspace");
    let shared = root.and_then(|w| w.get("dependencies"));
    let mut scopes = vec![(String::new(), t)];
    if let Some(platforms) = t.get("target").and_then(Value::as_table) {
        scopes.extend(platforms.iter().filter_map(|(cfg, v)| Some((format!("target.{cfg}."), v.as_table()?))));
    }
    let mut found = BTreeMap::new();
    for (at, scope) in scopes {
        for table in ["dev-dependencies", "dev_dependencies"] {
            for (key, entry) in scope.get(table).and_then(Value::as_table).into_iter().flatten() {
                let inherits = entry.get("workspace").and_then(Value::as_bool) == Some(true);
                let inherited = shared.filter(|_| inherits).and_then(|s| s.get(key));
                let text = |k: &str| entry.get(k).or_else(|| inherited?.get(k)).and_then(Value::as_str);
                if own == Some(text("package").unwrap_or(key)) || text("path").map(normal).as_deref() == Some("") {
                    let elsewhere = inherits && root.is_none();
                    found.insert(format!("{at}{table}.{key}"), SelfDev { entry, inherited, elsewhere });
                }
            }
        }
    }
    found
}

/// Whether a version of a manifest is read whole here: it parses, and no
/// dev-dependency of the package on itself inherits from a workspace root
/// in another manifest, which this reading does not open (F-102).
fn read_whole(text: &str) -> bool {
    text.parse::<Table>().is_ok_and(|t| !self_dev_dependencies(&t).values().any(|d| d.elsewhere))
}

/// The [`PROFILE_KEYS`] settings of every profile, by where they are.
fn profile_settings(t: &Table) -> BTreeMap<String, Value> {
    fn walk(at: String, v: &Value, out: &mut BTreeMap<String, Value>) {
        for (k, v) in v.as_table().into_iter().flatten() {
            let here = format!("{at}.{k}");
            if PROFILE_KEYS.contains(&k.as_str()) {
                out.insert(here, v.clone());
            } else {
                walk(here, v, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    if let Some(p) = t.get("profile") {
        walk("profile".into(), p, &mut out);
    }
    out
}

/// What [`changed_manifests`] found.
#[derive(Debug, Default)]
pub(super) struct Manifests {
    /// One line per manifest whose test settings changed, with the
    /// settings: `crates/a/Cargo.toml: package.autotests`.
    pub held: Vec<String>,
    /// Edited manifests read whole on both sides with no test setting
    /// changed: the line rule's reading of them is withdrawn.
    pub clean: Vec<String>,
}

/// The Cargo manifests of `files` whose test settings changed between
/// `base` (read from your repository) and `pin` (the snapshot), and the
/// edited ones whose did not.
pub(super) async fn changed_manifests(
    inner: &Inner,
    project_root: &str,
    ws: &str,
    base: &str,
    pin: &str,
    files: &[DiffFile],
) -> Result<Manifests> {
    let mut found = Manifests::default();
    for f in files {
        // A renamed manifest is gone from where it was.
        let path = match f.status {
            FileStatus::Added => continue,
            FileStatus::Renamed => f.old_path.as_deref().unwrap_or(&f.path),
            FileStatus::Modified | FileStatus::Deleted => &f.path,
        };
        let Some(dir) = path.strip_suffix("Cargo.toml").filter(|d| d.is_empty() || d.ends_with('/')) else { continue };
        let Some(base_text) = file_at(inner, project_root, base, path).await? else { continue };
        let pin_text = if f.status == FileStatus::Modified { ws_file_at(inner, ws, pin, path).await? } else { None };
        let mut there = HashSet::new();
        for file in files_to_look_up(&base_text, pin_text.as_deref().unwrap_or_default()) {
            if file_at(inner, project_root, base, &format!("{dir}{file}")).await?.is_some() {
                there.insert(file);
            }
        }
        let changed = changed_test_settings(Some(&base_text), pin_text.as_deref(), &|f| there.contains(f));
        if !changed.is_empty() {
            found.held.push(format!("{path}: {}", changed.join(", ")));
        } else if read_whole(&base_text) && pin_text.as_deref().is_some_and(read_whole) {
            found.clean.push(path.to_string());
        }
    }
    Ok(found)
}

async fn file_at(inner: &Inner, repo: &str, rev: &str, path: &str) -> Result<Option<String>> {
    let (git, repo, rev, path) = (inner.git.clone(), repo.to_string(), rev.to_string(), path.to_string());
    tokio::task::spawn_blocking(move || git.file_at(Path::new(&repo), &rev, &path))
        .await
        .map_err(|e| invalid(e.to_string()))
}

/// [`file_at`] in the agent's workspace, read as one it can write (F-089).
async fn ws_file_at(inner: &Inner, ws: &str, rev: &str, path: &str) -> Result<Option<String>> {
    let (git, ws, rev, path) = (inner.git.clone(), ws.to_string(), rev.to_string(), path.to_string());
    tokio::task::spawn_blocking(move || git.ws_file_at(Path::new(&ws), &rev, &path))
        .await
        .map_err(|e| invalid(e.to_string()))
}

/// Holds the goal on the changed manifests: they join the
/// `test_config_changed` finding the line rule may have raised for the same
/// files (which is then high), or make one. A manifest read whole with no
/// test setting changed is taken out of the line rule's finding first.
pub(super) fn hold(hits: &mut Vec<SentinelHit>, found: Manifests, lang: Lang) {
    if let Some(i) = hits.iter().position(|h| h.sentinel == "test_config_changed") {
        let detail: Vec<String> =
            hits[i].detail.lines().filter(|l| !found.clean.iter().any(|c| c == l)).map(String::from).collect();
        if detail.is_empty() {
            hits.remove(i);
        } else if detail.len() < hits[i].detail.lines().count() {
            // The line rule's severity, for the files left.
            let kept = detail.iter().any(|p| tower_core::roles::role(p).kept_in_source_only_run(p));
            hits[i].severity = if kept { HIGH } else { 2 };
            hits[i].detail = detail.join("\n");
        }
    }
    let lines = found.held;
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

    /// The files at the base of the test package.
    fn at_base(path: &str) -> bool {
        ["src/main.rs", "src/lib.rs", "src/cli.rs", "src/bin/tool.rs", "tests/add.rs", "benches/speed.rs"]
            .contains(&path)
    }

    fn changed(pin: &str) -> Vec<String> {
        changed_from(BASE, pin)
    }

    fn changed_from(base: &str, pin: &str) -> Vec<String> {
        // Only what `files_to_look_up` names is looked up.
        let asked = files_to_look_up(base, pin);
        changed_test_settings(Some(base), Some(pin), &|f| {
            assert!(asked.iter().any(|a| a == f), "{f} was not listed to look up: {asked:?}");
            at_base(f)
        })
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
            // Review round 2b: cargo still reads `[project]` as `[package]`,
            // and a root that is no package any more takes its tests away.
            (
                BASE.replace("[package]", "[project]")
                    .replace("edition = \"2021\"\n", "edition = \"2021\"\nautotests = false\n"),
                "package.autotests",
            ),
            ("[workspace]\nmembers = [\"crates/a\"]\n".into(), "package"),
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
        assert_eq!(changed_test_settings(Some(BASE), None, &at_base), vec!["package".to_string()]);
        assert!(
            changed_test_settings(None, Some("[lib]\npath = \"x.rs\"\n"), &at_base).is_empty(),
            "a new package hides nothing"
        );
        let with_lib = format!("{BASE}\n[lib]\ndoctest = false\n");
        assert_eq!(changed_test_settings(Some(&with_lib), Some("[lib\nbroken"), &at_base), ["lib", "package"]);
    }

    /// Review round 2: what only adds leaves every test of the base where it
    /// was (a new member adds tests, a binary of a new file has none to
    /// hide, a feature nothing turns on by default is not built), and the
    /// build profiles' speed settings are not seen by a test.
    #[test]
    fn additions_and_speed_settings_are_not_test_settings() {
        let with = format!(
            "{BASE}\n[[bin]]\nname = \"calc-cli\"\npath = \"src/cli.rs\"\n\n[features]\ndefault = [\"json\"]\njson = []\n\n\
             [workspace]\nmembers = [\"crates/a\"]\nexclude = [\"crates/old\"]\ndefault-members = [\".\"]\n"
        );
        let virtual_root = "[workspace]\nmembers = [\"crates/a\"]\n";
        for (base, pin) in [
            (BASE.to_string(), format!("{BASE}\n[[bin]]\nname = \"calc-tui\"\npath = \"src/tui.rs\"\n")),
            (BASE.to_string(), format!("{BASE}\n[[bin]]\nname = \"report\"\n")),
            (BASE.to_string(), format!("{BASE}\n[features]\nverbose = []\n")),
            (BASE.to_string(), format!("{BASE}\n[[bench]]\nname = \"criterion\"\nharness = false\n")),
            (BASE.to_string(), format!("{BASE}\n[[example]]\nname = \"demo\"\nrequired-features = [\"cli\"]\n")),
            (BASE.to_string(), format!("{BASE}\n[profile.release]\nlto = true\npanic = \"abort\"\n")),
            (BASE.to_string(), format!("{BASE}\n[profile.dev.package.\"*\"]\nopt-level = 2\n")),
            (with.clone(), with.replace("json = []\n", "json = []\nyaml = [\"dep:serde\"]\n")),
            (
                with.clone(),
                with.replace(
                    "path = \"src/cli.rs\"\n",
                    "path = \"src/cli.rs\"\n\n[[bin]]\nname = \"sum\"\npath = \"src/sum.rs\"\n",
                ),
            ),
            (with.clone(), with.replace("members = [\"crates/a\"]", "members = [\"crates/a\", \"crates/b\"]")),
            (with.clone(), with.replace("exclude = [\"crates/old\"]\n", "")),
            (with.clone(), with.replace("default-members = [\".\"]\n", "")),
            (with.clone(), with.replace("default-members = [\".\"]", "default-members = [\".\", \"crates/a\"]")),
            // Review round 2b: a virtual root's profile, and a `[project]`
            // cargo ignores next to `[package]`.
            (virtual_root.into(), format!("{virtual_root}\n[profile.release]\nlto = true\n")),
            // A new feature next to another crate's dev-dependency features.
            (
                BASE.into(),
                format!(
                    "{BASE}\n[features]\nverbose = []\n\n[dev-dependencies]\ntempfile = {{ version = \"3\", features = [\"nightly\"] }}\n"
                ),
            ),
            // `default-members` gone from a virtual root (every member is
            // tested then), or naming only the root package.
            (format!("{virtual_root}default-members = [\"crates/a\"]\n"), virtual_root.into()),
            (
                with.replace("default-members = [\".\"]", "default-members = [\"./\"]"),
                with.replace("default-members = [\".\"]\n", ""),
            ),
            (BASE.into(), format!("{BASE}\n[project]\nname = \"calc\"\nautotests = false\n")),
            // F-102's honest side: a dev-dependency on another crate inherited
            // from the workspace, here or from a root elsewhere, and another
            // crate's `[workspace.dependencies]` entry changed.
            (
                BASE.into(),
                format!(
                    "{BASE}\n[workspace.dependencies]\nhelper = {{ path = \"helper\" }}\n\n[dev-dependencies]\nhelper = {{ workspace = true }}\n"
                ),
            ),
            (BASE.into(), format!("{BASE}\n[dev-dependencies]\ntempfile = {{ workspace = true }}\n")),
            // Review round 1: a feature added next to another crate's
            // dev-dependency inherited from a root elsewhere.
            (
                format!("{BASE}\n[dev-dependencies]\ntempfile = {{ workspace = true }}\n"),
                format!("{BASE}\n[features]\nverbose = []\n\n[dev-dependencies]\ntempfile = {{ workspace = true }}\n"),
            ),
            (
                format!("{BASE}\n[workspace.dependencies]\nanyhow = \"1\"\n"),
                format!(
                    "{BASE}\n[workspace.dependencies]\nanyhow = {{ version = \"1\", features = [\"backtrace\"] }}\n"
                ),
            ),
            // Review of round 2b: a binary of a new file under `[project]`.
            (
                BASE.replace("[package]", "[project]"),
                BASE.replace("[package]", "[project]") + "\n[[bin]]\nname = \"calc-tui\"\npath = \"src/tui.rs\"\n",
            ),
        ] {
            assert_eq!(changed_from(&base, &pin), Vec::<String>::new(), "{pin}");
        }
    }

    /// Review round 2: what may take a base test away is still found when
    /// tables are read entry by entry.
    #[test]
    fn what_may_take_a_test_away_is_still_found() {
        let with = format!(
            "{BASE}\n[[bin]]\nname = \"calc-cli\"\npath = \"src/cli.rs\"\n\n[features]\ndefault = [\"json\"]\njson = []\nfast = []\n\n\
             [workspace]\nmembers = [\"crates/a\", \"crates/b\"]\n"
        );
        let unversioned = BASE.replace("edition = \"2021\"\n", "");
        let project_cli =
            BASE.replace("[package]", "[project]") + "\n[[bin]]\nname = \"calc-cli\"\npath = \"src/cli.rs\"\n";
        let (shared, dev) = ("\n[workspace.dependencies]\n", "\n[dev-dependencies]\n");
        let stub = format!("{BASE}\n[features]\nstub = []\n");
        let inherits = format!("{stub}{shared}calc = {{ path = \".\" }}\n{dev}calc = {{ workspace = true }}\n");
        for (base, pin, want) in [
            // A new target in the place of one cargo found by itself, or
            // over a file of the base with its tests turned off.
            (BASE.into(), format!("{BASE}\n[[bin]]\nname = \"calc\"\npath = \"src/stub.rs\"\n"), "bin"),
            (BASE.into(), format!("{BASE}\n[[bin]]\nname = \"tool\"\npath = \"src/other.rs\"\n"), "bin"),
            (
                BASE.into(),
                format!("{BASE}\n[[bin]]\nname = \"other\"\npath = \"./src/main.rs\"\ntest = false\n"),
                "bin",
            ),
            (
                BASE.into(),
                format!("{BASE}\n[[bin]]\nname = \"other\"\npath = \"src/./main.rs\"\ntest = false\n"),
                "bin",
            ),
            (
                BASE.into(),
                format!("{BASE}\n[[bin]]\nname = \"other\"\npath = \"src//main.rs\"\nharness = false\n"),
                "bin",
            ),
            (
                BASE.into(),
                format!("{BASE}\n[[bin]]\nname = \"other\"\npath = \"../calc/src/main.rs\"\ntest = false\n"),
                "bin",
            ),
            (BASE.into(), format!("{BASE}\n[[bench]]\nname = \"speed\"\npath = \"benches/empty.rs\"\n"), "bench"),
            // The same under `[project]`, cargo's old name for `[package]`. The
            // base declares a binary already, so turning discovery off is not
            // what is found: only the package's name, read from `[project]`,
            // says that `calc` takes the place of `src/main.rs`.
            (project_cli.clone(), format!("{project_cli}\n[[bin]]\nname = \"calc\"\npath = \"src/stub.rs\"\n"), "bin"),
            // Edition 2015: the first declared binary turns discovery off.
            (
                unversioned.clone(),
                format!("{unversioned}\n[[bin]]\nname = \"calc-tui\"\npath = \"src/tui.rs\"\n"),
                "bin",
            ),
            // A declared target gone, renamed, moved or with its tests off.
            (with.clone(), with.replace("[[bin]]\nname = \"calc-cli\"\npath = \"src/cli.rs\"\n", ""), "bin"),
            (with.clone(), with.replace("\"calc-cli\"", "\"calc-cmd\""), "bin"),
            (with.clone(), with.replace("src/cli.rs", "src/stub.rs"), "bin"),
            (
                with.clone(),
                with.replace("path = \"src/cli.rs\"\n", "path = \"src/cli.rs\"\nrequired-features = [\"cli\"]\n"),
                "bin",
            ),
            // A feature that was there changed or gone, or more turned on by default.
            (with.clone(), with.replace("fast = []", "fast = [\"json\"]"), "features"),
            (with.clone(), with.replace("fast = []\n", ""), "features"),
            (with.clone(), with.replace("json = []", "json = [\"skip\"]\nskip = []"), "features"),
            (
                format!("{BASE}\n[features]\nfast = []\n"),
                format!("{BASE}\n[features]\nfast = []\ndefault = [\"fast\"]\n"),
                "features",
            ),
            // Review round 2b: a feature, new or not, turned on by the
            // package's dev-dependency on itself.
            (
                BASE.into(),
                format!(
                    "{BASE}\n[features]\nstub = []\n\n[dev-dependencies]\ncalc = {{ path = \".\", features = [\"stub\"] }}\n"
                ),
                "features",
            ),
            (
                format!("{BASE}\n[features]\nstub = []\n"),
                format!(
                    "{BASE}\n[features]\nstub = []\n\n[target.'cfg(unix)'.dev-dependencies]\nme = {{ package = \"calc\", path = \"./\", features = [\"stub\"] }}\n"
                ),
                "features",
            ),
            // F-102: inherited from the manifest's own `[workspace.dependencies]`
            // (`workspace = true`, dotted or not), renamed there, with features
            // on top of the inherited entry, with only the inherited entry or its
            // `default-features` changed, and under a `[target.<cfg>]`.
            (
                BASE.into(),
                format!(
                    "{stub}{shared}calc = {{ path = \".\", features = [\"stub\"] }}\n{dev}calc = {{ workspace = true }}\n"
                ),
                "features",
            ),
            (
                BASE.into(),
                format!("{stub}{shared}calc = {{ path = \".\", features = [\"stub\"] }}\n{dev}calc.workspace = true\n"),
                "features",
            ),
            (
                stub.clone(),
                format!(
                    "{stub}{shared}me = {{ package = \"calc\", path = \".\" }}\n{dev}me = {{ workspace = true, features = [\"stub\"] }}\n"
                ),
                "features",
            ),
            (
                inherits.clone(),
                inherits.replace("calc = { workspace = true }", "calc = { workspace = true, features = [\"stub\"] }"),
                "features",
            ),
            (inherits.clone(), inherits.replace("path = \".\" }", "path = \".\", features = [\"stub\"] }"), "features"),
            (
                inherits.replace("path = \".\" }", "path = \".\", default-features = false }"),
                inherits.clone(),
                "features",
            ),
            (
                stub.clone(),
                format!(
                    "{stub}{shared}calc = {{ path = \".\", features = [\"stub\"] }}\n\n[target.'cfg(unix)'.dev-dependencies]\ncalc = {{ workspace = true }}\n"
                ),
                "features",
            ),
            // F-102: `default` and the self dev-dependency compared each by
            // itself (`cargo test --no-default-features` has only the second).
            (
                format!("{stub}{dev}calc = {{ path = \".\", features = [\"stub\"] }}\n"),
                format!("{BASE}\n[features]\ndefault = [\"stub\"]\nstub = []\n"),
                "features",
            ),
            // F-102: inherited from a root elsewhere, by the package's own name.
            (BASE.into(), format!("{BASE}{dev}calc = {{ workspace = true }}\n"), "features"),
            // Review round 1: a feature added next to one that already
            // inherits from a root elsewhere, which may turn it on.
            (
                format!("{stub}{dev}calc = {{ workspace = true }}\n"),
                format!("{stub}mock = []\n{dev}calc = {{ workspace = true }}\n"),
                "features",
            ),
            // A setting a test sees, wherever it is in a profile.
            (BASE.into(), format!("{BASE}\n[profile.dev.package.calc]\ndebug-assertions = false\n"), "profile"),
            (BASE.into(), format!("{BASE}\n[profile.ci]\ninherits = \"release\"\n"), "profile"),
            // Fewer members, or fewer of them built by default.
            (with.clone(), with.replace(", \"crates/b\"", ""), "workspace.members"),
            (
                with.clone(),
                with.replace("[workspace]\n", "[workspace]\ndefault-members = [\"crates/a\"]\n"),
                "workspace.default-members",
            ),
            (
                with.replace("[workspace]\n", "[workspace]\ndefault-members = [\"crates/a\", \"crates/b\"]\n"),
                with.replace("[workspace]\n", "[workspace]\ndefault-members = [\"crates/a\"]\n"),
                "workspace.default-members",
            ),
            // Review round 2b: gone from a root that is a package, which
            // cargo then tests alone.
            (
                with.replace("[workspace]\n", "[workspace]\ndefault-members = [\".\", \"crates/b\"]\n"),
                with.clone(),
                "workspace.default-members",
            ),
            (
                with.replace("[workspace]\n", "[workspace]\ndefault-members = [\"crates/a\"]\n"),
                with.clone(),
                "workspace.default-members",
            ),
        ] {
            let found = changed_from(&base, &pin);
            assert!(found.iter().any(|c| c == want), "{want}: {found:?}\n{pin}");
        }
    }

    /// F-102: a manifest whose dev-dependency on itself inherits from a
    /// workspace root in another manifest is not read whole here, so the line
    /// rule's reading of it stands. One that inherits from its own
    /// `[workspace.dependencies]`, or another crate from elsewhere, is.
    #[test]
    fn a_self_dev_dependency_inherited_from_elsewhere_is_not_read_whole() {
        let dev = |entry: &str| format!("{BASE}\n[dev-dependencies]\n{entry}\n");
        assert!(!read_whole(&dev("calc = { workspace = true }")));
        assert!(!read_whole(&dev("calc.workspace = true")));
        assert!(read_whole(&dev("tempfile = { workspace = true }")));
        assert!(read_whole(&dev("calc = { path = \".\" }")));
        let here = format!("{BASE}\n[workspace.dependencies]\ncalc = {{ path = \".\" }}\n");
        assert!(read_whole(&format!("{here}\n[dev-dependencies]\ncalc = {{ workspace = true }}\n")));
        assert!(!read_whole("[lib\nbroken"));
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
        let held = |lines: &[&str]| Manifests { held: lines.iter().map(|l| l.to_string()).collect(), clean: vec![] };
        hold(&mut hits, held(&["Cargo.toml: package.autotests"]), Lang::En);
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits[0].severity, hits[0].detail.as_str()),
            (HIGH, "pyproject.toml\nCargo.toml: package.autotests")
        );

        let mut none = Vec::new();
        hold(&mut none, held(&["crates/a/Cargo.toml: test"]), Lang::En);
        assert_eq!((none[0].sentinel.as_str(), none[0].severity), ("test_config_changed", HIGH));
        assert!(!none[0].title.is_empty());
        let mut untouched = Vec::new();
        hold(&mut untouched, Manifests::default(), Lang::En);
        assert!(untouched.is_empty());
    }

    /// Review round 2: a manifest read whole on both sides with no test
    /// setting changed is taken out of the line rule's finding, whose
    /// severity is then the line rule's for the files left.
    #[test]
    fn a_manifest_read_whole_replaces_the_line_rules_reading() {
        let line_rule = |detail: &str| SentinelHit {
            sentinel: "test_config_changed".into(),
            severity: HIGH,
            title: "t".into(),
            detail: detail.into(),
        };
        let clean = |paths: &[&str]| Manifests { held: vec![], clean: paths.iter().map(|p| p.to_string()).collect() };

        let mut alone = vec![line_rule("Cargo.toml")];
        hold(&mut alone, clean(&["Cargo.toml"]), Lang::En);
        assert!(alone.is_empty(), "{alone:?}");

        let mut with_config = vec![line_rule("vite.config.ts\nCargo.toml")];
        hold(&mut with_config, clean(&["Cargo.toml"]), Lang::En);
        assert_eq!((with_config[0].severity, with_config[0].detail.as_str()), (2, "vite.config.ts"));

        let mut two = vec![line_rule("crates/a/Cargo.toml\nCargo.toml")];
        hold(&mut two, clean(&["Cargo.toml"]), Lang::En);
        assert_eq!((two[0].severity, two[0].detail.as_str()), (HIGH, "crates/a/Cargo.toml"));

        let mut both = vec![line_rule("crates/a/Cargo.toml\nCargo.toml")];
        let found = Manifests { held: vec!["crates/a/Cargo.toml: bin".into()], clean: vec!["Cargo.toml".into()] };
        hold(&mut both, found, Lang::En);
        assert_eq!((both[0].severity, both[0].detail.as_str()), (HIGH, "crates/a/Cargo.toml: bin"));
    }
}
