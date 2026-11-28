//! Per-goal package caches.
//!
//! Sandboxed processes may not write the user's own caches: code planted in
//! `~/.cargo/registry` or `~/.npm` would later run when the user builds
//! other projects outside any sandbox. Each goal therefore gets private
//! caches, seeded once from the user's caches with copy-on-write clones
//! (APFS clonefile: near-instant, no extra space until modified),
//! and only for the ecosystems the repository actually uses.
//!
//! Tower seeds outside any sandbox, while everything below the cache
//! directory is the agent's to write: only the directory itself is pinned
//! (`root_rules`), so any entry under it can be a link, a file or a FIFO, and
//! can change between two steps (FR-01, FR-08). Tower therefore reaches
//! nothing below the cache by path: it holds the cache open and goes through
//! directory handles opened without following links ([`Dir`]), copies in a
//! staging directory of its own that no sandbox can write ([`Staging`]), and
//! puts the copy in place with one rename into a handle.

use nix::fcntl::{AT_FDCWD, OFlag, openat, renameat};
use nix::sys::stat::{Mode, fstatat, mkdirat};
use nix::unistd::{UnlinkatFlags, unlinkat};
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

/// (marker file in the repo, source under $HOME, destination under the cache)
const SEEDS: &[(&str, &str, &str)] = &[
    ("package.json", ".npm", "npm"),
    ("pnpm-lock.yaml", "Library/pnpm/store", "pnpm-store"),
    ("yarn.lock", "Library/Caches/Yarn", "yarn"),
    ("Cargo.toml", ".cargo/registry", "cargo/registry"),
    ("Cargo.toml", ".cargo/git", "cargo/git"),
    ("go.mod", "go/pkg/mod", "gomod"),
];

/// Environment that points every common package manager at the goal's
/// private cache directory.
pub fn env(cache: &Path) -> Vec<(String, String)> {
    let p = |sub: &str| cache.join(sub).display().to_string();
    vec![
        ("npm_config_cache".into(), p("npm")),
        // pnpm 11 reads only `pnpm_config_*` (and npm warns about unknown
        // `npm_config_*` keys).
        ("pnpm_config_store_dir".into(), p("pnpm-store")),
        ("pnpm_config_cache_dir".into(), p("pnpm-cache")),
        ("YARN_CACHE_FOLDER".into(), p("yarn")),
        ("BUN_INSTALL_CACHE_DIR".into(), p("bun")),
        ("CARGO_HOME".into(), p("cargo")),
        ("GOMODCACHE".into(), p("gomod")),
        ("GOCACHE".into(), p("gobuild")),
        ("PIP_CACHE_DIR".into(), p("pip")),
        ("UV_CACHE_DIR".into(), p("uv")),
        ("XDG_CACHE_HOME".into(), p("xdg")),
        // Tools look for their configuration under the home directory, which
        // the sandbox does not let them read (git warns on every command).
        ("XDG_CONFIG_HOME".into(), p("config")),
        // The user's global git config is outside the sandbox (and may hold
        // credential helpers); git treats an unreadable one as fatal.
        ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
        // Nor the system's (Homebrew's and the Command Line Tools' set the
        // keychain credential helper): with neither, only the workspace's
        // own configuration, which Tower writes, is left. No
        // `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_0` here: the agent's shell drops
        // names with KEY in them, and a count without its key is fatal to git.
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ("GIT_TERMINAL_PROMPT".into(), "0".into()),
    ]
}

