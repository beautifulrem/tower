//! git in directories the agent can write (`ADR-241`): its workspace, and a
//! verification checkout its criteria ran in.
//!
//! Tower's git runs outside the sandbox, so nothing there may choose what it
//! runs or what it shows. It sees configuration as the agent's own git does
//! in its sandbox (no global or system file, so none of your filters, LFS,
//! excludes or attributes), never looks inside a nested repository, never
//! follows a replace ref (`Git::command`) or a commit graph, and reads the
//! evidence (a pin's stats and diff) with no attributes from anywhere the
//! agent can write, from objects copied into a store of Tower's and named by
//! their hash (`crate::hashed`). Snapshots use an index of their own in a temporary
//! directory of Tower's. Every call writes only inside the repository and
//! that directory (`crate::confine`, ADR-244).

use std::path::{Path, PathBuf};
use std::process::Command;

use tower_core::view::{DiffFile, DiffStat};

use crate::{AGENT_EMAIL, AGENT_NAME, Git, GitError, PLAIN_A, PLAIN_B, Result, SNAPSHOT_DATE, Snapshot};

/// How the agent's git sees configuration in its sandbox (`caches::env` in
/// the supervisor), plus what git would otherwise read from your home
/// directory without any configuration naming it (`~/.config/git/ignore`
/// and `attributes`), plus never a look inside a nested repository (git
/// runs `status` there, under that repository's own configuration). Paths
/// are printed as they are, not C-quoted, whatever `core.quotePath` the
/// repository sets (names git must still quote are unquoted when parsed).
/// No commit graph: the agent's own `git gc` writes one (so its sandbox
/// leaves it writable), and git takes a commit's tree from it rather than
/// from the commit, so a graph naming the base's tree for the pin would
/// empty the pin's diff (WP7).
const ISOLATED: &[&str] = &[
    "-c",
    "core.commitGraph=false",
    "-c",
    "core.quotePath=false",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "core.excludesFile=/dev/null",
    "-c",
    "diff.ignoreSubmodules=all",
    "-c",
    "submodule.recurse=false",
    "-c",
    "status.submoduleSummary=false",
];

/// The empty tree, in the two object formats git has.
const EMPTY_TREES: [&str; 2] =
    ["4b825dc642cb6eb9a060e54bf8d69288fbee4904", "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321"];

/// A directory of Tower's own for one call: a snapshot's index, an empty
/// directory evidence diffs run in, and the objects they read
/// (`crate::hashed`). Removed when dropped.
pub(crate) struct Scratch(tempfile::TempDir);

impl Scratch {
    pub(crate) fn new() -> Result<Self> {
        let dir = tempfile::Builder::new().prefix("tower-git-").tempdir()?;
        std::fs::create_dir(dir.path().join("empty"))?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn index(&self) -> PathBuf {
        self.0.path().join("index")
    }

    /// An index that does not exist: no paths, and no `.gitattributes` in it.
    fn no_index(&self) -> PathBuf {
        self.0.path().join("no-index")
    }

    fn empty(&self) -> PathBuf {
        self.0.path().join("empty")
    }

    pub(crate) fn objects(&self) -> PathBuf {
        self.0.path().join("objects")
    }
}

impl Git {
    /// git with the agent's view of configuration ([`ISOLATED`]), writing
    /// only inside `root` and `scratch` ([`Git::confined`]). No optional
    /// lock either: `status` would otherwise write back the index it
    /// refreshed (`diff` does so regardless: [`agent_index_copy`]).
    fn isolated(&self, cwd: &Path, root: &Path, scratch: Option<&Scratch>) -> Result<Command> {
        let mut c = self.confined(cwd, root, scratch.map(Scratch::path))?;
        c.args(ISOLATED);
        c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_ATTR_NOSYSTEM", "1");
        c.env("GIT_OPTIONAL_LOCKS", "0");
        Ok(c)
    }

