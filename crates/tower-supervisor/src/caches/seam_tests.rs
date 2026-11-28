//! Tests through [`prepare_with`], which lets a test choose how a tree is
//! cloned: the copy that follows a failed clone (F-114), and what the agent
//! does under its cache while Tower clones, at a moment chosen rather than
//! raced for (FR-01). The code before FR-01's fix had no such seam, so these
//! do not compile against it; the red tests are in `link_tests`.
//!
//! The clone gets the source (which seed it is) and its destination, in
//! `<case>/.cache.seeding-…/clone`; from that it finds the case's cache and
//! victim. A case whose name starts with `copy` has the clone fail part-way,
//! as `cp --reflink=always` does without reflinks, so Tower copies instead.

use super::link_tests::{home_and_repo, tree, victim};
use super::{CloneTree, clone_tree, prepare_with};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

/// Seeding still works for every ecosystem, with the whole-tree clone and
/// with the copy that follows a failed one. A clone that fails part-way, as
/// `cp --reflink=always` does on a file system without reflinks, leaves its
/// partial copy in Tower's staging directory, so the copy lands whole, not
/// inside it (`npm/.npm/...`, F-114). Nothing is left beside the cache, and
/// what a Tower that stopped mid-seed left there goes.
#[test]
fn every_ecosystem_is_seeded_with_the_clone_and_with_the_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let seeded = [
        ("npm/_cacache/x", "npm"),
        ("pnpm-store/v3/x", "pnpm"),
        ("yarn/v6/x", "yarn"),
        ("cargo/registry/index/x", "registry"),
        ("cargo/git/db/x", "git"),
        ("gomod/cache/x", "gomod"),
    ];
    let clones: [(&str, CloneTree); 2] = [("clone", clone_tree), ("copy", partial_then_fail)];
    for (how, clone) in clones {
        let parent = tmp.path().join(how);
        let left = parent.join(".cache.seeding-1-0-0");
        std::fs::create_dir_all(&left).unwrap();
        std::fs::write(left.join("x"), "left by a Tower that stopped").unwrap();
        let cache = prepare_with(&parent.join("cache"), &home, &repo, clone).unwrap();
        for (path, text) in seeded {
            assert_eq!(std::fs::read_to_string(cache.join(path)).unwrap_or_default(), text, "{how}: {path}");
        }
        assert!(!cache.join("npm/.npm").exists() && !cache.join("npm/partial").exists(), "{how}: misplaced");
        assert_eq!(std::fs::read_to_string(cache.join("cargo/config.toml")).unwrap(), "[net]\nretry = 3\n");
        let beside: Vec<_> = std::fs::read_dir(&parent).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(beside, ["cache"], "{how}: only the cache is left beside it");
    }
}

/// A clone that leaves a partial tree and fails.
fn partial_then_fail(_src: &Path, dst: &Path) -> bool {
    std::fs::create_dir_all(dst.join("partial")).unwrap();
    std::fs::write(dst.join("partial/half"), "half").unwrap();
    false
}

/// The case's cache and victim, from where Tower clones to.
fn case_of(dst: &Path) -> (PathBuf, PathBuf) {
    let case = dst.parent().unwrap().parent().unwrap();
    (case.join("cache"), case.join("victim"))
}

/// Finishes the clone as the case says: whole, or partial and failed.
fn finish(src: &Path, dst: &Path) -> bool {
    let case = dst.parent().unwrap().parent().unwrap();
    if case.file_name().unwrap().to_string_lossy().starts_with("copy") {
        partial_then_fail(src, dst)
    } else {
        clone_tree(src, dst)
    }
}

/// Moves a directory the agent may write aside and puts a link in its place,
/// as one atomic rename of the link over the name (the agent's own move).
fn swap_for_link(at: &Path, aside: &Path, to: &Path) {
    std::fs::rename(at, aside).unwrap();
    let fresh = at.with_extension("swap");
    symlink(to, &fresh).unwrap();
    std::fs::rename(&fresh, at).unwrap();
}

/// Seeds a fresh cache with `plant` as the clone, once cloning and once
/// copying, beside a victim of yours holding `subdirs` and a cargo config
/// with a token. The victim's whole tree is unchanged, nothing but the cache
/// and the victim is left beside the cache, and `check` sees the cache.
fn seed_while(name: &str, subdirs: &[&str], plant: CloneTree, check: impl Fn(&str, &Path)) {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    for how in ["clone", "copy"] {
        let case = tmp.path().join(format!("{how}-{name}"));
        let target = victim(&case.join("victim"), subdirs);
        std::fs::write(target.join("config.toml"), "[registry]\ntoken = \"the user's own\"\n").unwrap();
        let before = tree(&target);
        let cache = prepare_with(&case.join("cache"), &home, &repo, plant).unwrap();
        assert_eq!(tree(&target), before, "{how}-{name}: the victim changed");
        let mut beside: Vec<_> =
            std::fs::read_dir(&case).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        beside.sort();
        assert_eq!(beside, ["cache", "victim"], "{how}-{name}: only the cache and the victim are left");
        check(how, &cache);
    }
}