/// `~/.cargo/config.toml` as the agent may see it: the allowlist of docs/16
/// §16.8 (ADR-176/177), built from a parse of the file, never a line filter.
/// Mirrors (`[source.*]` `registry`/`replace-with`/`directory`), registry
/// indexes (`[registries.*]` `index`) and `[net]` `retry`/`git-fetch-with-cli`/
/// `offline`; a value that could carry URL credentials does not come. Everything else stays
/// behind (tokens, credential providers, `[env]`, `[build]`, aliases…), and a
/// file that does not parse gives an empty copy.
fn without_credentials(config: &str) -> String {
    use toml::{Table, Value};
    let Ok(doc) = config.parse::<Table>() else { return String::new() };
    // A string that could carry URL credentials goes whole (stricter than §16.8's stripping: a mirror cannot be read
    // without them, and a stripped copy can collide with another source cargo then refuses); numbers and switches
    // stay; nothing else.
    let keep = |value: &Value| match value {
        Value::String(s) => carries_no_userinfo(s).then(|| value.clone()),
        Value::Integer(_) | Value::Boolean(_) => Some(value.clone()),
        _ => None,
    };
    // `[source.NAME]` and `[registries.NAME]`: only the named keys of each entry.
    let entries = |table: &str, keys: &[&str]| -> Table {
        let mut out = Table::new();
        for (name, entry) in doc.get(table).and_then(Value::as_table).into_iter().flatten() {
            // A name can be a URL too (`cargo vendor` names a registry's source after its index): one carrying
            // credentials goes whole, and any replacement naming it with it (below).
            if !carries_no_userinfo(name) {
                continue;
            }
            let kept: Table = entry
                .as_table()
                .into_iter()
                .flatten()
                .filter(|(k, _)| keys.contains(&k.as_str()))
                .filter_map(|(k, v)| Some((k.clone(), keep(v)?)))
                .collect();
            if !kept.is_empty() {
                out.insert(name.clone(), Value::Table(kept));
            }
        }
        out
    };
    // What is left must be sources cargo accepts: each (but crates-io, which is built in) with a location of its own,
    // and each `replace-with` naming a source or a registry that is there. A source whose location was not kept (a
    // `local-registry`, a `git` source, the block `cargo vendor` writes) goes, then any replacement naming it, until
    // nothing changes; without a replacement cargo builds from crates.io.
    let mut sources = entries("source", &["registry", "replace-with", "directory"]);
    let registries = entries("registries", &["index"]);
    loop {
        let before = sources.len();
        sources.retain(|name, entry| {
            entry.as_table().is_some_and(|t| {
                if name == "crates-io" {
                    !t.is_empty()
                } else {
                    t.contains_key("registry") || t.contains_key("directory")
                }
            })
        });
        let names: std::collections::HashSet<String> = sources.keys().chain(registries.keys()).cloned().collect();
        let mut dropped = false;
        for (_, entry) in sources.iter_mut() {
            let Some(entry) = entry.as_table_mut() else { continue };
            if entry.get("replace-with").and_then(Value::as_str).is_some_and(|to| !names.contains(to)) {
                entry.remove("replace-with");
                dropped = true;
            }
        }
        if !dropped && sources.len() == before {
            break;
        }
    }
    let mut out = Table::new();
    for (table, kept) in [("source", sources), ("registries", registries)] {
        if !kept.is_empty() {
            out.insert(table.into(), Value::Table(kept));
        }
    }
    let net: Table = doc
        .get("net")
        .and_then(Value::as_table)
        .into_iter()
        .flatten()
        .filter(|(k, _)| ["retry", "git-fetch-with-cli", "offline"].contains(&k.as_str()))
        .filter_map(|(k, v)| Some((k.clone(), keep(v)?)))
        .collect();
    if !net.is_empty() {
        out.insert("net".into(), Value::Table(net));
    }
    toml::to_string(&out).unwrap_or_default()
}

/// Text that can carry no URL credentials: userinfo needs a literal `@`,
/// however a URL parser splits the rest (`sparse+http://u:p\w@`, `http:tok@`,
/// a tab it removes), so none may hold one. The one exception is a lone ssh
/// user (`ssh://git@host/index`, no secret), with no other `@` after it.
fn carries_no_userinfo(text: &str) -> bool {
    !text.contains('@') || text.strip_prefix("ssh://git@").is_some_and(|rest| !rest.contains('@'))
}

/// Creates the goal's cache directory and seeds it once from the user's
/// caches for the ecosystems found in `repo`. Seeding is best effort: a
/// failed clone leaves an empty cache, which only costs downloads, and so
/// does an ecosystem whose place in the cache is not a plain directory
/// (the agent's doing): Tower seeds nothing through it.
pub fn prepare(cache: &Path, home: &Path, repo: &Path) -> std::io::Result<PathBuf> {
    prepare_with(cache, home, repo, clone_tree)
}

/// How a whole tree is cloned: [`clone_tree`], `false` when it cannot.
type CloneTree = fn(&Path, &Path) -> bool;

/// The longest `cargo/config.toml` Tower reads from a cache. A cargo
/// configuration is a few KB; the agent's file is read at every `prepare`
/// (every 2 s while its processes listen), so it is never read whole.
const MAX_CARGO_CONFIG: u64 = 1 << 20;