    /// git in a directory the agent can write. `.git` must be the
    /// repository itself (not a `gitdir:` file or a link to one the agent
    /// made), no hooks run, only the repository's own configuration (which
    /// the sandbox keeps read-only) applies, and git writes only inside the
    /// directory and `scratch`.
    fn satellite(&self, dir: &Path, scratch: Option<&Scratch>) -> Result<Command> {
        let root = crate::confine::root_of(dir)?;
        is_repository_dir(&root)?;
        let mut c = self.isolated(&root, &root, scratch)?;
        // This repository and no other: were `.git` broken (its HEAD
        // deleted), git would otherwise search the directories above.
        c.env("GIT_DIR", ".git").env("GIT_WORK_TREE", ".");
        Ok(c)
    }

    /// git for evidence (a pin's diff and stats) about the repository in
    /// `ws`: run from an empty directory of Tower's, as its work tree, with
    /// an index that does not exist, so no `.gitattributes` the agent wrote
    /// (in its tree, kept out of the pin, or only in its index) can make a
    /// change show as "Binary files differ" or not at all. The repository's
    /// `info/attributes` would still apply, so it must say nothing. Objects
    /// are the workspace's here; evidence is read from those copied by hash
    /// ([`Git::evidence_read`]).
    pub(crate) fn evidence(&self, ws: &Path, scratch: &Scratch) -> Result<Command> {
        let root = crate::confine::root_of(ws)?;
        is_repository_dir(&root)?;
        refuse_hidden_attributes(&root)?;
        let empty = scratch.empty();
        let mut c = self.isolated(&empty, &root, Some(scratch))?;
        c.env("GIT_DIR", root.join(".git")).env("GIT_WORK_TREE", &empty).env("GIT_INDEX_FILE", scratch.no_index());
        Ok(c)
    }

    /// [`Git::run_with`] in a directory the agent can write ([`Git::satellite`]).
    pub(crate) fn ws_run_with(&self, ws: &Path, args: &[&str], f: impl FnOnce(&mut Command)) -> Result<String> {
        Self::exec(self.satellite(ws, None)?, args, f)
    }

    /// [`Git::ws_run_with`] that may also write in `scratch`.
    fn ws_run_in(&self, ws: &Path, scratch: &Scratch, args: &[&str], f: impl FnOnce(&mut Command)) -> Result<String> {
        Self::exec(self.satellite(ws, Some(scratch))?, args, f)
    }

    pub(crate) fn ws_run(&self, ws: &Path, args: &[&str]) -> Result<String> {
        self.ws_run_with(ws, args, |_| {})
    }

    pub(crate) fn ws_run_trim(&self, ws: &Path, args: &[&str]) -> Result<String> {
        Ok(self.ws_run(ws, args)?.trim().to_string())
    }

    /// Makes `dir` a new repository holding `rev` of `project_root` and its
    /// history, and nothing else of that repository: not your other
    /// branches (one may hold the answer), tags or unreachable objects.
    fn init_from(&self, project_root: &Path, rev: &str, dir: &Path, initial_branch: &str) -> Result<()> {
        // In your repository's object format: `init` alone makes a SHA-1 one.
        let format =
            format!("--object-format={}", self.run_trim(project_root, &["rev-parse", "--show-object-format"])?);
        std::fs::create_dir_all(dir)?;
        let root = crate::confine::root_of(dir)?;
        let branch = format!("--initial-branch={initial_branch}");
        Self::exec(self.isolated(&root, &root, None)?, &["init", "--quiet", &format, &branch, "."], |_| {})?;
        // By id, which only protocol v2 serves for a commit that is no
        // longer a branch tip (your base branch moved on); a shallow clone of
        // yours keeps its boundary, as cloning it did.
        let root = project_root.to_string_lossy();
        let fetch = [
            "-c",
            "protocol.version=2",
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--update-shallow",
            &root,
            rev,
        ];
        self.ws_run(dir, &fetch)?;
        Ok(())
    }

