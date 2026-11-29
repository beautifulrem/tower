//! What the agent plants under its own package cache never takes Tower,
//! which seeds that cache outside any sandbox, anywhere else (FR-01, FR-08).
//! The cache is in the agent's write set: only the cache directory itself
//! is pinned (`root_rules`), so anything below it can be a link, a file, a
//! FIFO or a directory the agent swaps at any moment. These tests call only
//! [`prepare`] (and `without_credentials`, which predates the fix), so they
//! compile against the code before the fix: `caches.rs` and `storage.rs` of
//! `2acbf06` with this module's `mod` line added.
//!
//! Every victim is a temporary directory made here; the one invariant is
//! that its whole tree (paths, kinds and contents) is unchanged.

use super::prepare;
use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Every entry under `root`, without following links: kind and contents.
pub(super) fn tree(root: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(root).unwrap().display().to_string();
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if m.file_type().is_symlink() {
                out.insert(rel, format!("link:{}", std::fs::read_link(&p).unwrap_or_default().display()));
            } else if m.is_dir() {
                out.insert(rel, "dir".into());
                walk(root, &p, out);
            } else if m.is_file() {
                out.insert(rel, format!("file:{}", std::fs::read_to_string(&p).unwrap_or_default()));
            } else {
                out.insert(rel, "special".into());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// A home with a cache for every ecosystem Tower seeds, and a repository
/// that uses them all.
pub(super) fn home_and_repo(tmp: &Path) -> (PathBuf, PathBuf) {
    let home = tmp.join("home");
    let repo = tmp.join("repo");
    for (dir, file) in [
        (".npm/_cacache", "npm"),
        ("Library/pnpm/store/v3", "pnpm"),
        ("Library/Caches/Yarn/v6", "yarn"),
        (".cargo/registry/index", "registry"),
        (".cargo/git/db", "git"),
        ("go/pkg/mod/cache", "gomod"),
    ] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
        std::fs::write(home.join(dir).join("x"), file).unwrap();
    }
    std::fs::write(home.join(".cargo/config.toml"), "[net]\nretry = 3\n").unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    for marker in ["package.json", "pnpm-lock.yaml", "yarn.lock", "Cargo.toml", "go.mod"] {
        std::fs::write(repo.join(marker), "").unwrap();
    }
    (home, repo)
}

/// A directory of the user's that the agent would like Tower to write or delete.
pub(super) fn victim(at: &Path, subdirs: &[&str]) -> PathBuf {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join("precious"), "the user's own").unwrap();
    for d in subdirs {
        std::fs::create_dir_all(at.join(d)).unwrap();
        std::fs::write(at.join(d).join("precious"), format!("the user's own {d}")).unwrap();
    }
    at.to_path_buf()
}

/// FR-08: with `cache/cargo` a link to a directory of yours, seeding wrote the
/// copies of `~/.cargo/registry` and `~/.cargo/git`, and the cargo
/// configuration, there. Whatever that directory holds, nothing in it changes,
/// and the other ecosystems are still seeded.
#[test]
fn seeding_writes_nothing_through_a_link_at_cache_cargo() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let empty = victim(&tmp.path().join("empty"), &[]);
    let holding = victim(&tmp.path().join("holding"), &["registry", "git"]);
    for (i, target) in [empty, holding].iter().enumerate() {
        let cache = tmp.path().join(format!("cache{i}"));
        std::fs::create_dir_all(&cache).unwrap();
        symlink(target, cache.join("cargo")).unwrap();
        let before = tree(target);
        let real = prepare(&cache, &home, &repo).unwrap();
        assert_eq!(tree(target), before, "{} changed through cache/cargo", target.display());
        assert_eq!(std::fs::read_to_string(real.join("npm/_cacache/x")).unwrap(), "npm", "npm is still seeded");
        assert_eq!(std::fs::read_to_string(real.join("gomod/cache/x")).unwrap(), "gomod", "gomod is still seeded");
    }
}