/// [`prepare`], cloning with `clone` (a test makes it fail as a clone without
/// reflinks does on Linux, to take the copy that follows).
fn prepare_with(cache: &Path, home: &Path, repo: &Path, clone: CloneTree) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(cache)?;
    // What a Tower that stopped mid-seed left beside the cache goes first,
    // seeded or not: once the marker is there nothing else would remove it.
    for left in leftover_staging(cache) {
        let _ = std::fs::remove_dir_all(left);
    }
    // The cache directory is Tower's own path and the agent cannot replace it;
    // a link there would still not be followed.
    let root = Dir::open(cache)?;
    // Anything at the marker, a link included, means seeded: the agent can
    // delete it or put it back whenever it likes, which only decides whether
    // seeding runs again.
    if !root.has(".seeded") {
        for (needs, from, to) in SEEDS {
            let src = home.join(from);
            if repo.join(needs).exists() && src.is_dir() {
                seed(&root, cache, &src, to, clone);
            }
        }
        // Cargo reads its configuration from CARGO_HOME; the agent reads
        // the cache, so the copy keeps no credentials. Best effort like the
        // rest: what fails here holds nothing of yours.
        let cargo_config = home.join(".cargo/config.toml");
        if repo.join("Cargo.toml").exists()
            && cargo_config.is_file()
            && let Ok(text) = std::fs::read_to_string(&cargo_config)
            && let Some(cargo) = root.subdir("cargo", true)
        {
            let _ = cargo.replace("config.toml", &without_credentials(&text));
        }
        root.create(".seeded");
    } else if let Some(cargo) = root.subdir("cargo", false)
        && let Some(text) = cargo.read_file("config.toml", MAX_CARGO_CONFIG)
    {
        // Seeded before copies were filtered. One too long to read whole, or
        // a hard link, is no copy Tower made, and goes unread like one that
        // does not parse. An old copy that cannot be replaced is an error,
        // as before (the jail still writes its profile: `agent_jail`).
        let clean = text.as_deref().map(without_credentials).unwrap_or_default();
        if text.is_none_or(|text| clean.trim_end() != text.trim_end()) {
            cargo.replace("config.toml", &clean)?;
        }
    }
    Ok(crate::paths::real(cache))
}

/// Seeds `to` (one or two components below the cache) from `src`, when
/// nothing is there yet. The clone, or the copy when it fails, is made in a
/// [`Staging`] directory and renamed into the handle of its parent: a link
/// or a file the agent puts at `to` meanwhile makes the rename fail (a
/// directory is never renamed over a non-directory), and an empty directory
/// it puts there is replaced.
fn seed(root: &Dir, cache: &Path, src: &Path, to: &str, clone: CloneTree) {
    let sub;
    let (parent, leaf) = match to.split_once('/') {
        Some((dir, leaf)) => {
            let Some(dir) = root.subdir(dir, true) else { return };
            sub = dir;
            (&sub, leaf)
        }
        None => (root, to),
    };
    if parent.has(leaf) {
        return;
    }
    let Some(staging) = Staging::new(cache) else { return };
    // A clone that failed part-way (`cp --reflink=always` on a filesystem
    // without reflinks) leaves a partial copy behind (F-114); it stays in the
    // staging directory, and the copy goes to a name of its own, so it lands
    // whole (not at `npm/.npm/...`).
    let cloned = staging.0.join("clone");
    let staged = if clone(src, &cloned) {
        cloned
    } else {
        let copied = staging.0.join("copy");
        copy_tree(src, &copied);
        copied
    };
    if std::fs::symlink_metadata(&staged).is_ok_and(|m| m.is_dir()) {
        let _ = renameat(AT_FDCWD, &staged, &parent.0, leaf);
    }
}