    /// Creates the goal's satellite at `ws` from `base_branch` of the user's
    /// repository and returns the base commit.
    ///
    /// It is built in a sibling directory and moved into place when whole:
    /// `ws` either does not exist or is a finished satellite, however the
    /// preparation ends (F-032). What a preparation Tower did not live to
    /// finish left beside it is removed by the next one.
    pub fn prepare_workspace(
        &self,
        project_root: &Path,
        base_branch: &str,
        ws: &Path,
        goal_id: &str,
    ) -> Result<String> {
        let base = self.resolve(project_root, base_branch)?;
        if std::fs::symlink_metadata(ws).is_ok() {
            return Err(GitError::Invalid(format!("workspace already exists: {}", ws.display())));
        }
        let (parent, name) = match (ws.parent(), ws.file_name()) {
            (Some(p), Some(n)) => (p, n.to_string_lossy()),
            _ => return Err(GitError::Invalid(format!("not a workspace path: {}", ws.display()))),
        };
        std::fs::create_dir_all(parent)?;
        let unfinished = format!(".{name}.preparing-");
        let mine = format!("{unfinished}{}-", std::process::id());
        for entry in std::fs::read_dir(parent)?.flatten() {
            let n = entry.file_name().to_string_lossy().into_owned();
            // Another preparation of this process may still be under way.
            if n.starts_with(&unfinished) && !n.starts_with(&mine) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let building = parent.join(format!("{mine}{nanos}"));
        std::fs::create_dir(&building)?;
        let made = self.make_workspace(project_root, &base, &building, ws, goal_id).and_then(|()| {
            std::fs::rename(&building, ws).map_err(|e| {
                GitError::Invalid(format!("could not move the workspace into place at {}: {e}", ws.display()))
            })
        });
        if made.is_err() {
            // Only this call made it; `ws` itself was never touched.
            let _ = std::fs::remove_dir_all(&building);
        }
        made.map(|()| base)
    }

    /// `dir`: where the satellite is built; `ws`: where it will live (its
    /// configuration names that path).
    fn make_workspace(&self, project_root: &Path, base: &str, dir: &Path, ws: &Path, goal_id: &str) -> Result<()> {
        let branch = format!("tower/{goal_id}");
        self.init_from(project_root, base, dir, &branch)?;
        self.ws_run(dir, &["checkout", "--quiet", "-B", &branch, base])?;
        // Hooks in the repository are code the agent can edit; they must not
        // run when anything commits in the satellite.
        std::fs::create_dir_all(dir.join(".git").join("tower-empty-hooks"))?;
        let hooks = ws.join(".git").join("tower-empty-hooks");
        for (k, v) in [
            ("core.hooksPath", hooks.to_string_lossy().as_ref()),
            ("user.name", AGENT_NAME),
            ("user.email", AGENT_EMAIL),
            ("commit.gpgSign", "false"),
            ("gc.auto", "0"),
        ] {
            self.ws_run(dir, &["config", k, v])?;
        }
        Ok(())
    }

    /// Removes the directory at `ws` that no goal recorded as its prepared
    /// workspace: what a preparation left that Tower quit before recording,
    /// or one an older Tower left half-made. A directory holding Tower's refs
    /// (a run's start, a snapshot) holds an agent's work and is never removed;
    /// nor is anything that is not a plain directory.
    pub fn clear_unrecorded_workspace(ws: &Path) -> Result<()> {
        let Ok(meta) = std::fs::symlink_metadata(ws) else { return Ok(()) };
        if !meta.is_dir() || holds_tower_refs(ws) {
            return Err(GitError::Invalid(format!("workspace already exists: {}", ws.display())));
        }
        std::fs::remove_dir_all(ws)?;
        Ok(())
    }

    /// Snapshots the working tree as a commit on `base`, without touching
    /// the agent's index: every file `base` tracks (unless the agent deleted
    /// it, whatever ignore rules say), plus new files the repository's
    /// ignore rules do not exclude.
    pub fn snapshot(&self, ws: &Path, base: &str) -> Result<Snapshot> {
        refuse_hidden_attributes(ws)?;
        let scratch = Scratch::new()?;
        let index = scratch.index();
        let with_index = |c: &mut Command| {
            c.env("GIT_INDEX_FILE", &index);
        };
        // Tracked files stay tracked: an ignore rule only keeps new files out.
        self.ws_run_in(ws, &scratch, &["read-tree", base], with_index)?;
        self.ws_run_in(ws, &scratch, &["add", "--all", "."], with_index)?;
        let tree = self.ws_run_in(ws, &scratch, &["write-tree"], with_index)?.trim().to_string();
        if EMPTY_TREES.contains(&tree.as_str())
            && !EMPTY_TREES.contains(&self.ws_run_trim(ws, &["rev-parse", &format!("{base}^{{tree}}")])?.as_str())
        {
            return Err(GitError::Invalid(format!("the snapshot of {} came out empty; not pinning it", ws.display())));
        }
        let pin = self
            .ws_run_with(ws, &["commit-tree", &tree, "-p", base, "-m", "tower snapshot"], |c| {
                c.env("GIT_AUTHOR_NAME", AGENT_NAME)
                    .env("GIT_AUTHOR_EMAIL", AGENT_EMAIL)
                    .env("GIT_COMMITTER_NAME", AGENT_NAME)
                    .env("GIT_COMMITTER_EMAIL", AGENT_EMAIL)
                    .env("GIT_AUTHOR_DATE", SNAPSHOT_DATE)
                    .env("GIT_COMMITTER_DATE", SNAPSHOT_DATE);
            })?
            .trim()
            .to_string();
        // Another snapshot of this workspace may hold the ref's lock (often
        // writing this very pin): wait for it rather than fail.
        self.ws_run(ws, &["-c", "core.filesRefLockTimeout=10000", "update-ref", "refs/tower/pin", &pin])?;
        let (stat, changed) = self.numstat(ws, base, &pin)?;
        Ok(Snapshot { pin, stat, changed })
    }

    fn numstat(&self, ws: &Path, from: &str, to: &str) -> Result<(DiffStat, Vec<String>)> {
        let h = self.hashed(ws, from, to)?;
        let numstat = ["diff", "--numstat", "-M", "--no-color", "--no-ext-diff", "--no-textconv", &h.from, &h.to];
        let out = self.evidence_read(ws, &h, &numstat, |_| {})?;
        let mut stat = DiffStat::default();
        let mut changed = Vec::new();
        for line in out.lines() {
            let mut parts = line.splitn(3, '\t');
            let a = parts.next().unwrap_or("-");
            let d = parts.next().unwrap_or("-");
            let path = parts.next().unwrap_or_default();
            stat.files += 1;
            stat.additions += a.parse::<u32>().unwrap_or(0);
            stat.deletions += d.parse::<u32>().unwrap_or(0);
            // Renames are reported as `old => new` or `dir/{old => new}`.
            changed.push(crate::rename_target(path));
        }
        Ok((stat, changed))
    }

    pub fn diff(&self, ws: &Path, from: &str, to: &str) -> Result<Vec<DiffFile>> {
        let h = self.hashed(ws, from, to)?;
        let out = self.evidence_read(
            ws,
            &h,
            &["diff", "-M", "-U3", "--no-color", "--no-ext-diff", "--no-textconv", PLAIN_A, PLAIN_B, &h.from, &h.to],
            |_| {},
        )?;
        let mut files = crate::diff::parse(&out);
        // A test or source file git calls binary for a NUL byte is still
        // run: its lines are evidence for the sentinels (F-087). It is still shown
        // as the binary file git calls it.
        let hidden: Vec<String> = files
            .iter()
            .filter(|f| crate::diff::may_hide_lines(f))
            .flat_map(|f| std::iter::once(f.path.clone()).chain(f.old_path.clone()))
            .collect();
        if !hidden.is_empty() {
            let paths: Vec<&str> = hidden.iter().map(String::as_str).collect();
            for text in self.diff_text_in(ws, &h, &paths)? {
                if let Some(f) = files.iter_mut().find(|f| f.path == text.path) {
                    *f = DiffFile { binary: true, ..text };
                }
            }
        }
        Ok(files)
    }

    /// Paths that differ between two snapshots.
    pub fn changed_between(&self, ws: &Path, from: &str, to: &str) -> Result<Vec<String>> {
        let h = self.hashed(ws, from, to)?;
        let out = self.evidence_read(ws, &h, &["diff", "--name-only", "-z", "--no-renames", &h.from, &h.to], |_| {})?;
        Ok(out.split('\0').filter(|p| !p.is_empty()).map(String::from).collect())
    }

    /// Whether the workspace has uncommitted or untracked changes.
    pub fn has_changes(&self, ws: &Path) -> Result<bool> {
        Ok(!self.ws_run(ws, &["status", "--porcelain", "--ignore-submodules=all"])?.trim().is_empty())
    }

    /// Files the working tree of `workspace` changes relative to `base`,
    /// including new untracked files. Cheap enough to poll.
    pub fn touched(&self, workspace: &Path, base: &str) -> Result<Vec<String>> {
        let scratch = Scratch::new()?;
        let index = agent_index_copy(workspace, &scratch)?;
        let copy = |c: &mut Command| {
            c.env("GIT_INDEX_FILE", &index);
        };
        let diff = ["diff", "--name-only", "-z", "--no-renames", "--ignore-submodules=all", base];
        let tracked = self.ws_run_in(workspace, &scratch, &diff, copy)?;
        let untracked =
            self.ws_run_in(workspace, &scratch, &["ls-files", "--others", "--exclude-standard", "-z"], copy)?;
        let mut files: Vec<String> =
            tracked.split('\0').chain(untracked.split('\0')).filter(|p| !p.is_empty()).map(String::from).collect();
        files.sort();
        files.dedup();
        Ok(files)
    }

    /// A clean checkout of `base` from the user's own repository, so nothing
    /// the agent can write (its workspace's object store) shapes it, holding
    /// only `base`'s history.
    pub fn trusted_checkout(&self, project_root: &Path, base: &str, dir: &Path) -> Result<()> {
        if dir.exists() {
            std::fs::remove_dir_all(dir)?;
        }
        let made = self
            .init_from(project_root, base, dir, "tower-verify")
            .and_then(|()| self.ws_run(dir, &["checkout", "--quiet", "--detach", base]));
        if made.is_err() {
            let _ = std::fs::remove_dir_all(dir);
        }
        made.map(drop)
    }

    /// Brings the agent's snapshot (`refs/tower/pin` of its workspace) into a
    /// checkout made by [`Git::trusted_checkout`] and switches to it, keeping
    /// untracked and ignored files (installed dependencies). Returns the tree
    /// checked out, as this checkout's own objects (each hashed as the fetch
    /// brought it) say: the tree verification runs (F-088), once each reset
    /// after code ran there is checked against what this checkout held
    /// ([`Git::checked_out`], FR-02). Objects the snapshot shares with the
    /// base were already there, written by the base's checkout and read since
    /// by the base phase's code (your setup and criteria), which is trusted.
    pub fn switch_to_pin(&self, dir: &Path, ws: &Path, pin: &str) -> Result<String> {
        // No FETCH_HEAD: code under test may have planted a link there.
        let refspec = "+refs/tower/pin:refs/tower/pin";
        self.ws_run(dir, &["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", &ws.to_string_lossy(), refspec])?;
        let fetched = self.ws_run_trim(dir, &["rev-parse", "refs/tower/pin"])?;
        if fetched != pin {
            return Err(GitError::Invalid(format!("the workspace's snapshot moved ({fetched} is not {pin})")));
        }
        self.ws_run(dir, &["checkout", "--quiet", "--force", "--detach", pin])?;
        self.ws_run_trim(dir, &["rev-parse", "--verify", "HEAD^{tree}"])
    }

    /// Makes the working tree of `ws` exactly the snapshot `commit`: files
    /// it does not have are removed, ignored files (e.g. `.env`) are kept.
    pub fn restore(&self, ws: &Path, commit: &str) -> Result<()> {
        self.ws_run(ws, &["checkout", "--no-overlay", commit, "--", "."])?;
        self.ws_run(ws, &["clean", "-fdq"])?;
        // The index goes back to HEAD; snapshots never use it.
        self.ws_run(ws, &["reset", "-q"])?;
        Ok(())
    }

    /// Undoes hunk number `hunk` (0-based) of `path` in the diff `from → to`
    /// (as [`Git::diff`] shows it) in the working tree of `ws`, which must
    /// still hold `to` for that file.
    pub fn revert_hunk(&self, ws: &Path, from: &str, to: &str, path: &str, hunk: usize) -> Result<()> {
        let h = self.hashed(ws, from, to)?;
        let (from, to) = (h.from.as_str(), h.to.as_str());
        let patch = self.evidence_read(
            ws,
            &h,
            &["diff", "-U3", "--no-color", "--no-ext-diff", "--no-textconv", PLAIN_A, PLAIN_B, from, to, "--", path],
            |_| {},
        )?;
        let mut header = String::new();
        let mut hunks: Vec<String> = Vec::new();
        for line in patch.split_inclusive('\n') {
            if line.starts_with("@@") {
                hunks.push(line.to_string());
            } else if let Some(h) = hunks.last_mut() {
                h.push_str(line);
            } else {
                header.push_str(line);
            }
        }
        let Some(chosen) = hunks.get(hunk) else {
            return Err(GitError::Invalid(format!("{path} has no hunk {hunk}")));
        };
        // On standard input, never through a file: anything Tower writes in
        // the agent's `.git` could be a link it planted, and the patch is its text.
        let patch = format!("{header}{chosen}");
        let apply = ["apply", "-R", "--whitespace=nowarn", "-"];
        Self::exec_input(self.satellite(ws, None)?, &apply, |_| {}, Some(patch.as_bytes())).map(|_| ())
    }

    /// The diff `from → to` of `paths` only, with every file read as text
    /// (`--text`), for what must see changes git would call binary (F-087).
    pub fn diff_text(&self, ws: &Path, from: &str, to: &str, paths: &[&str]) -> Result<Vec<DiffFile>> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        self.diff_text_in(ws, &self.hashed(ws, from, to)?, paths)
    }