/// The marker and the cargo configuration are Tower's writes under the cache
/// too: a dangling link at `.seeded` made Tower create the file it names, and a
/// link at `cargo/config.toml` had Tower read the file it names and write the
/// filtered text back over it, with or without the marker.
#[test]
fn the_marker_and_the_cargo_config_are_never_written_through_links() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let target = victim(&tmp.path().join("victim"), &[]);
    std::fs::write(target.join("config.toml"), "[registry]\ntoken = \"the user's own\"\n").unwrap();
    let before = tree(&target);

    // A dangling link at the marker, before the first seeding.
    let cache = tmp.path().join("cache-marker");
    std::fs::create_dir_all(&cache).unwrap();
    symlink(target.join("created-by-tower"), cache.join(".seeded")).unwrap();
    prepare(&cache, &home, &repo).unwrap();
    assert_eq!(tree(&target), before, "the marker was written through a link");

    // A link at cargo/config.toml, before the first seeding (the copy of yours
    // is written there) and once seeded (an old copy is filtered again).
    for seeded in [false, true] {
        let cache = tmp.path().join(format!("cache-config-{seeded}"));
        std::fs::create_dir_all(cache.join("cargo")).unwrap();
        symlink(target.join("config.toml"), cache.join("cargo/config.toml")).unwrap();
        if seeded {
            std::fs::write(cache.join(".seeded"), "").unwrap();
        }
        prepare(&cache, &home, &repo).unwrap();
        assert_eq!(tree(&target), before, "written through cargo/config.toml (seeded: {seeded})");
    }
}

/// Tower reads the cargo configuration below the cache only from a regular
/// file there (to filter an old copy again, once seeded), never through a
/// link at `cargo/config.toml` or at `cargo`: nothing of the file the link
/// names reaches the cache, where the agent reads it, not even what the
/// filter keeps (`[net] retry` here), and that file is not written either.
#[test]
fn the_cargo_config_is_never_read_through_a_link() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let target = victim(&tmp.path().join("victim"), &[]);
    std::fs::write(target.join("config.toml"), "[net]\nretry = 7\n\n[registry]\ntoken = \"the user's own\"\n").unwrap();
    let before = tree(&target);
    for link_at in ["cargo/config.toml", "cargo"] {
        let cache = tmp.path().join(format!("cache-{}", link_at.replace('/', "-")));
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join(".seeded"), "").unwrap();
        if link_at == "cargo" {
            symlink(&target, cache.join("cargo")).unwrap();
        } else {
            std::fs::create_dir(cache.join("cargo")).unwrap();
            symlink(target.join("config.toml"), cache.join("cargo/config.toml")).unwrap();
        }
        prepare(&cache, &home, &repo).unwrap();
        assert_eq!(tree(&target), before, "written through a link at {link_at}");
        let read: Vec<_> = tree(&cache).into_iter().filter(|(_, what)| what.contains("retry = 7")).collect();
        assert!(read.is_empty(), "read through a link at {link_at}: {read:?}");
    }
}

/// The same through a hard link at `cargo/config.toml` to a file of yours.
/// The sandbox refuses the agent hard links (`(deny file-link)`); this does
/// not rely on that. Tower never reads the file through it, so nothing of it
/// reaches the cache, and never writes through it: the link is replaced
/// unread.
#[test]
fn the_cargo_config_is_never_read_through_a_hard_link() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let target = victim(&tmp.path().join("victim"), &[]);
    std::fs::write(target.join("config.toml"), "[net]\nretry = 7\n\n[registry]\ntoken = \"the user's own\"\n").unwrap();
    let before = tree(&target);
    for seeded in [false, true] {
        let cache = tmp.path().join(format!("cache-{seeded}"));
        std::fs::create_dir_all(cache.join("cargo")).unwrap();
        std::fs::hard_link(target.join("config.toml"), cache.join("cargo/config.toml")).unwrap();
        if seeded {
            std::fs::write(cache.join(".seeded"), "").unwrap();
        }
        prepare(&cache, &home, &repo).unwrap();
        assert_eq!(tree(&target), before, "written through a hard link (seeded: {seeded})");
        let read: Vec<_> = tree(&cache).into_iter().filter(|(_, what)| what.contains("retry = 7")).collect();
        assert!(read.is_empty(), "read through a hard link (seeded: {seeded}): {read:?}");
    }
}

