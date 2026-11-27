//! The objects an evidence read sees (a pin's stats and diff, the paths two
//! snapshots differ in, the patch a hunk is reverted with), copied into a
//! store of Tower's own and each named by the hash git computed of its
//! content as it arrived.
//!
//! git checks no tree's or blob's hash when a diff reads it, and the object
//! files of the agent's workspace are files the agent owns (a small
//! repository's fetch leaves even the base's loose there). With the pin's
//! version of an object written into the file of the base's, the base reads
//! as the pin and the change vanishes from the evidence, while the verifier,
//! whose checkout takes the base from your repository, runs it. Read from
//! this store, a substituted object is missing under its name, and the read
//! fails instead of showing less (WP7 review; the commit graph was the same
//! class, `core.commitGraph=false`).
//!
//! What to copy is listed from the workspace's own store: the two commits,
//! their root trees, and every tree and blob that differs. A wrong list can
//! only name objects that then are missing; what is in the store is what its
//! name says, because `index-pack` named it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::satellite::Scratch;
use crate::{Git, GitError, Result};

/// A store of Tower's own (in `scratch`) holding what `git diff from to`
/// reads, named by hash.
pub(crate) struct Hashed {
    scratch: Scratch,
    /// The commits compared, by id: no ref is in the store.
    pub(crate) from: String,
    pub(crate) to: String,
}

impl Git {
    /// [`Hashed`] for `from → to` in the workspace `ws`.
    pub(crate) fn hashed(&self, ws: &Path, from: &str, to: &str) -> Result<Hashed> {
        let scratch = Scratch::new()?;
        let peel = format!("{from}^{{commit}}\n{to}^{{commit}}\n{from}^{{tree}}\n{to}^{{tree}}\n");
        let listed = Self::exec_input(
            self.evidence(ws, &scratch)?,
            &["cat-file", "--batch-check=%(objectname)"],
            |_| {},
            Some(peel.as_bytes()),
        )?;
        let ids: Vec<&str> = listed.lines().collect();
        if ids.len() != 4 || !ids.iter().all(|id| is_object_id(id)) {
            let found = listed.split_whitespace().collect::<Vec<_>>().join(" ");
            return Err(GitError::Invalid(format!(
                "{from} and {to} do not both read as commits in {}: {found}",
                ws.display()
            )));
        }
        let mut objects: Vec<&str> = ids.clone();
        let tree = ["diff-tree", "-r", "-t", "-z", "--no-renames", "--no-abbrev", ids[0], ids[1]];
        let raw = Self::exec(self.evidence(ws, &scratch)?, &tree, |_| {})?;
        // `:<old mode> <new mode> <old id> <new id> <status>`, then the path.
        let mut records = raw.split('\0');
        while let Some(meta) = records.next().filter(|m| !m.is_empty()) {
            let _path = records.next();
            let f: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
            let [old_mode, new_mode, old, new, ..] = f[..] else {
                return Err(GitError::Invalid(format!("unexpected diff-tree output: {meta}")));
            };
            // A gitlink names a commit of another repository; none is read.
            for (mode, id) in [(old_mode, old), (new_mode, new)] {
                if mode != "160000" && is_object_id(id) && !id.bytes().all(|b| b == b'0') {
                    objects.push(id);
                }
            }
        }
        objects.sort_unstable();
        objects.dedup();
        let pack = scratch.objects().join("pack");
        std::fs::create_dir_all(&pack)?;
        let list = objects.join("\n") + "\n";
        let pack_objects = ["pack-objects", "--stdout", "-q"];
        exec_into(self.evidence(ws, &scratch)?, &pack_objects, list.as_bytes(), &pack.join("pack-evidence.pack"))?;
        // The hash check: every object is named by what arrived. (Relative to
        // the evidence call's directory, `empty` in the same scratch.)
        let index = ["index-pack", "../objects/pack/pack-evidence.pack"];
        Self::exec(self.evidence(ws, &scratch)?, &index, |c| only_from(c, &scratch))?;
        Ok(Hashed { from: ids[0].to_string(), to: ids[1].to_string(), scratch })
    }

    /// git reading the evidence of `ws` ([`Git::evidence`]) from `h`'s store
    /// only.
    pub(crate) fn evidence_read(
        &self,
        ws: &Path,
        h: &Hashed,
        args: &[&str],
        f: impl FnOnce(&mut Command),
    ) -> Result<String> {
        Self::exec(self.evidence(ws, &h.scratch)?, args, |c| {
            only_from(c, &h.scratch);
            f(c);
        })
    }
}

/// Objects from `scratch`'s store and no other.
fn only_from(c: &mut Command, scratch: &Scratch) {
    c.env("GIT_OBJECT_DIRECTORY", scratch.objects()).env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES");
}

/// A full object id, in either object format.
fn is_object_id(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Runs `c` with `args` and `input` on its standard input, its standard
/// output written to `out` (a pack is not text).
fn exec_into(mut c: Command, args: &[&str], input: &[u8], out: &Path) -> Result<()> {
    c.args(args).stdin(Stdio::piped()).stdout(std::fs::File::create(out)?).stderr(Stdio::piped());
    let mut child = c.spawn()?;
    // git may stop reading early (an object it cannot read); its own error
    // says why, so a failed write is reported only if git succeeded.
    let wrote = child.stdin.take().map(|mut stdin| stdin.write_all(input)).unwrap_or(Ok(()));
    let done = child.wait_with_output()?;
    if !done.status.success() {
        return Err(GitError::Failed {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&done.stderr).trim().to_string(),
        });
    }
    wrote?;
    Ok(())
}