    fn diff_text_in(&self, ws: &Path, h: &crate::hashed::Hashed, paths: &[&str]) -> Result<Vec<DiffFile>> {
        let mut args = vec!["diff", "-M", "-U3", "--text", "--no-color", "--no-ext-diff", "--no-textconv"];
        args.extend([PLAIN_A, PLAIN_B, &h.from, &h.to, "--"]);
        args.extend(paths);
        let out = self.evidence_read(ws, h, &args, |c| {
            c.env("GIT_LITERAL_PATHSPECS", "1");
        })?;
        Ok(crate::diff::parse(&out))
    }

    /// [`Git::file_at`] in a directory the agent can write (its workspace,
    /// a verification checkout): that repository and its own configuration
    /// only ([`Git::satellite`]).
    pub fn ws_file_at(&self, dir: &Path, rev: &str, path: &str) -> Option<String> {
        self.ws_run(dir, &["show", &format!("{rev}:{path}")]).ok()
    }

    /// [`Git::ls_files`] in a directory the agent can write.
    pub fn ws_ls_files(&self, dir: &Path) -> Result<Vec<String>> {
        let out = self.ws_run(dir, &["ls-files", "-z"])?;
        Ok(out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect())
    }

    /// [`Git::resolve`] in a directory the agent can write.
    pub fn ws_resolve(&self, dir: &Path, rev: &str) -> Result<String> {
        self.ws_run_trim(dir, &["rev-parse", "--verify", "--quiet", &format!("{rev}^{{commit}}")])
    }
}

/// Whether `ws` may hold an agent's work: Tower's refs (kept at a run's
/// start and at each snapshot) exist there, loose or packed. Read from the
/// files, not through git, and never through a link: a link on the way (to
/// a file or folder outside the workspace, a FIFO) is not followed and
/// counts as holding them, as does a hard link at `packed-refs` (which
/// cannot be told from the file it links, outside maybe), anything that
/// cannot be read or is not what git keeps there, and a `.git` that is not
/// a plain directory.
fn holds_tower_refs(ws: &Path) -> bool {
    use std::io::BufRead;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let git = ws.join(".git");
    match std::fs::symlink_metadata(&git) {
        Err(e) => return e.kind() != std::io::ErrorKind::NotFound,
        Ok(m) if !m.is_dir() => return true,
        Ok(_) => {}
    }
    // A folder under `.git` holding any entry, each step looked at as it is.
    let any = |parts: &[&str]| {
        let mut dir = git.clone();
        for part in parts {
            dir.push(part);
            match std::fs::symlink_metadata(&dir) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
                Ok(m) if m.is_dir() => {}
                _ => return true,
            }
        }
        std::fs::read_dir(&dir).map_or(true, |mut entries| entries.next().is_some())
    };
    // `packed-refs` read only as a file of the workspace's own: one link, looked at before it is opened (a FIFO
    // opened even without blocking lets a writer waiting on it through), then opened without following a link and
    // looked at again.
    let own = |m: &std::fs::Metadata| m.is_file() && m.nlink() == 1;
    let packed_refs = git.join("packed-refs");
    let flags = nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK;
    let packed = match std::fs::symlink_metadata(&packed_refs) {
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        Ok(m) if !own(&m) => true,
        Ok(_) => match std::fs::OpenOptions::new().read(true).custom_flags(flags.bits()).open(&packed_refs) {
            Ok(file) if file.metadata().is_ok_and(|m| own(&m)) => std::io::BufReader::new(file)
                .split(b'\n')
                .any(|line| line.map_or(true, |l| l.windows(12).any(|w| w == b" refs/tower/"))),
            _ => true,
        },
    };
    any(&["refs", "tower"]) || any(&["logs", "refs", "tower"]) || packed
}