/// A cargo configuration in the cache longer than any copy Tower makes
/// (over 1 MiB) is the agent's: Tower reads it at every `prepare`, every 2 s
/// while the agent's processes listen, so it does not read it whole into
/// memory, and replaces it with an empty one, as it does one that does not
/// parse. What is there is already what the filter keeps, so a whole read
/// would leave it as it is. One that is not UTF-8, which cargo refuses, is
/// filtered too (it was left as it was, token and all).
#[test]
fn an_oversized_cargo_config_is_not_read_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(cache.join("cargo")).unwrap();
    std::fs::write(cache.join(".seeded"), "").unwrap();
    let many: String =
        (0..30_000).map(|i| format!("[source.s{i}]\nregistry = \"https://m.example.com/{i}\"\n")).collect();
    let kept = super::without_credentials(&many);
    assert!(kept.len() > 1 << 20 && super::without_credentials(&kept) == kept, "the filter keeps it as it is");
    std::fs::write(cache.join("cargo/config.toml"), &kept).unwrap();
    prepare(&cache, &home, &repo).unwrap();
    assert_eq!(std::fs::read_to_string(cache.join("cargo/config.toml")).unwrap(), "", "replaced unread");
    std::fs::write(cache.join("cargo/config.toml"), b"[registry]\ntoken = \"old copy\"\n\xff\n").unwrap();
    prepare(&cache, &home, &repo).unwrap();
    assert_eq!(std::fs::read_to_string(cache.join("cargo/config.toml")).unwrap(), "", "not UTF-8");
}

/// A FIFO where Tower reads the cargo configuration blocked `prepare` (and so
/// the agent's jail) for ever: Tower opens nothing there that is not a file.
#[test]
fn a_fifo_in_the_cache_never_blocks_seeding() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(cache.join("cargo")).unwrap();
    std::fs::write(cache.join(".seeded"), "").unwrap();
    let fifo = cache.join("cargo/config.toml");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::from_bits_truncate(0o644)).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let (c, h, r) = (cache.clone(), home.clone(), repo.clone());
    std::thread::spawn(move || {
        let _ = tx.send(prepare(&c, &h, &r).is_ok());
    });
    let done = rx.recv_timeout(Duration::from_secs(10));
    if done.is_err() {
        // Let the blocked open return before failing, so nothing is left behind.
        let _ = std::fs::OpenOptions::new().write(true).open(&fifo);
    }
    assert!(done.is_ok(), "prepare blocked on a FIFO at cache/cargo/config.toml");
}