/// `cp`, when a whole-tree clone is not possible: file by file, still
/// copy-on-write where the file system can.
fn copy_tree(src: &Path, dst: &Path) {
    let copy_args: &[&str] = if cfg!(target_os = "macos") { &["-cR"] } else { &["--reflink=auto", "-a"] };
    let _ = std::process::Command::new("/bin/cp")
        .args(copy_args)
        .arg(src)
        .arg(dst)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// A directory under the goal's cache, held open. Every step below it goes
/// through this handle by a single name, and nothing it opens is followed
/// if it is a link or waited on if it is a FIFO: whatever the agent swaps
/// in meanwhile, the handle stays the directory Tower opened inside the
/// cache. (The agent can rename that directory, but only to a place it can
/// write itself.)
struct Dir(OwnedFd);

impl Dir {
    const FLAGS: OFlag = OFlag::O_RDONLY
        .union(OFlag::O_DIRECTORY)
        .union(OFlag::O_NOFOLLOW)
        .union(OFlag::O_NONBLOCK)
        .union(OFlag::O_CLOEXEC);

    fn open(path: &Path) -> std::io::Result<Dir> {
        Ok(Dir(openat(AT_FDCWD, path, Self::FLAGS, Mode::empty())?))
    }

    /// The directory `name` in this one (made first when `create`), or
    /// `None` when it is anything else, a link to a directory included.
    fn subdir(&self, name: &str, create: bool) -> Option<Dir> {
        if create {
            let _ = mkdirat(&self.0, name, Mode::from_bits_truncate(0o755));
        }
        openat(&self.0, name, Self::FLAGS, Mode::empty()).ok().map(Dir)
    }

    /// Whether anything is at `name`, a link included (not followed).
    fn has(&self, name: &str) -> bool {
        fstatat(&self.0, name, nix::fcntl::AtFlags::AT_SYMLINK_NOFOLLOW).is_ok()
    }

    /// The text of `name` when it is a regular file (bytes that are not
    /// UTF-8 replaced), `Some(None)` when it is none Tower made: longer than
    /// `max` bytes (no more than `max + 1` are read), or a file with another
    /// name too (a hard link, whose text may be a file of yours: not read).
    fn read_file(&self, name: &str, max: u64) -> Option<Option<String>> {
        use std::os::unix::fs::MetadataExt;
        let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_NOCTTY | OFlag::O_CLOEXEC;
        let file = std::fs::File::from(openat(&self.0, name, flags, Mode::empty()).ok()?);
        let meta = file.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        if meta.nlink() > 1 {
            return Some(None);
        }
        let mut bytes = Vec::new();
        (&file).take(max.saturating_add(1)).read_to_end(&mut bytes).ok()?;
        Some((bytes.len() as u64 <= max).then(|| String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// Puts a new file holding `text` at `name`: written under a fresh name
    /// and renamed over it, so a link there is replaced, not written through,
    /// and no file already there is ever opened for writing.
    fn replace(&self, name: &str, text: &str) -> std::io::Result<()> {
        let fresh = format!(".{name}.{}", unique());
        let flags = OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        let mut file = std::fs::File::from(openat(&self.0, fresh.as_str(), flags, Mode::from_bits_truncate(0o644))?);
        let done = file.write_all(text.as_bytes()).and_then(|()| Ok(renameat(&self.0, fresh.as_str(), &self.0, name)?));
        if done.is_err() {
            let _ = unlinkat(&self.0, fresh.as_str(), UnlinkatFlags::NoRemoveDir);
        }
        done
    }

    /// Creates an empty file at `name` unless anything is there.
    fn create(&self, name: &str) {
        let flags = OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        let _ = openat(&self.0, name, flags, Mode::from_bits_truncate(0o644));
    }
}

/// A fresh directory of Tower's own beside the cache (in its parent, which
/// no sandbox may write: `goals/<id>`, `verify-cache/<goal>` or
/// `checks/<project>`), where a seed is cloned or copied before it goes into
/// the cache. Removed with whatever is left in it when dropped; ones a
/// Tower that stopped mid-seed left are [`leftover_staging`].
struct Staging(PathBuf);

impl Staging {
    fn new(cache: &Path) -> Option<Staging> {
        let path = cache.parent()?.join(format!("{}{}", staging_prefix(cache, true)?, unique()));
        std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).create(&path).ok()?;
        Some(Staging(path))
    }
}

/// How the name of every staging directory beside `cache` starts, or, when
/// `ours`, of this process's: its id and when it first prepared a cache, so a
/// later Tower given the same id does not take a dead one's for its own.
fn staging_prefix(cache: &Path, ours: bool) -> Option<String> {
    static PROCESS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let all = format!(".{}.seeding-", cache.file_name()?.to_string_lossy());
    if !ours {
        return Some(all);
    }
    let process = PROCESS.get_or_init(|| {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        format!("{}.{nanos}", std::process::id())
    });
    Some(format!("{all}{process}-"))
}

/// The staging directories beside `cache` that a Tower which stopped
/// mid-seed left, each a clone of one of your caches (a real copy where the
/// file system cannot clone): all but this process's, since one Tower runs
/// per data folder (`Paths::lock`).
pub(crate) fn leftover_staging(cache: &Path) -> Vec<PathBuf> {
    let (Some(parent), Some(all), Some(ours)) =
        (cache.parent(), staging_prefix(cache, false), staging_prefix(cache, true))
    else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(&all) && !name.starts_with(&ours)
        })
        .map(|e| e.path())
        .collect()
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A name no other call in this process uses.
fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    format!("{}-{nanos}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Clones a whole directory tree in one call (APFS `clonefile`, which
/// takes directories): about ten times faster than `cp -cR` going file by
/// file through a cache of tens of thousands of entries. `false` when it
/// cannot (another volume or file system); the caller copies instead.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn clone_tree(src: &Path, dst: &Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn clonefile(src: *const std::ffi::c_char, dst: *const std::ffi::c_char, flags: u32) -> std::ffi::c_int;
    }
    const CLONE_NOFOLLOW: u32 = 0x0001;
    let (Ok(s), Ok(d)) = (CString::new(src.as_os_str().as_bytes()), CString::new(dst.as_os_str().as_bytes())) else {
        return false;
    };
    // SAFETY: both arguments are valid NUL-terminated paths that outlive
    // the call; clonefile only reads them.
    unsafe { clonefile(s.as_ptr(), d.as_ptr(), CLONE_NOFOLLOW) == 0 }
}

/// On Linux, attempts Btrfs/XFS reflink cloning via `cp --reflink=always -a`
/// so cache seeding stays copy-on-write when supported by the filesystem.
#[cfg(target_os = "linux")]
fn clone_tree(src: &Path, dst: &Path) -> bool {
    std::process::Command::new("cp")
        .args(["--reflink=always", "-a"])
        .arg(src)
        .arg(dst)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn clone_tree(_src: &Path, _dst: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_only_the_ecosystems_in_use() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(home.join(".npm/_cacache")).unwrap();
        std::fs::write(home.join(".npm/_cacache/x"), "pkg").unwrap();
        std::fs::create_dir_all(home.join(".cargo/registry")).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("package.json"), "{}").unwrap();

        let cache = prepare(&tmp.path().join("cache"), &home, &repo).unwrap();
        assert_eq!(std::fs::read_to_string(cache.join("npm/_cacache/x")).unwrap(), "pkg");
        assert!(!cache.join("cargo/registry").exists(), "no Cargo.toml, no cargo cache");
        assert!(env(&cache).iter().any(|(k, v)| k == "npm_config_cache" && v.ends_with("/npm")));
    }

    /// A Tower that stopped mid-seed leaves its staging directory beside the
    /// cache, a clone of one of your caches (a real copy where the file system
    /// cannot clone). The next `prepare` removes it, also once the cache is
    /// seeded (when nothing else would), and whatever process id that Tower
    /// had, this one's included (ids are reused). This process's own staging
    /// directory, in use, and everything else beside the cache stay.
    #[test]
    fn a_seed_left_by_a_tower_that_stopped_goes_at_the_next_prepare() {
        let tmp = tempfile::tempdir().unwrap();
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
            for name in &left {
                assert!(!goal.join(name).exists(), "seeded: {seeded}: {name} is left");
            }
            assert!(in_use.0.is_dir(), "seeded: {seeded}: this process's own staging directory stays");
            assert!(goal.join("contract.json").is_file(), "seeded: {seeded}: the rest stays");
        }
        assert_eq!(std::fs::read_to_string(cache.join("npm/_cacache/x")).unwrap(), "pkg");
    }

    /// The agent's git reads neither the system configuration (Homebrew's
    /// sets the keychain credential helper) nor yours, so it runs no
    /// credential helper, and it never prompts. This holds both as the
    /// verifier passes the environment and as the agent's shell gets it:
    /// the tower-goal extension drops credential-looking names
    /// (`scrubEnv` in policy.ts), and what is left must still be an
    /// environment git accepts.
    #[test]
    fn agent_git_runs_no_credential_helper_and_reads_no_system_config() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let system = tmp.path().join("system-gitconfig");
        let helper =
            |name: &str| format!("[credential]\n\thelper = \"!touch {}; true\"\n", tmp.path().join(name).display());
        std::fs::write(&system, format!("[tower]\n\tprobe = yes\n{}", helper("system-helper-ran"))).unwrap();
        std::fs::write(tmp.path().join(".gitconfig"), helper("global-helper-ran")).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        let credential_looking = |k: &str| {
            let k = k.to_ascii_uppercase();
            ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "AUTH", "COOKIE", "SESSION"]
                .iter()
                .any(|w| k.contains(w))
        };
        for scrubbed in [false, true] {
            let vars: Vec<_> = env(&tmp.path().join("cache"))
                .into_iter()
                .filter(|(k, _)| !scrubbed || !credential_looking(k))
                .collect();
            let git = |args: &[&str], input: Option<&str>| {
                let mut c = std::process::Command::new("git");
                c.args(args)
                    .current_dir(&repo)
                    .env_clear()
                    .env("PATH", std::env::var("PATH").unwrap_or_default())
                    .env("HOME", tmp.path())
                    .env("GIT_CONFIG_SYSTEM", &system)
                    .envs(vars.iter().cloned())
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped());
                let mut child = c.spawn().unwrap();
                if let Some(text) = input {
                    std::io::Write::write_all(&mut child.stdin.take().unwrap(), text.as_bytes()).unwrap();
                }
                drop(child.stdin.take());
                child.wait_with_output().unwrap()
            };
            let init = git(&["init", "--quiet"], None);
            assert!(init.status.success(), "scrubbed: {scrubbed}: {}", String::from_utf8_lossy(&init.stderr));
            let status = git(&["status", "--porcelain"], None);
            assert!(status.status.success(), "scrubbed: {scrubbed}: {}", String::from_utf8_lossy(&status.stderr));
            let probe = git(&["config", "--get", "tower.probe"], None);
            assert!(String::from_utf8_lossy(&probe.stdout).trim().is_empty(), "the system configuration is not read");
            git(&["credential", "fill"], Some("protocol=https\nhost=example.com\n\n"));
            assert!(!tmp.path().join("system-helper-ran").exists(), "the system credential helper did not run");
            assert!(!tmp.path().join("global-helper-ran").exists(), "your credential helper did not run");
            let helpers = git(&["config", "--get-all", "credential.helper"], None);
            assert!(String::from_utf8_lossy(&helpers.stdout).trim().is_empty(), "no credential helper is configured");
        }
        assert!(env(Path::new("/c")).contains(&("GIT_TERMINAL_PROMPT".into(), "0".into())));
    }

    /// The goal's copy of `~/.cargo/config.toml` is the allowlist of docs/16
    /// §16.8: mirrors and registry indexes, a few `[net]` settings, nothing
    /// else, and no URL carrying credentials. The cache is readable to the agent.
    #[test]
    fn cargo_config_reaches_the_cache_without_credentials() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(home.join(".cargo")).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(
            home.join(".cargo/config.toml"),
            r#"[source.crates-io]
replace-with = "mirror"

[source.mirror]
registry = "sparse+https://mirror.example.com/index/"

[source.private]
registry = "sparse+https://ada:mirrorpw0015@private.example.com/index/"

[registry]
token = "cio_registrytoken0001"
global-credential-providers = ["cargo:token", "cargo:macos-keychain"]

[registries.corp]
index = "sparse+https://corp.example.com/index/"
token = "Bearer corptoken0002"
credential-provider = [
    "cargo:token-from-stdout",
    "/usr/local/bin/corp-cred0003",
]

[credential-alias]
corp-login = ["/usr/local/bin/aliascred0004", "--secret"]

[http]
proxy = "http://ada:proxypass0005@proxy.example.com:8080"

[net]
retry = 3
git-fetch-with-cli = true

[build]
jobs = 4
rustflags = ["-C", "link-arg=-Wl,--token=buildflag0006"]

[env]
OPENAI_API_KEY = "sk-envkey0007"
DEPLOY = { value = """
envmultiline0008
""", force = true }

[patch.crates-io]
keyring = { path = "../keyring" }

[alias]
keygen = "run --bin keygen"
"#,
        )
        .unwrap();

        let cache = prepare(&tmp.path().join("cache"), &home, &repo).unwrap();
        let copied = std::fs::read_to_string(cache.join("cargo/config.toml")).unwrap();
        for secret in [
            "0001",
            "0002",
            "0003",
            "0004",
            "0005",
            "0006",
            "0007",
            "0008",
            "0015",
            "cargo:macos-keychain",
            "keygen",
            "jobs",
        ] {
            assert!(!copied.contains(secret), "{secret} left in:\n{copied}");
        }
        let kept: toml::Table = copied.parse().unwrap();
        assert_eq!(kept["source"]["crates-io"]["replace-with"].as_str(), Some("mirror"));
        assert_eq!(kept["source"]["mirror"]["registry"].as_str(), Some("sparse+https://mirror.example.com/index/"));
        assert_eq!(kept["registries"]["corp"]["index"].as_str(), Some("sparse+https://corp.example.com/index/"));
        assert_eq!(kept["net"]["retry"].as_integer(), Some(3));
        assert_eq!(kept["net"]["git-fetch-with-cli"].as_bool(), Some(true));
        // A mirror whose URL carries credentials does not come through at all: without them it cannot be read, and
        // a stripped copy can collide with another source cargo then refuses.
        assert!(kept["source"].get("private").is_none(), "{copied}");

        // The spellings a line filter missed: whatever the form, nothing outside the allowlist comes through.
        for (config, secret) in [
            ("env = {\n  OPENAI_API_KEY = \"sk-ml0009\",\n}\n", "0009"),
            ("\u{feff}[env]\nOPENAI_API_KEY = \"sk-bom0010\"\n", "0010"),
            ("[env.GITHUB_TOKEN]\nvalue = \"ghp_table0011\"\n", "0011"),
            ("\"env\".KEY = \"quoted0012\"\n", "0012"),
            (
                "[registries.corp]\nindex = \"https://corp.example.com/i\"\nextra = { a = \"x\",\n  b = \"nested0013\" }\n",
                "0013",
            ),
            ("not toml at all = = \"broken0014\"\n", "0014"),
            ("[source.m]\nregistry = \"HTTPS://tok0017@m.example.com/i/\"\n", "0017"),
            // `cargo vendor` names an alternate registry's source after its index URL, credentials and all.
            (
                "[source.\"sparse+https://u:name0019@corp.example.com/index/\"]\nregistry = \"sparse+https://corp.example.com/index/\"\nreplace-with = \"vendored\"\n[source.vendored]\ndirectory = \"vendor\"\n",
                "0019",
            ),
            (
                "[registries.\"https://u:name0020@host.example.com/x\"]\nindex = \"https://host.example.com/x\"\n",
                "0020",
            ),
            // A password with a space or a quote in it is still userinfo: only `/?#` end an authority.
            ("[source.m]\nregistry = \"sparse+https://bob:hunter 0021@m.example.com/\"\n", "0021"),
            ("[registries.r]\nindex = \"sparse+https://bob:se\\\"cr'0022@r.example.com/\"\n", "0022"),
            // However a URL parser splits it (a backslash a sparse URL keeps, no `//`, a tab it removes): no `@`,
            // no userinfo, so a value with one does not come.
            ("[source.m]\nregistry = 'sparse+http://user:pa\\ss0023@m.example.com/bs/'\n", "0023"),
            ("[source.m]\nregistry = \"http:///u:p0024@m.example.com/\"\n", "0024"),
            ("[source.m]\nregistry = \"http:tok0025@m.example.com/\"\n", "0025"),
            ("[registries.r]\nindex = \"sparse+ht\\ttp://tok0026@r.example.com/\"\n", "0026"),
            ("[registries.\"ssh://git@h.example.com/x?u=tok0027@y\"]\nindex = \"https://h.example.com/x\"\n", "0027"),
        ] {
            let out = without_credentials(config);
            assert!(!out.contains(secret), "{secret} left in:\n{out}");
            // What is left is a configuration cargo reads: valid, with no `[env]` header left behind.
            let parsed: toml::Table = out.parse().unwrap_or_else(|e| panic!("{e}:\n{out}"));
            assert!(!parsed.contains_key("env"), "{out}");
        }
        // A replacement whose source did not come through is left out too: cargo refuses a `replace-with` that
        // names no source.
        let local = without_credentials(
            "[source.crates-io]\nreplace-with = \"local\"\n[source.local]\nlocal-registry = \"/x\"\n",
        );
        assert!(!local.contains("replace-with"), "{local}");
        // A mirror under `[registries]` is a replacement cargo takes too (the usual Artifactory setup)…
        let corp = without_credentials(
            "[source.crates-io]\nreplace-with = \"corp\"\n[registries.corp]\nindex = \"sparse+https://corp.example.com/index/\"\n",
        );
        let corp_t: toml::Table = corp.parse().unwrap();
        assert_eq!(corp_t["source"]["crates-io"]["replace-with"].as_str(), Some("corp"), "{corp}");
        // …and one with credentials in its URL goes, with the replacement naming it.
        let corp = without_credentials(
            "[source.crates-io]\nreplace-with = \"corp\"\n[registries.corp]\nindex = \"sparse+https://u:pw0018@corp.example.com/index/\"\n",
        );
        assert!(!corp.contains("0018") && !corp.contains("replace-with"), "{corp}");
        // Two sources that differ only by credentials are not made one (cargo refuses two sources with one URL).
        let twins = without_credentials(
            "[source.a]\nregistry = \"sparse+https://tok@m.example.com/idx/\"\n[source.b]\nregistry = \"sparse+https://m.example.com/idx/\"\n",
        );
        assert_eq!(twins.matches("m.example.com/idx/").count(), 1, "{twins}");
        // A chain whose end did not come through, and the block `cargo vendor` writes (a git source replaced by a
        // vendor directory): what is left names only sources that are there, each with a location of its own.
        for config in [
            "[source.crates-io]\nreplace-with = \"b\"\n[source.b]\ngit = \"https://x.example.com/b\"\nreplace-with = \"c\"\n[source.c]\nlocal-registry = \"/c\"\n",
            "[source.crates-io]\nreplace-with = \"vendored-sources\"\n[source.\"git+https://github.com/x/y?rev=abc\"]\ngit = \"https://github.com/x/y\"\nrev = \"abc\"\nreplace-with = \"vendored-sources\"\n[source.vendored-sources]\ndirectory = \"vendor\"\n",
            "[source.a]\nreplace-with = \"b\"\nregistry = \"https://a.example.com/i\"\n[source.b]\nreplace-with = \"a\"\ngit = \"https://b.example.com\"\n",
        ] {
            let out = without_credentials(config);
            let t: toml::Table = out.parse().unwrap();
            let empty = toml::Table::new();
            let sources = t.get("source").and_then(toml::Value::as_table).unwrap_or(&empty);
            let registries = t.get("registries").and_then(toml::Value::as_table).unwrap_or(&empty);
            for (name, entry) in sources {
                let entry = entry.as_table().unwrap();
                assert!(
                    name == "crates-io" || entry.contains_key("registry") || entry.contains_key("directory"),
                    "{name} has no location:\n{out}"
                );
                if let Some(to) = entry.get("replace-with").and_then(toml::Value::as_str) {
                    assert!(sources.contains_key(to) || registries.contains_key(to), "{name} → {to} dangles:\n{out}");
                }
            }
        }
        let ssh = without_credentials("[registries.corp]\nindex = \"ssh://git@git.example.com/index\"\n");
        assert!(ssh.contains("ssh://git@git.example.com/index"), "a lone ssh user is not a credential: {ssh}");

        // Many sources are one pass, not one per pair: the agent can write this file, and it is read again at every run.
        // Timed against itself, so a busy machine slows both sides alike: four times the sources take about four times
        // as long, where one pass per pair takes ten or more (the best of three each, taken in turn). A bound in seconds
        // failed one pass on a machine busy with other tests, and a machine a fifth faster would let one per pair through.
        let many = |n: usize| -> String {
            (0..n)
                .map(|i| format!("[source.s{i}]\nregistry = \"https://m.example.com/{i}\"\nreplace-with = \"zz\"\n"))
                .chain(["[registries.zz]\nindex = \"https://zz.example.com/i\"\n".to_string()])
                .collect()
        };
        let (few, four_times) = (many(10_000), many(40_000));
        let timed = |config: &str| {
            let started = std::time::Instant::now();
            let _ = without_credentials(config);
            started.elapsed()
        };
        let (mut small, mut large) = (std::time::Duration::MAX, std::time::Duration::MAX);
        for _ in 0..3 {
            small = small.min(timed(&few));
            large = large.min(timed(&four_times));
        }
        let ratio = large.as_secs_f64() / small.as_secs_f64();
        assert!(ratio < 8.0, "four times the sources took {ratio:.1} times as long ({small:?}, then {large:?})");

        // A cache seeded before the filter loses its copy's token too.
        std::fs::write(cache.join("cargo/config.toml"), "[registry]\ntoken = \"cio_oldseed0016\"\n").unwrap();
        prepare(&cache, &home, &repo).unwrap();
        assert!(!std::fs::read_to_string(cache.join("cargo/config.toml")).unwrap().contains("0016"));
    }
}

#[cfg(test)]
mod link_tests;

#[cfg(test)]
mod seam_tests;