/// `dir/.git` is a directory, and not one that redirects git elsewhere.
fn is_repository_dir(dir: &Path) -> Result<()> {
    let git = dir.join(".git");
    if !std::fs::symlink_metadata(&git).is_ok_and(|m| m.is_dir()) {
        return Err(GitError::Invalid(format!("{} is not a repository directory", git.display())));
    }
    crate::refuse_redirect(dir)
}

/// A copy of the agent's index in `scratch`, for a command that refreshes
/// the index it reads and writes it back (`diff` does, whatever
/// `GIT_OPTIONAL_LOCKS` says): git locks and writes the index through a
/// link, so with `.git/index` a link the agent made to an index of yours,
/// Tower's poll would rewrite yours. Opened, never followed; anything but a
/// regular file there is refused, and none means git reads none either.
fn agent_index_copy(ws: &Path, scratch: &Scratch) -> Result<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = ws.join(".git").join("index");
    let copy = scratch.index();
    let flags = nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK;
    let refused = || GitError::Invalid(format!("{} is not a regular file; Tower does not read it", path.display()));
    let mut file = match std::fs::OpenOptions::new().read(true).custom_flags(flags.bits()).open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(copy),
        Err(_) => return Err(refused()),
    };
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(refused());
    }
    std::io::copy(&mut file, &mut std::fs::File::create(&copy)?)?;
    Ok(copy)
}