/// FR-01: the agent swaps `cache/cargo` between a directory where the clone
/// fails (here one it may not write) and a directory of yours, while Tower
/// seeds again and again (the agent deletes the marker; Tower prepares the
/// jail every 2 s while the agent's processes listen). Tower removed the
/// partial clone by a path through the link, and so deleted your
/// `registry` or `git`. Bounded: at most ten seconds of attempts.
#[test]
fn seeding_never_deletes_through_a_link_swapped_mid_seed() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let repo = tmp.path().join("repo");
    for d in [".cargo/registry/index", ".cargo/git/db"] {
        std::fs::create_dir_all(home.join(d)).unwrap();
        std::fs::write(home.join(d).join("x"), "seed").unwrap();
    }
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("Cargo.toml"), "").unwrap();
    let target = victim(&tmp.path().join("victim"), &["registry", "git"]);
    let readonly = tmp.path().join("readonly");
    std::fs::create_dir_all(&readonly).unwrap();
    std::fs::set_permissions(&readonly, std::fs::Permissions::from_mode(0o555)).unwrap();
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    symlink(&readonly, cache.join("cargo")).unwrap();
    let before = tree(&target);

    let stop = Arc::new(AtomicBool::new(false));
    let flips = Arc::new(AtomicU64::new(0));
    let flipper = {
        let (stop, flips, cache, readonly, target) =
            (stop.clone(), flips.clone(), cache.clone(), readonly.clone(), target.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let _ = std::fs::remove_file(cache.join(".a"));
                let _ = symlink(&readonly, cache.join(".a"));
                let _ = std::fs::rename(cache.join(".a"), cache.join("cargo"));
                let _ = std::fs::remove_file(cache.join(".seeded"));
                let _ = std::fs::remove_file(cache.join(".b"));
                let _ = symlink(&target, cache.join(".b"));
                let _ = std::fs::rename(cache.join(".b"), cache.join("cargo"));
                flips.fetch_add(1, Ordering::Relaxed);
            }
        })
    };
    let started = Instant::now();
    let (mut calls, mut unseeded) = (0u64, 0u64);
    let intact = || target.join("registry/precious").is_file() && target.join("git/precious").is_file();
    while started.elapsed() < Duration::from_secs(10) && intact() {
        if std::fs::symlink_metadata(cache.join(".seeded")).is_err() {
            unseeded += 1;
        }
        let _ = prepare(&cache, &home, &repo);
        calls += 1;
    }
    stop.store(true, Ordering::Relaxed);
    flipper.join().unwrap();
    std::fs::set_permissions(&readonly, std::fs::Permissions::from_mode(0o755)).unwrap();
    let after = tree(&target);
    eprintln!(
        "race: calls={calls} with the marker absent~={unseeded} flips={} in {:?}; precious files deleted: {}; victim intact: {}",
        flips.load(Ordering::Relaxed),
        started.elapsed(),
        !intact(),
        after == before
    );
    assert_eq!(after, before, "the victim changed after {calls} calls in {:?}", started.elapsed());
}

/// The same while the agent swaps every place Tower touches under the cache:
/// `cargo`, `cargo/registry`, `cargo/config.toml`, `npm` and the marker, each
/// between a link to a directory or file of yours, a missing link, and a real
/// directory or file. Bounded: five seconds of attempts.
#[test]
fn seeding_holds_while_the_agent_swaps_any_component() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let target = victim(&tmp.path().join("victim"), &["registry"]);
    std::fs::write(target.join("config.toml"), "[registry]\ntoken = \"the user's own\"\n").unwrap();
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let before = tree(&target);

    let stop = Arc::new(AtomicBool::new(false));
    let swapper = {
        let (stop, cache, target) = (stop.clone(), cache.clone(), target.clone());
        std::thread::spawn(move || {
            let link = |to: &Path, at: &str| {
                let tmp_name = cache.join(format!(".l-{}", at.replace('/', "-")));
                let _ = std::fs::remove_file(&tmp_name);
                let _ = symlink(to, &tmp_name);
                let _ = std::fs::rename(&tmp_name, cache.join(at));
            };
            let mut i = 0u32;
            while !stop.load(Ordering::Relaxed) {
                i = i.wrapping_add(1);
                let _ = std::fs::remove_file(cache.join(".seeded"));
                match i % 4 {
                    0 => link(&target, "cargo"),
                    1 => {
                        // A real directory again, with links in it.
                        let _ = std::fs::remove_file(cache.join("cargo"));
                        let _ = std::fs::create_dir(cache.join("cargo"));
                        link(&target.join("registry"), "cargo/registry");
                        link(&target.join("config.toml"), "cargo/config.toml");
                    }
                    2 => {
                        link(&target.join("missing"), "cargo/registry");
                        link(&target.join("missing.toml"), "cargo/config.toml");
                        link(&target.join("marker"), ".seeded");
                    }
                    _ => {
                        let _ = std::fs::rename(cache.join("cargo"), cache.join(format!(".old-{i}")));
                        link(&target, "npm");
                    }
                }
                if i.is_multiple_of(3) {
                    let _ = std::fs::remove_file(cache.join("npm"));
                }
            }
        })
    };
    let started = Instant::now();
    let mut calls = 0u64;
    while started.elapsed() < Duration::from_secs(5) && tree(&target) == before {
        let _ = prepare(&cache, &home, &repo);
        calls += 1;
    }
    stop.store(true, Ordering::Relaxed);
    swapper.join().unwrap();
    let after = tree(&target);
    eprintln!("swaps: calls={calls} in {:?}; victim intact: {}", started.elapsed(), after == before);
    assert_eq!(after, before, "the victim changed after {calls} calls in {:?}", started.elapsed());
}

