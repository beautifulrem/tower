//! What a verification checkout's tracked files hold right after git checked
//! a revision out there, before any code ran in it, and the check that a
//! reset brought them back (FR-02).
//!
//! Code under test (the snapshot's setup, the criteria) runs in the checkout
//! and can write its `.git/index` and `.git/objects`. A file whose index entry
//! is marked skip-worktree (or assume-unchanged) keeps what it holds through
//! `reset --hard`, and git checks no blob's, subtree's or commit's hash when a
//! reset checks it out, so an object written under another's id is what the
//! reset writes (`docs/backend-evolution/evidence/FR-02.md`). git sees nothing
//! wrong afterwards, so Tower does not ask it. What Tower knows of the revision
//! is recorded first, before any code under test ran in the checkout: every
//! path `ls-tree` lists, and each file's size, its owner's executable bit and
//! a digest of its bytes as git wrote them (after any conversion the
//! revision's own attributes ask for, which a reset repeats). After a reset
//! every recorded path must hold the same again, read without following a
//! link and never past the recorded size.
//!
//! What "before any code under test ran" means: the base is recorded right
//! after git checked it out from your repository. The snapshot is recorded
//! right after the switch to it, which comes after the base phase (the base's
//! setup, with the network, and the base's criteria) ran in the same checkout;
//! that is your code and your dependencies, trusted by design. The snapshot's
//! objects are each hashed as its fetch brought them, but an object it shares
//! with the base (and the commit's own tree, read through them) was already
//! there; code of the base phase that forged one would be recorded as the
//! snapshot's.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{Git, GitError, Result};

/// What one tracked path holds on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Held {
    /// A regular file: its size, its owner's executable bit (the one git
    /// records and restores) and the digest of its bytes.
    File {
        len: u64,
        exec: bool,
        digest: [u8; 32],
    },
    /// A symbolic link, by the digest of its target.
    Link([u8; 32]),
    /// A submodule's commit: git checks nothing out there.
    Gitlink,
    Missing,
    /// Anything else: a directory, a pipe, a path through a link.
    Other,
}

/// A revision's tracked files as a verification checkout held them right
/// after git checked it out ([`Git::checked_out`]).
#[derive(Debug, Clone)]
pub struct CheckedOut {
    rev: String,
    files: Vec<(String, Held)>,
}

impl CheckedOut {
    /// The revision recorded.
    pub fn rev(&self) -> &str {
        &self.rev
    }

    /// Every path the revision tracks (what `ls-files` lists in a clean
    /// checkout of it), whatever the checkout's index says now.
    pub fn paths(&self) -> Vec<String> {
        self.files.iter().map(|(p, _)| p.clone()).collect()
    }

    /// Every recorded path holds what it held when recorded, or the error
    /// names the first that does not.
    fn check(&self, dir: &Path) -> Result<()> {
        let mut dirs = HashSet::new();
        let mut differ =
            self.files.iter().filter(|(p, was)| *was != Held::Gitlink && held(dir, p, &mut dirs, Some(was)) != *was);
        match differ.next() {
            None => Ok(()),
            Some((path, _)) => {
                Err(GitError::NotAsCheckedOut { rev: self.rev.clone(), path: path.clone(), more: differ.count() })
            }
        }
    }
}

impl Git {
    /// Records what `dir`, a verification checkout git has just checked
    /// `rev` out in, holds of `rev`'s tracked files. Only right after that
    /// checkout and before any code runs there: `ls-tree` reads the
    /// checkout's objects, which code under test can rewrite. Two tracked
    /// paths that are one file there are an error ([`GitError::OneFile`]), and
    /// so is a path that is not there as the revision tracks it (a file, a
    /// link: [`GitError::NotAsTracked`]).
    pub fn checked_out(&self, dir: &Path, rev: &str) -> Result<CheckedOut> {
        let out = self.ws_run(dir, &["ls-tree", "-r", "-z", "--full-tree", rev])?;
        // Read lossily: a path that is not UTF-8 would be recorded as missing, and never compared.
        if out.contains(char::REPLACEMENT_CHARACTER) {
            return Err(GitError::Invalid(format!("{rev} tracks a path that is not UTF-8; Tower cannot check it")));
        }
        let mut dirs = HashSet::new();
        let mut files = Vec::new();
        // Two tracked paths that are one file here (`Math.js` and `math.js` on
        // APFS) hold whichever git wrote last, which can be the other path's
        // bytes, and a reset can swap them: refused, as neither can be checked.
        let mut seen: HashMap<(u64, u64), String> = HashMap::new();
        // `<mode> <type> <id>\t<path>`, each ended by a NUL.
        for entry in out.split('\0').filter(|e| !e.is_empty()) {
            let (meta, path) = entry
                .split_once('\t')
                .ok_or_else(|| GitError::Invalid(format!("unexpected ls-tree output: {entry}")))?;
            let held = if meta.starts_with("160000 ") { Held::Gitlink } else { held(dir, path, &mut dirs, None) };
            // As tracked: a file where the revision has one, a link where it
            // has a link. Anything else (a case-insensitive file system can put
            // a directory, or a link to elsewhere, at a tracked file's path
            // before any code ran) is no file Tower can check.
            let as_tracked = match held {
                Held::File { .. } => meta.starts_with("100"),
                Held::Link(_) => meta.starts_with("120000 "),
                Held::Gitlink => true,
                Held::Missing | Held::Other => false,
            };
            if !as_tracked {
                return Err(GitError::NotAsTracked { rev: rev.to_string(), path: path.to_string() });
            }
            if matches!(held, Held::File { .. } | Held::Link(_)) {
                let m = std::fs::symlink_metadata(dir.join(path))
                    .map_err(|e| GitError::Invalid(format!("{path} in the verification checkout: {e}")))?;
                if let Some(first) = seen.insert((m.dev(), m.ino()), path.to_string()) {
                    return Err(GitError::OneFile { rev: rev.to_string(), first, second: path.to_string() });
                }
            }
            files.push((path.to_string(), held));
        }
        Ok(CheckedOut { rev: rev.to_string(), files })
    }