/// Refuses a repository whose `.git/info/attributes` says anything: git
/// applies it to every command there, and it is in no tree, so no one
/// reviewing a pin could see that it marked a test as binary or gave it a
/// filter. Absent, or an empty regular file (or one of comments only), is
/// fine; anything else, a link included, is refused rather than read.
pub(crate) fn refuse_hidden_attributes(dir: &Path) -> Result<()> {
    let path = dir.join(".git").join("info").join("attributes");
    let says_something = match read_regular(&path) {
        Ok(None) => false,
        Ok(Some(text)) => text.lines().map(str::trim).any(|l| !l.is_empty() && !l.starts_with('#')),
        Err(()) => true,
    };
    if says_something {
        return Err(GitError::Invalid(format!(
            "{} gives git attributes no snapshot shows; Tower does not pin this workspace until it is removed",
            path.display()
        )));
    }
    Ok(())
}

/// The text of `path` when it is a small regular file, `None` when there is
/// nothing there; anything else (a link, a pipe that would block, a large or
/// unreadable file) is an error. Opened, never followed, then checked.
pub(crate) fn read_regular(path: &Path) -> std::result::Result<Option<String>, ()> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    const MAX: u64 = 64 * 1024;
    let flags = nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK;
    let file = match std::fs::OpenOptions::new().read(true).custom_flags(flags.bits()).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    if !file.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX) {
        return Err(());
    }
    let mut text = String::new();
    file.take(MAX).read_to_string(&mut text).map_err(|_| ())?;
    Ok(Some(text))
}