/// An ecosystem whose place in the cache is a file, a FIFO or a link (to a
/// directory of yours or to nothing) is not seeded through it, and nothing
/// waits on the FIFO; the others are seeded.
#[test]
fn an_ecosystem_whose_place_is_not_a_directory_is_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    let target = victim(&tmp.path().join("victim"), &[]);
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("cargo"), "a file").unwrap();
    nix::unistd::mkfifo(&cache.join("npm"), nix::sys::stat::Mode::from_bits_truncate(0o644)).unwrap();
    symlink(&target, cache.join("gomod")).unwrap();
    symlink(target.join("missing"), cache.join("yarn")).unwrap();
    let before = (tree(&target), tree(&cache));
    let (tx, rx) = std::sync::mpsc::channel();
    let (c, h, r) = (cache.clone(), home.clone(), repo.clone());
    std::thread::spawn(move || {
        let _ = tx.send(prepare(&c, &h, &r).map_err(|e| e.to_string()));
    });
    let real = rx.recv_timeout(Duration::from_secs(10)).expect("prepare returned").unwrap();
    assert_eq!(tree(&target), before.0, "nothing of yours changed");
    let after = tree(&cache);
    for place in ["cargo", "npm", "gomod", "yarn"] {
        assert_eq!(after.get(place), before.1.get(place), "{place} is as the agent left it");
    }
    assert_eq!(std::fs::read_to_string(real.join("pnpm-store/v3/x")).unwrap(), "pnpm", "the others are seeded");
}

/// The one place Tower opens an entry the agent names as a directory is
/// `cache/cargo`: a FIFO there is refused (`O_DIRECTORY` alone refuses it
/// before any wait; `O_NONBLOCK` is a second guard this test does not tell
/// apart) and does not make `prepare` fail, with the marker absent (seeding)
/// and present (filtering an old cargo config); the other ecosystems are
/// still seeded. Before the fix `prepare` failed here (`File exists`).
#[test]
fn a_fifo_at_cache_cargo_never_blocks_seeding() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, repo) = home_and_repo(tmp.path());
    for seeded in [false, true] {
        let cache = tmp.path().join(format!("cache-{seeded}"));
        std::fs::create_dir_all(&cache).unwrap();
        nix::unistd::mkfifo(&cache.join("cargo"), nix::sys::stat::Mode::from_bits_truncate(0o644)).unwrap();
        if seeded {
            std::fs::write(cache.join(".seeded"), "").unwrap();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (c, h, r) = (cache.clone(), home.clone(), repo.clone());
        std::thread::spawn(move || {
            let _ = tx.send(prepare(&c, &h, &r).map_err(|e| e.to_string()));
        });
        let done = rx.recv_timeout(Duration::from_secs(10));
        if done.is_err() {
            let _ = std::fs::OpenOptions::new().write(true).open(cache.join("cargo"));
        }
        let real = done.expect("prepare returned").unwrap();
        let kind = std::fs::symlink_metadata(cache.join("cargo")).unwrap().file_type();
        assert!(std::os::unix::fs::FileTypeExt::is_fifo(&kind), "seeded: {seeded}: the FIFO is left as it was");
        if !seeded {
            assert_eq!(std::fs::read_to_string(real.join("npm/_cacache/x")).unwrap(), "npm", "npm is still seeded");
        }
    }
}
