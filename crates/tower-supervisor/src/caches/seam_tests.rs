//! Tests through [`prepare_with`], which lets a test choose how a tree is
//! cloned: the copy that follows a failed clone (F-114), and what the agent
//! does under its cache while Tower clones, at a moment chosen rather than
//! raced for (FR-01). The code before FR-01's fix had no such seam, so these
//! do not compile against it; the red tests are in `link_tests`.
//!
//! Each test prepares `<case>/cache` through [`prepare_at`], which notes the
//! cache for the clone to find. The clone gets the source (which seed it is)
//! and its destination, and checks first that the destination is in a
//! staging directory beside the cache, never in it: the fix rests on that
//! directory being outside every sandbox's write set, which holds for the
//! cache's parent (`goals/<id>`) and not for the cache. A case whose name
//! starts with `copy` has the clone fail part-way, as
//! `cp --reflink=always` does without reflinks, so Tower copies instead.

use super::link_tests::{home_and_repo, tree, victim};
use super::{CloneTree, Staging, clone_tree, prepare, prepare_with};
use std::cell::RefCell;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

thread_local! {
    /// The cache [`prepare_at`] prepares on this thread (Tower clones on the
    /// thread that prepares).
    static CACHE: RefCell<PathBuf> = RefCell::new(PathBuf::new());
}

/// [`prepare_with`], noting `cache` for [`case_of`].
fn prepare_at(cache: &Path, home: &Path, repo: &Path, clone: CloneTree) -> std::io::Result<PathBuf> {
    CACHE.with(|c| *c.borrow_mut() = cache.to_path_buf());
    prepare_with(cache, home, repo, clone)
}

/// A directory you may not write, as Go makes each module in its cache, with
/// a file in it: `remove_dir_all` cannot empty it.
fn read_only_module(at: &Path) {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join("go.mod"), "module example.com/m\n").unwrap();
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o555)).unwrap();
}

/// Makes every directory under its path writable again when dropped, also
/// when the test fails, so that what is left goes with the test's temporary
/// directory (declared after it, so dropped first).
struct WritableAgain(PathBuf);

impl Drop for WritableAgain {
    fn drop(&mut self) {
        let mut dirs = vec![self.0.clone()];
        while let Some(dir) = dirs.pop() {
            if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                continue;
            }
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
            dirs.extend(std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()));
        }
    }
}

/// A Tower that stopped mid-seed leaves its staging directory beside the
/// cache, a clone of one of your caches (a real copy where the file system
/// cannot clone), which can hold directories you may not write (Go's module
/// cache). The next `prepare` removes it, also once the cache is seeded
/// (when nothing else would), and whatever process id that Tower had, this
/// one's included (ids are reused). This process's own staging directory,
/// in use, and everything else beside the cache stay.
#[test]
fn a_seed_left_by_a_tower_that_stopped_goes_at_the_next_prepare() {
    let tmp = tempfile::tempdir().unwrap();
    let _restore = WritableAgain(tmp.path().to_path_buf());
    let home = tmp.path().join("home");
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(home.join(".npm/_cacache")).unwrap();
    std::fs::write(home.join(".npm/_cacache/x"), "pkg").unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("package.json"), "{}").unwrap();
    let goal = tmp.path().join("goal");
    let cache = goal.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(goal.join("contract.json"), "{}").unwrap();
    let pid = std::process::id();
    let leave = |names: &[String]| {
        for name in names {
            std::fs::create_dir_all(goal.join(name).join("clone")).unwrap();
            std::fs::write(goal.join(name).join("clone/x"), "a clone of your cache").unwrap();
            read_only_module(&goal.join(name).join("clone/mod/example.com/m@v1.0.0"));
        }
    };
    let in_use = Staging::new(&cache).unwrap();
    for seeded in [true, false] {
        let _ = std::fs::remove_file(cache.join(".seeded"));
        if seeded {
            std::fs::write(cache.join(".seeded"), "").unwrap();
        }
        let left = [
            ".cache.seeding-1-0-0".to_string(),
            format!(".cache.seeding-{pid}-0-0"),
            format!(".cache.seeding-{pid}.1-0-0"),
        ];
        leave(&left);
        prepare(&cache, &home, &repo).unwrap();
        let kept: Vec<_> = left.iter().filter(|name| goal.join(name).exists()).collect();
        assert!(kept.is_empty(), "seeded: {seeded}: {kept:?} left");
        assert!(in_use.0.is_dir(), "seeded: {seeded}: this process's own staging directory stays");
        assert!(goal.join("contract.json").is_file(), "seeded: {seeded}: the rest stays");
    }
    assert_eq!(std::fs::read_to_string(cache.join("npm/_cacache/x")).unwrap(), "pkg");
}