    /// Puts every tracked file of a verification checkout back to the
    /// revision `c` recorded ([`Git::reset_tracked`]), then checks that each
    /// holds what it held when recorded: whatever code under test did to
    /// the checkout's index or objects, the files are the revision's or this
    /// is an error ([`GitError::NotAsCheckedOut`]).
    pub fn reset_to(&self, dir: &Path, c: &CheckedOut) -> Result<()> {
        self.reset_tracked(dir, &c.rev)?;
        c.check(dir)
    }
}

/// What `root/rel` holds, read without following a link: none among its
/// directories (each looked at once per check, in `dirs`), and none at the
/// path itself but as a link. With `was`, as a check against it: a file is
/// read only where it could still hold what `was` says ([`file`]).
fn held(root: &Path, rel: &str, dirs: &mut HashSet<PathBuf>, was: Option<&Held>) -> Held {
    let path = Path::new(rel);
    if path.is_absolute() || path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Held::Other;
    }
    let mut at = root.to_path_buf();
    if let Some(parent) = path.parent() {
        for part in parent.components() {
            at.push(part);
            if dirs.contains(&at) {
                continue;
            }
            match std::fs::symlink_metadata(&at) {
                Ok(m) if m.is_dir() => {
                    dirs.insert(at.clone());
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Held::Missing,
                _ => return Held::Other,
            }
        }
    }
    let target = root.join(path);
    match std::fs::symlink_metadata(&target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Held::Missing,
        Ok(m) if m.file_type().is_symlink() => match std::fs::read_link(&target) {
            Ok(to) => Held::Link(Sha256::digest(to.as_os_str().as_encoded_bytes()).into()),
            Err(_) => Held::Other,
        },
        // A file where a link was recorded differs, unread.
        Ok(m) if m.is_file() && was.is_some_and(|w| !matches!(w, Held::File { .. })) => Held::Other,
        Ok(m) if m.is_file() => file(&target, was).unwrap_or(Held::Other),
        _ => Held::Other,
    }
}

/// A regular file: its size, its owner's executable bit and the digest of
/// its bytes. Opened without following a link or blocking (a pipe put there
/// meanwhile), then checked to be a file. As a check against `was`, it is not
/// read when its size or bit already differ, and never past `was`'s size: what
/// a check reads is bounded by what git wrote, whatever code under test put
/// there (a sparse file of terabytes costs it nothing).
fn file(path: &Path, was: Option<&Held>) -> Option<Held> {
    use std::os::unix::fs::OpenOptionsExt;
    let flags = nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK;
    let file = std::fs::OpenOptions::new().read(true).custom_flags(flags.bits()).open(path).ok()?;
    let m = file.metadata().ok()?;
    if !m.is_file() {
        return None;
    }
    let (len, exec) = (m.len(), m.mode() & 0o100 != 0);
    if let Some(Held::File { len: l, exec: e, .. }) = was
        && (*l, *e) != (len, exec)
    {
        // Unequal to `was` whatever the digest.
        return Some(Held::File { len, exec, digest: [0; 32] });
    }
    // One byte past the size: a file that grew while read is not taken for one that did not.
    let mut bytes = file.take(len.saturating_add(1));
    let mut hasher = Sha256::new();
    let mut read = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match bytes.read(&mut buf) {
            Ok(0) => return Some(Held::File { len: read, exec, digest: hasher.finalize().into() }),
            Ok(n) => {
                hasher.update(&buf[..n]);
                read += n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}