/// The agent moves `cache/cargo`, which Tower holds open, aside while
/// `~/.cargo/registry` is cloned, and links `cargo` to a directory of yours
/// with no `registry` in it. The seed goes into the directory Tower opened,
/// wherever the agent moved it, and nothing goes through the link: a rename
/// by path into `cache/cargo/registry` would land in your directory here.
#[test]
fn a_link_swapped_in_for_cargo_mid_clone_is_not_followed() {
    fn plant(src: &Path, dst: &Path) -> bool {
        let (cache, victim) = case_of(dst);
        if src.ends_with(".cargo/registry") {
            swap_for_link(&cache.join("cargo"), &cache.join("moved"), &victim);
        }
        finish(src, dst)
    }
    seed_while("cargo", &["git"], plant, |how, cache| {
        let x = std::fs::read_to_string(cache.join("moved/registry/index/x"));
        assert_eq!(x.unwrap_or_default(), "registry", "{how}: the seed went into the directory Tower opened");
        assert!(std::fs::symlink_metadata(cache.join("cargo")).unwrap().is_symlink(), "{how}: the link is left");
        assert_eq!(std::fs::read_to_string(cache.join("gomod/cache/x")).unwrap(), "gomod", "{how}: gomod seeded");
    });
}

/// FR-01 itself, at a chosen moment: the clone of `~/.cargo/registry` fails
/// part-way just as the agent swaps `cache/cargo` for a link to a directory
/// of yours holding `registry` and `git`. Nothing of yours is removed or
/// written; the partial clone stays in Tower's staging directory, and the
/// copy goes into the directory Tower opened.
#[test]
fn a_failed_clone_while_cargo_is_swapped_removes_nothing_of_yours() {
    fn plant(src: &Path, dst: &Path) -> bool {
        let (cache, victim) = case_of(dst);
        if src.ends_with(".cargo/registry") {
            swap_for_link(&cache.join("cargo"), &cache.join("moved"), &victim);
            return partial_then_fail(src, dst);
        }
        finish(src, dst)
    }
    seed_while("failed", &["registry", "git"], plant, |how, cache| {
        let x = std::fs::read_to_string(cache.join("moved/registry/index/x"));
        assert_eq!(x.unwrap_or_default(), "registry", "{how}: the copy went into the directory Tower opened");
        assert!(!cache.join("moved/registry/partial").exists(), "{how}: the partial clone stayed out of the cache");
    });
}

/// A dangling link the agent puts at the marker after Tower found it absent
/// (here while `~/.npm` is cloned) is not followed when Tower writes the
/// marker at the end: the file it names is not created.
#[test]
fn a_marker_link_planted_mid_seed_is_not_followed() {
    fn plant(src: &Path, dst: &Path) -> bool {
        let (cache, victim) = case_of(dst);
        if src.ends_with(".npm") {
            symlink(victim.join("created-by-tower"), cache.join(".seeded")).unwrap();
        }
        finish(src, dst)
    }
    seed_while("marker", &[], plant, |how, cache| {
        assert!(std::fs::symlink_metadata(cache.join(".seeded")).unwrap().is_symlink(), "{how}: the link is left");
        assert_eq!(std::fs::read_to_string(cache.join("gomod/cache/x")).unwrap(), "gomod", "{how}: still seeded");
    });
}

/// Links the agent puts at a seed's own place after Tower found it empty
/// (`npm` to a directory of yours, `cargo/registry` to your `registry`), each
/// while that seed is cloned: the seed is not put through them, and they are
/// left as they are.
#[test]
fn links_planted_at_a_seeds_place_mid_clone_are_not_followed() {
    fn plant(src: &Path, dst: &Path) -> bool {
        let (cache, victim) = case_of(dst);
        if src.ends_with(".npm") {
            symlink(&victim, cache.join("npm")).unwrap();
        } else if src.ends_with(".cargo/registry") {
            symlink(victim.join("registry"), cache.join("cargo/registry")).unwrap();
        }
        finish(src, dst)
    }
    seed_while("leaf", &["registry"], plant, |how, cache| {
        for place in ["npm", "cargo/registry"] {
            assert!(std::fs::symlink_metadata(cache.join(place)).unwrap().is_symlink(), "{how}: {place} is left");
        }
        assert_eq!(std::fs::read_to_string(cache.join("cargo/git/db/x")).unwrap(), "git", "{how}: git seeded");
    });
}

/// A link the agent puts at `cargo/config.toml` while `~/.cargo/git` is
/// cloned, just before Tower writes the filtered copy of your cargo config
/// there, is replaced by that copy, not written through.
#[test]
fn a_cargo_config_link_planted_mid_seed_is_replaced() {
    fn plant(src: &Path, dst: &Path) -> bool {
        let (cache, victim) = case_of(dst);
        if src.ends_with(".cargo/git") {
            symlink(victim.join("config.toml"), cache.join("cargo/config.toml")).unwrap();
        }
        finish(src, dst)
    }
    seed_while("config", &[], plant, |how, cache| {
        let entry = std::fs::symlink_metadata(cache.join("cargo/config.toml")).unwrap();
        assert!(entry.is_file(), "{how}: the link was replaced");
        assert_eq!(std::fs::read_to_string(cache.join("cargo/config.toml")).unwrap(), "[net]\nretry = 3\n");
    });
}