/// A seed that cannot go into the cache stays in Tower's staging directory,
/// which goes when the seed is done, read-only directories and all: here
/// the agent puts a directory of its own at `gomod` while `~/go/pkg/mod`,
/// whose modules Go makes read-only, is cloned or copied. Before, each such
/// seed left a clone of your module cache beside the cache (a real copy
/// where the file system cannot clone), which no later `prepare` or reclaim
/// could remove either.
#[test]
fn a_read_only_seed_that_cannot_go_in_is_removed() {
    fn plant(src: &Path, dst: &Path) -> bool {
        let (cache, _) = case_of(dst);
        if src.ends_with("go/pkg/mod") {
            std::fs::create_dir_all(cache.join("gomod/the-agents")).unwrap();
        }
        finish(src, dst)
    }
    let tmp = tempfile::tempdir().unwrap();
    let _restore = WritableAgain(tmp.path().to_path_buf());
    let (home, repo) = home_and_repo(tmp.path());
    read_only_module(&home.join("go/pkg/mod/example.com/m@v1.0.0"));
    for how in ["clone", "copy"] {
        let case = tmp.path().join(format!("{how}-read-only"));
        let cache = prepare_at(&case.join("cache"), &home, &repo, plant).unwrap();
        let beside: Vec<_> =
            std::fs::read_dir(&case).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(beside, ["cache"], "{how}: only the cache is left beside it");
        assert_eq!(tree(&cache.join("gomod")).into_keys().collect::<Vec<_>>(), ["the-agents"], "{how}: the agent's");
        assert_eq!(std::fs::read_to_string(cache.join("npm/_cacache/x")).unwrap(), "npm", "{how}: the rest is seeded");
    }
}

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
    fn staged(src: &Path, dst: &Path) -> bool {
        case_of(dst);
        finish(src, dst)
    }
    for how in ["clone", "copy"] {
        let parent = tmp.path().join(how);
        let left = parent.join(".cache.seeding-1-0-0");
        std::fs::create_dir_all(&left).unwrap();
        std::fs::write(left.join("x"), "left by a Tower that stopped").unwrap();
        let cache = prepare_at(&parent.join("cache"), &home, &repo, staged).unwrap();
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

/// The case's cache and victim, once Tower's destination `dst` is checked:
/// in a staging directory of its own beside the cache, never in the cache.
fn case_of(dst: &Path) -> (PathBuf, PathBuf) {
    let cache = CACHE.with(|c| c.borrow().clone());
    assert!(!dst.starts_with(&cache), "Tower clones into the cache: {}", dst.display());
    let staging = dst.parent().unwrap();
    assert_eq!(staging.parent(), cache.parent(), "Tower clones elsewhere than beside the cache: {}", dst.display());
    let name = staging.file_name().unwrap().to_string_lossy();
    assert!(name.starts_with(".cache.seeding-"), "not a staging directory: {}", dst.display());
    let case = cache.parent().unwrap().to_path_buf();
    (cache, case.join("victim"))
}

/// Finishes the clone as the case says: whole, or partial and failed.
fn finish(src: &Path, dst: &Path) -> bool {
    let (cache, _) = case_of(dst);
    if cache.parent().unwrap().file_name().unwrap().to_string_lossy().starts_with("copy") {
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
        let cache = prepare_at(&case.join("cache"), &home, &repo, plant).unwrap();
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
