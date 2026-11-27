//! Tower's git writes only inside the repository it runs in (`ADR-244`).
//!
//! In a repository the agent can write (its workspace, or a verification
//! checkout code under test ran in), git opens a reflog to append to it and
//! locks the index by following whatever link sits at their path, then
//! renames the new index over the link's target. Tower's git runs as you,
//! outside the sandbox, so a link planted there would let the agent append
//! to, create or replace any file you can write. git has no setting that
//! stops this. On macOS every git call Tower makes in such a repository
//! therefore runs under `sandbox-exec` with a profile that refuses every
//! write outside the repository's root, the call's own scratch directory
//! and `/dev/null`, and every hard link (which a path rule cannot tell from
//! the file it links). Reads, the network and processes are as before. A
//! refused write makes git fail; the call fails with it and is never run
//! again without the profile. Elsewhere this is not available and git runs
//! as before (a known limitation; Landlock could express the same rule).
//!
//! The root is never resolved from inside the repository: Tower's own
//! directory above it is made canonical (Seatbelt judges real paths), its
//! final component joined, and that must be a directory, not a link.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::{Git, GitError, Result};

#[cfg(target_os = "macos")]
const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// The directory `dir` names, as git must be confined to it: its parent
/// made canonical, its final component joined, which must be a directory
/// (a link there is refused: the profile would open its target).
pub(crate) fn root_of(dir: &Path) -> Result<PathBuf> {
    let abs = std::path::absolute(dir)?;
    let (Some(parent), Some(Component::Normal(name))) = (abs.parent(), abs.components().next_back()) else {
        return Err(GitError::Invalid(format!("{} names no directory to run git in", dir.display())));
    };
    let root = std::fs::canonicalize(parent)?.join(name);
    match std::fs::symlink_metadata(&root) {
        Ok(m) if m.is_dir() => Ok(root),
        _ => Err(GitError::Invalid(format!(
            "{} is not a directory (a link is refused); Tower's git does not run there",
            root.display()
        ))),
    }
}

/// The Seatbelt profile: everything as by default, but no write outside
/// `writable` and `/dev/null`, and no hard link.
#[cfg(target_os = "macos")]
pub(crate) fn profile(writable: &[&Path]) -> Result<String> {
    let mut s = String::from("(version 1)\n(allow default)\n(deny file-write*\n  (require-not (require-any\n");
    s.push_str("    (literal \"/dev/null\")\n");
    for p in writable {
        s.push_str(&format!("    (subpath {})\n", quoted(p)?));
    }
    s.push_str(")))\n(deny file-link)\n");
    Ok(s)
}

/// `p` as an SBPL string literal. A path that is not UTF-8 is refused
/// rather than written lossily (which would confine git elsewhere).
#[cfg(target_os = "macos")]
fn quoted(p: &Path) -> Result<String> {
    let s = p.to_str().ok_or_else(|| GitError::Invalid(format!("{} is not UTF-8", p.display())))?;
    Ok(format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
}

impl Git {
    /// git in `cwd` that may write only inside `root` (from [`root_of`]) and
    /// `scratch` (a directory of Tower's own for this call), as [`Git::command`]
    /// sets it up otherwise.
    pub(crate) fn confined(&self, cwd: &Path, root: &Path, scratch: Option<&Path>) -> Result<Command> {
        #[cfg(target_os = "macos")]
        {
            // Canonical, as Seatbelt compares real paths (`/var` is a link).
            let scratch = scratch.map(std::fs::canonicalize).transpose()?;
            let writable: Vec<&Path> = std::iter::once(root).chain(scratch.as_deref()).collect();
            let mut c = Command::new(SANDBOX_EXEC);
            c.arg("-p").arg(profile(&writable)?).arg(&self.program);
            Ok(self.prepare(c, cwd))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (root, scratch);
            Ok(self.command(cwd))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn paths_are_quoted_for_the_profile() {
        let p = profile(&[Path::new("/a \"b\"\\c")]).unwrap();
        assert!(p.contains(r#"(subpath "/a \"b\"\\c")"#), "{p}");
        assert!(p.contains("(deny file-link)"));
        use std::os::unix::ffi::OsStrExt;
        let odd = Path::new(std::ffi::OsStr::from_bytes(b"/x\xff"));
        assert!(profile(&[odd]).is_err(), "a path that is not UTF-8 is refused");
    }

    #[test]
    fn the_root_is_the_named_directory_never_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        std::fs::create_dir(&real).unwrap();
        assert_eq!(root_of(&real).unwrap(), tmp.path().canonicalize().unwrap().join("real"));
        std::os::unix::fs::symlink(&real, tmp.path().join("link")).unwrap();
        assert!(root_of(&tmp.path().join("link")).is_err());
        std::fs::write(tmp.path().join("file"), "").unwrap();
        assert!(root_of(&tmp.path().join("file")).is_err());
        assert!(root_of(&tmp.path().join("missing")).is_err());
        assert!(root_of(&real.join("..")).is_err());
    }
}
