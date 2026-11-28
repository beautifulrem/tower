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
//! is recorded first, while the checkout's objects are still each one hashed
//! as it arrived: every path `ls-tree` lists, and a digest of each file's
//! bytes as git wrote them (after any conversion the revision's own
//! attributes ask for, which a reset repeats). After a reset every recorded
//! path must hold those bytes again, read without following a link.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{Git, GitError, Result};

/// What one tracked path holds on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Held {
    /// A regular file, by the digest of its bytes.
    File([u8; 32]),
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
        let mut differ = self.files.iter().filter(|(p, was)| *was != Held::Gitlink && held(dir, p, &mut dirs) != *was);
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
    /// paths that are one file there are an error ([`GitError::OneFile`]).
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
            let held = if meta.starts_with("160000 ") { Held::Gitlink } else { held(dir, path, &mut dirs) };
            if matches!(held, Held::File(_) | Held::Link(_)) {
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
/// path itself but as a link.
fn held(root: &Path, rel: &str, dirs: &mut HashSet<PathBuf>) -> Held {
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
        Ok(m) if m.is_file() => file_digest(&target).map_or(Held::Other, Held::File),
        _ => Held::Other,
    }
}

/// The digest of a regular file's bytes. Opened without following a link or
/// blocking (a pipe put there meanwhile), then checked to be a file.
fn file_digest(path: &Path) -> Option<[u8; 32]> {
    use std::os::unix::fs::OpenOptionsExt;
    let flags = nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK;
    let mut file = std::fs::OpenOptions::new().read(true).custom_flags(flags.bits()).open(path).ok()?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return None;
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => return Some(hasher.finalize().into()),
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}
