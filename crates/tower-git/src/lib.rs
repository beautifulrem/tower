//! Workspace isolation (`docs/10`).
//!
//! Each goal works in a *satellite*: a private clone of the user's repository
//! with no remote, owned by Tower. The agent never touches the user's
//! checkout. Snapshots (`pin`s) are commits written with a temporary index so
//! the agent's own index and HEAD are left alone, and they are content
//! addressed: the same tree on the same base always yields the same pin.
//! Accepting a goal writes to the user's repository, and then only a new local
//! branch; it is pushed only when the user asks (`push_branch`).

mod checked_out;
mod confine;
pub mod diff;
mod hashed;
mod push;
mod satellite;
#[cfg(test)]
mod seal_tests;
pub mod timeline;

pub use checked_out::CheckedOut;
pub use timeline::MergeQueueCheckItem;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use thiserror::Error;
use tower_core::view::DiffStat;

/// Low-level errors in English, like git's own output. The supervisor adds
/// localized context where they reach the human.
#[derive(Debug, Error)]
pub enum GitError {
    #[error("git could not be started: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("git {args} failed: {stderr}")]
    Failed { args: String, stderr: String },
    #[error("{0}")]
    Invalid(String),
    /// The snapshot's tree in the workspace is not the one verification ran
    /// (F-088): nothing is sealed.
    #[error("the snapshot holds tree {found} in the workspace, not {verified}, which was verified; not sealing it")]
    NotVerified { verified: String, found: String },
    /// After a reset, a tracked file of a verification checkout does not hold
    /// what it held when `rev` was checked out there (FR-02): code under test
    /// changed the checkout's git index or objects.
    #[error(
        "{path}{} is not as {rev} checked it out, after a reset: the checkout's git index or objects were changed",
        others(*.more)
    )]
    NotAsCheckedOut { rev: String, path: String, more: usize },
    /// Two paths `rev` tracks are one file in a verification checkout (the
    /// file system ignores case or Unicode normalization, FR-02): it holds
    /// whichever git wrote last, so neither can be checked.
    #[error(
        "{first} and {second}, both tracked by {rev}, are one file in this checkout (the file system ignores case or Unicode normalization): Tower cannot check what either holds"
    )]
    OneFile { rev: String, first: String, second: String },
    /// A path `rev` tracks is not there as it tracks it (a file, a link)
    /// right after git checked `rev` out in a verification checkout, before
    /// any code ran there (FR-02): a file system that ignores case can put a
    /// directory, or a link to elsewhere, at a tracked file's path.
    #[error(
        "{path}, tracked by {rev}, is not there as {rev} tracks it right after git checked it out (the file system may ignore case or Unicode normalization): Tower cannot check what it holds"
    )]
    NotAsTracked { rev: String, path: String },
    /// git's own view of a verification checkout's tracked files is not
    /// `rev`'s (FR-02): its index lists `path` otherwise than `rev` tracks it
    /// (missing, extra, another object, mode or stage, marked skip-worktree,
    /// assume-unchanged or intent-to-add), or HEAD (named as the path) is not
    /// `rev`. The files may hold `rev`'s bytes, but git in a criterion
    /// (`git ls-files`, `git diff`) would not see `rev`'s tracked files. Found
    /// after a reset (code under test changed the index), or right after git
    /// checked `rev` out (`at_checkout`: what ran there before did).
    #[error(
        "git's index (or HEAD) in the verification checkout does not list {path}{} as {rev} tracks it{}",
        others(*.more),
        when(*.at_checkout)
    )]
    IndexNotAsCheckedOut { rev: String, path: String, more: usize, at_checkout: bool },
    /// The user's branch `by` keeps git from creating `branch` (`tower` and `tower/x` cannot both exist).
    #[error("branch {by} exists, so git cannot create {branch}")]
    BranchBlocked { branch: String, by: String },
    /// The sealed branch holds other commits than Tower wrote: moving it would drop the user's.
    #[error("branch {branch} is not at the commit Tower wrote")]
    BranchMoved { branch: String },
    #[error("branch {branch} is checked out in {at}")]
    BranchCheckedOut { branch: String, at: String },
}

pub type Result<T> = std::result::Result<T, GitError>;

/// " and N other tracked file(s)", or nothing.
fn others(n: usize) -> String {
    if n == 0 { String::new() } else { format!(" (and {n} other tracked file(s))") }
}

/// When [`GitError::IndexNotAsCheckedOut`] was found.
fn when(at_checkout: bool) -> &'static str {
    if at_checkout {
        " right after git checked it out"
    } else {
        ", after a reset: the checkout's git index was changed"
    }
}

/// Fixed date for snapshot commits so pins are content addressed.
const SNAPSHOT_DATE: &str = "@0 +0000";
const AGENT_NAME: &str = "Tower Agent";
const AGENT_EMAIL: &str = "agent@tower.invalid";
/// The `a/` `b/` path prefixes diffs are parsed and applied with, whatever
/// the user's `diff.noprefix` or `diff.mnemonicPrefix` say.
const PLAIN_A: &str = "--src-prefix=a/";
const PLAIN_B: &str = "--dst-prefix=b/";

#[derive(Debug, Clone)]
pub struct Git {
    program: PathBuf,
    env: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub pin: String,
    pub stat: DiffStat,
    /// Paths changed relative to base.
    pub changed: Vec<String>,
}

/// A snapshot to seal, and the tree verification ran for it when one was
/// recorded (F-088): sealing refuses any other tree.
#[derive(Debug, Clone, Copy)]
pub struct ToSeal<'a> {
    pub pin: &'a str,
    pub verified_tree: Option<&'a str>,
}

/// The user's identity as configured for their repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

impl Default for Git {
    fn default() -> Self {
        Self::new("git", Vec::new())
    }
}

impl Git {
    /// `env` is the complete environment for git (e.g. the login PATH).
    pub fn new(program: impl Into<PathBuf>, env: Vec<(String, String)>) -> Self {
        Self { program: program.into(), env }
    }

    fn command(&self, cwd: &Path) -> Command {
        self.prepare(Command::new(&self.program), cwd)
    }

    /// `c` (git, or what runs git) set up as every call of Tower's is.
    fn prepare(&self, mut c: Command, cwd: &Path) -> Command {
        c.current_dir(cwd);
        if !self.env.is_empty() {
            c.env_clear().envs(self.env.iter().cloned());
        }
        // Never prompt, never page, never run a user's diff driver. Never an
        // fsmonitor either: a speed cache Tower does not need, and a command
        // git would run. Never a replace ref (`refs/replace/`, which the
        // agent can write in its workspace): objects are what they are, so
        // a diff, a pin's tree and the sealed tree are the ones verified.
        c.env("GIT_TERMINAL_PROMPT", "0").env("GIT_PAGER", "cat").env("LC_ALL", "C");
        c.env("GIT_NO_REPLACE_OBJECTS", "1");
        c.args(["-c", "core.fsmonitor=false"]);
        c
    }

    fn exec(c: Command, args: &[&str], f: impl FnOnce(&mut Command)) -> Result<String> {
        Self::exec_input(c, args, f, None)
    }

    /// [`Git::exec`], with `input` (when given) on git's standard input.
    fn exec_input(mut c: Command, args: &[&str], f: impl FnOnce(&mut Command), input: Option<&[u8]>) -> Result<String> {
        c.args(args);
        f(&mut c);
        let out: Output = match input {
            None => c.output()?,
            Some(bytes) => {
                let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
                if let Some(mut stdin) = child.stdin.take() {
                    std::io::Write::write_all(&mut stdin, bytes)?;
                }
                child.wait_with_output()?
            }
        };
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(GitError::Failed {
                args: args.join(" "),
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            })
        }
    }

    fn run_with(&self, cwd: &Path, args: &[&str], f: impl FnOnce(&mut Command)) -> Result<String> {
        refuse_redirect(cwd)?;
        Self::exec(self.command(cwd), args, f)
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> Result<String> {
        self.run_with(cwd, args, |_| {})
    }

    fn run_trim(&self, cwd: &Path, args: &[&str]) -> Result<String> {
        Ok(self.run(cwd, args)?.trim().to_string())
    }

    pub fn version(&self) -> Result<String> {
        self.run_trim(Path::new("/"), &["--version"])
    }

    /// The repository root containing `path`, or an error if it is not a repo.
    pub fn repo_root(&self, path: &Path) -> Result<PathBuf> {
        let root = self.run_trim(path, &["rev-parse", "--show-toplevel"])?;
        Ok(PathBuf::from(root))
    }

    /// Count paths, not status flags. Porcelain quotes newlines in names and keeps a rename on one line.
    pub fn uncommitted_files(&self, root: &Path) -> Result<usize> {
        let status = self.run(root, &["--no-optional-locks", "status", "--porcelain", "--untracked-files=all"])?;
        Ok(status.lines().count())
    }

    pub fn current_branch(&self, root: &Path) -> Result<String> {
        let b = self.run_trim(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        if b.is_empty() { Err(GitError::Invalid("HEAD is not on a branch".into())) } else { Ok(b) }
    }

    pub fn resolve(&self, root: &Path, rev: &str) -> Result<String> {
        self.run_trim(root, &["rev-parse", "--verify", "--quiet", &format!("{rev}^{{commit}}")])
    }

    /// Sets your name and email in git's global configuration (what every
    /// repository uses unless it sets its own).
    pub fn set_global_identity(&self, name: &str, email: &str) -> Result<()> {
        self.run(Path::new("/"), &["config", "--global", "user.name", name])?;
        self.run(Path::new("/"), &["config", "--global", "user.email", email])?;
        Ok(())
    }

    /// Sets your name and email for one repository only.
    pub fn set_repo_identity(&self, root: &Path, name: &str, email: &str) -> Result<()> {
        self.run(root, &["config", "user.name", name])?;
        self.run(root, &["config", "user.email", email])?;
        Ok(())
    }

    /// Whether commits in `root` would carry a configured name and email.
    pub fn has_identity(&self, root: &Path) -> bool {
        let get = |k: &str| self.run_trim(root, &["config", "--get", k]).unwrap_or_default();
        !get("user.name").is_empty() && !get("user.email").is_empty()
    }

    pub fn identity(&self, root: &Path) -> Identity {
        let get = |k: &str| self.run_trim(root, &["config", "--get", k]).unwrap_or_default();
        let name = get("user.name");
        let email = get("user.email");
        Identity {
            name: if name.is_empty() { "Tower".into() } else { name },
            email: if email.is_empty() { "tower@localhost".into() } else { email },
        }
    }

    /// Seals the verified snapshot as one commit by the user and writes it
    /// as a new local branch in the user's repository. Returns the branch
    /// name actually used (a `-v<n>` suffix if the name is taken) and the
    /// commit.
    pub fn seal(
        &self,
        project_root: &Path,
        ws: &Path,
        base: &str,
        pin: &str,
        branch: &str,
        message: &str,
    ) -> Result<(String, String)> {
        self.seal_snapshot(project_root, ws, base, ToSeal { pin, verified_tree: None }, branch, message)
    }

    /// [`Git::seal`], with exactly the tree verification ran when it is known.
    pub fn seal_snapshot(
        &self,
        project_root: &Path,
        ws: &Path,
        base: &str,
        snap: ToSeal<'_>,
        branch: &str,
        message: &str,
    ) -> Result<(String, String)> {
        let who = self.identity(project_root);
        let tree = self.tree_to_seal(ws, snap)?;
        let commit = self.commit_tree_with_message(ws, &tree, base, message, &who)?;
        self.publish(project_root, ws, &commit, branch)
    }

    /// The tree `snap.pin` holds in the workspace, which must be the one
    /// verification ran when that was recorded: it is read from an object
    /// store the agent can write, while the verifier's checkout fetched it
    /// (every object hashed as it arrived).
    fn tree_to_seal(&self, ws: &Path, snap: ToSeal<'_>) -> Result<String> {
        let tree = self.ws_run_trim(ws, &["rev-parse", "--verify", &format!("{}^{{tree}}", snap.pin)])?;
        match snap.verified_tree {
            Some(verified) if verified != tree => Err(GitError::NotVerified { verified: verified.into(), found: tree }),
            _ => Ok(tree),
        }
    }

    /// Adds one commit with `pin`'s tree on top of `previous` and moves
    /// `branch` to it (a fast-forward), e.g. a fix after the pushed
    /// branch failed CI, so the open pull request updates.
    pub fn seal_update(
        &self,
        project_root: &Path,
        ws: &Path,
        previous: &str,
        pin: &str,
        branch: &str,
        message: &str,
    ) -> Result<String> {
        self.seal_update_snapshot(project_root, ws, previous, ToSeal { pin, verified_tree: None }, branch, message)
    }

    /// [`Git::seal_update`], with exactly the tree verification ran when it is known.
    pub fn seal_update_snapshot(
        &self,
        project_root: &Path,
        ws: &Path,
        previous: &str,
        snap: ToSeal<'_>,
        branch: &str,
        message: &str,
    ) -> Result<String> {
        let full = format!("refs/heads/{branch}");
        if self.resolve(project_root, &full).is_ok_and(|tip| tip != previous) {
            return Err(GitError::BranchMoved { branch: branch.into() });
        }
        let at = self.run_trim(project_root, &["for-each-ref", "--format=%(worktreepath)", &full])?;
        if !at.is_empty() {
            return Err(GitError::BranchCheckedOut { branch: branch.into(), at });
        }
        let who = self.identity(project_root);
        // The previous seal lives in the user's repository; bring it here
        // (never writing FETCH_HEAD: a link the agent planted there would
        // send the write to a file of yours).
        let root = project_root.to_string_lossy();
        self.ws_run(ws, &["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", &root, previous])?;
        let tree = self.tree_to_seal(ws, snap)?;
        let commit = self.commit_tree_with_message(ws, &tree, previous, message, &who)?;
        let refspec = format!("{commit}:{full}");
        self.run(project_root, &["fetch", "--quiet", "--no-tags", &ws.to_string_lossy(), &refspec])?;
        Ok(commit)
    }

    fn publish(&self, project_root: &Path, ws: &Path, commit: &str, branch: &str) -> Result<(String, String)> {
        for (i, _) in branch.match_indices('/') {
            if self.resolve(project_root, &format!("refs/heads/{}", &branch[..i])).is_ok() {
                return Err(GitError::BranchBlocked { branch: branch.into(), by: branch[..i].into() });
            }
        }
        let commit = commit.to_string();
        let mut name = branch.to_string();
        let mut n = 2;
        while self.resolve(project_root, &format!("refs/heads/{name}")).is_ok() {
            name = format!("{branch}-v{n}");
            n += 1;
        }
        let refspec = format!("{commit}:refs/heads/{name}");
        self.run(project_root, &["fetch", "--quiet", "--no-tags", &ws.to_string_lossy(), &refspec])?;
        Ok((name, commit))
    }

    fn commit_tree_with_message(
        &self,
        ws: &Path,
        tree: &str,
        base: &str,
        message: &str,
        who: &Identity,
    ) -> Result<String> {
        Ok(self
            .ws_run_with(ws, &["commit-tree", tree, "-p", base, "-m", message], |c| {
                c.env("GIT_AUTHOR_NAME", &who.name)
                    .env("GIT_AUTHOR_EMAIL", &who.email)
                    .env("GIT_COMMITTER_NAME", &who.name)
                    .env("GIT_COMMITTER_EMAIL", &who.email);
            })?
            .trim()
            .to_string())
    }

    /// Whether `commit`'s changes are in `base_branch` of the user's repo:
    /// either the commit itself is an ancestor, or the branch tip has the
    /// goal's content in every file the goal changed (squash or rebase
    /// merges). The goal's change is all of it since it left the branch,
    /// not only `commit`'s own step: a fix that puts a file back to its
    /// base content is no sign that anything was merged.
    pub fn is_integrated(&self, project_root: &Path, base_branch: &str, commit: &str) -> bool {
        if self.run(project_root, &["merge-base", "--is-ancestor", commit, base_branch]).is_ok() {
            return true;
        }
        let names = |from: &str, to: &str| -> Option<BTreeSet<String>> {
            let out = self.run(project_root, &["diff", "--name-only", "-z", "--no-renames", from, to]).ok()?;
            Some(out.split('\0').filter(|p| !p.is_empty()).map(String::from).collect())
        };
        let Ok(fork) = self.run_trim(project_root, &["merge-base", commit, base_branch]) else { return false };
        let (Some(goal), Some(differs)) = (names(&fork, commit), names(commit, base_branch)) else { return false };
        !goal.is_empty() && goal.is_disjoint(&differs)
    }

    /// Copies git-ignored files of the user's repository that match
    /// `patterns` (e.g. `.env`, `config/*.local.json`) into `dest`, keeping
    /// their relative paths, and lists them in `dest`'s `.git/info/exclude`
    /// so no snapshot takes them in. Tracked files never qualify: they
    /// arrive with the clone. Returns the copied paths.
    pub fn copy_local_files(&self, project_root: &Path, dest: &Path, patterns: &[String]) -> Result<Vec<String>> {
        let copied = self.copy_ignored(project_root, dest, patterns)?;
        keep_out_of_snapshots(dest, &copied)?;
        Ok(copied)
    }

    /// What [`Git::copy_local_files`] would copy.
    pub fn local_files(&self, project_root: &Path, patterns: &[String]) -> Result<Vec<String>> {
        let mut files = Vec::new();
        self.each_ignored(project_root, patterns, |rel, _| {
            files.push(rel.to_string());
            Ok(())
        })?;
        files.sort();
        Ok(files)
    }

    /// Reads the held-out tests, the git-ignored files matching `patterns` (the selection
    /// [`Git::copy_local_files`] makes), one by one, in place: `each` gets every file's path and content. A
    /// verification reads them this way once and writes its copies (with [`write_inside`], named nowhere else in
    /// the checkout) from what it read, so what it records of the held-out set is what ran.
    pub fn read_held_out_files(
        &self,
        project_root: &Path,
        patterns: &[String],
        mut each: impl FnMut(&str, &[u8]),
    ) -> Result<()> {
        self.each_ignored(project_root, patterns, |rel, bytes| {
            each(rel, bytes);
            Ok(())
        })
    }

    fn copy_ignored(&self, project_root: &Path, dest: &Path, patterns: &[String]) -> Result<Vec<String>> {
        let mut copied = Vec::new();
        self.each_ignored(project_root, patterns, |rel, bytes| {
            write_inside(dest, rel, bytes)?;
            copied.push(rel.to_string());
            Ok(())
        })?;
        copied.sort();
        Ok(copied)
    }

    /// The git-ignored regular files of at most 5 MB under `project_root` that match `patterns`, each with its
    /// content.
    fn each_ignored(
        &self,
        project_root: &Path,
        patterns: &[String],
        mut each: impl FnMut(&str, &[u8]) -> Result<()>,
    ) -> Result<()> {
        const MAX_BYTES: u64 = 5 * 1024 * 1024;
        if patterns.iter().all(|p| p.trim().is_empty()) {
            return Ok(());
        }
        let mut b = globset::GlobSetBuilder::new();
        for p in patterns.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
            b.add(
                globset::Glob::new(p).map_err(|e| GitError::Invalid(format!("invalid local file pattern {p}: {e}")))?,
            );
        }
        let set = b.build().map_err(|e| GitError::Invalid(e.to_string()))?;
        let listed = self.run(project_root, &["ls-files", "-z", "--others", "--ignored", "--exclude-standard"])?;
        for rel in listed.split('\0').filter(|r| !r.is_empty() && set.is_match(r)) {
            let from = project_root.join(rel);
            let Ok(meta) = std::fs::symlink_metadata(&from) else { continue };
            // Only regular files, and nothing large: local config, not data.
            if !meta.is_file() || meta.len() > MAX_BYTES {
                continue;
            }
            let bytes = std::fs::read(&from)?;
            each(rel, &bytes)?;
        }
        Ok(())
    }

    /// Files that would conflict if `theirs` were merged into `ours`, without
    /// touching any checkout (`git merge-tree`, git 2.38+). `None` when this
    /// git cannot tell.
    pub fn merge_conflicts(&self, repo: &Path, ours: &str, theirs: &str) -> Option<Vec<String>> {
        let mut c = self.command(repo);
        c.args(["merge-tree", "--write-tree", "--name-only", "--no-messages", ours, theirs]);
        let out = c.output().ok()?;
        match out.status.code() {
            Some(0) => Some(Vec::new()),
            // Exit 1: conflicts. The first line is the tree, then one path per line.
            Some(1) => Some(
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .skip(1)
                    .filter(|l| !l.is_empty())
                    .map(String::from)
                    .collect(),
            ),
            _ => None,
        }
    }

    /// Puts every tracked file of a verification checkout back to `rev`
    /// (whatever setup or a criterion changed), keeping untracked and
    /// ignored files.
    pub fn reset_tracked(&self, dir: &Path, rev: &str) -> Result<()> {
        self.ws_run(dir, &["reset", "--quiet", "--hard", rev])?;
        Ok(())
    }

    /// Lines matching `pattern` (extended regex) in the files of `rev`, as
    /// (path, line); empty when nothing matches.
    pub fn grep_at(&self, root: &Path, rev: &str, pattern: &str) -> Result<Vec<(String, String)>> {
        let out = match self.run(root, &["grep", "-I", "-E", "--no-color", pattern, rev, "--"]) {
            Ok(out) => out,
            // git grep exits 1 when nothing matches.
            Err(GitError::Failed { stderr, .. }) if stderr.is_empty() => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let prefix = format!("{rev}:");
        Ok(out
            .lines()
            .filter_map(|l| {
                let rest = l.strip_prefix(&prefix)?;
                let (path, line) = rest.split_once(':')?;
                Some((path.to_string(), line.to_string()))
            })
            .collect())
    }

    /// The tracked files of a checkout of yours ([`Git::ws_ls_files`] for one
    /// the agent can write).
    pub fn ls_files(&self, dir: &Path) -> Result<Vec<String>> {
        let out = self.run(dir, &["ls-files", "-z"])?;
        Ok(out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect())
    }

    /// Removes untracked, non-ignored files (`git clean -fd`).
    pub fn clean_untracked(&self, dir: &Path) -> Result<()> {
        self.ws_run(dir, &["clean", "-fdq"])?;
        Ok(())
    }

    /// Switches a verification checkout to `rev`, keeping untracked and
    /// ignored files (installed dependencies, build caches).
    pub fn checkout_detached(&self, dir: &Path, rev: &str) -> Result<()> {
        self.ws_run(dir, &["checkout", "--quiet", "--force", "--detach", rev])?;
        Ok(())
    }

    /// Points `refname` at `commit`, so the snapshot outlives garbage collection.
    pub fn keep(&self, ws: &Path, refname: &str, commit: &str) -> Result<()> {
        self.ws_run(ws, &["update-ref", refname, commit])?;
        Ok(())
    }

    /// The content of `path` at `rev` in a repository of yours, as text
    /// (lossy), or `None` when the file does not exist there
    /// ([`Git::ws_file_at`] in one the agent can write).
    pub fn file_at(&self, repo: &Path, rev: &str, path: &str) -> Option<String> {
        self.run(repo, &["show", &format!("{rev}:{path}")]).ok()
    }

    /// Makes `dir` a repository on `main` with everything in it committed.
    pub fn init_with_commit(&self, dir: &Path, message: &str) -> Result<()> {
        self.run(dir, &["init", "--quiet", "--initial-branch=main"])?;
        self.run(dir, &["add", "."])?;
        self.run(
            dir,
            &["-c", "user.name=Tower", "-c", "user.email=tower@localhost", "commit", "--quiet", "-m", message],
        )?;
        Ok(())
    }

    /// The URL of `origin` in the user's repository, if any.
    pub fn origin_url(&self, project_root: &Path) -> Option<String> {
        self.run_trim(project_root, &["remote", "get-url", "origin"]).ok().filter(|u| !u.is_empty())
    }

    /// Detects the project's test command from conventional manifests.
    pub fn detect_test_command(root: &Path) -> Option<String> {
        let pkg = root.join("package.json");
        if let Ok(text) = std::fs::read_to_string(&pkg) {
            let has_test = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| v.get("scripts")?.get("test")?.as_str().map(|s| !s.contains("no test specified")))
                .unwrap_or(false);
            if has_test {
                let pm = if root.join("pnpm-lock.yaml").exists() {
                    "pnpm"
                } else if root.join("yarn.lock").exists() {
                    "yarn"
                } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
                    "bun"
                } else {
                    "npm"
                };
                return Some(format!("{pm} test"));
            }
        }
        if root.join("Cargo.toml").exists() {
            return Some("cargo test".into());
        }
        if root.join("go.mod").exists() {
            return Some("go test ./...".into());
        }
        if root.join("pyproject.toml").exists() || root.join("pytest.ini").exists() {
            return Some("pytest".into());
        }
        None
    }

    /// The dependency setup command a clean checkout needs, if any.
    pub fn detect_setup_command(root: &Path) -> Option<String> {
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).ok()?).ok()?;
        // Nothing to install: no setup (and no network) needed.
        let has_deps = ["dependencies", "devDependencies", "optionalDependencies"]
            .iter()
            .any(|k| manifest.get(k).and_then(|d| d.as_object()).is_some_and(|d| !d.is_empty()));
        if !has_deps && !root.join("pnpm-lock.yaml").exists() && !root.join("package-lock.json").exists() {
            return None;
        }
        Some(
            if root.join("pnpm-lock.yaml").exists() {
                "pnpm install --frozen-lockfile --prefer-offline"
            } else if root.join("yarn.lock").exists() {
                "yarn install --frozen-lockfile"
            } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
                "bun install --frozen-lockfile"
            } else if root.join("package-lock.json").exists() {
                "npm ci --prefer-offline"
            } else {
                "npm install"
            }
            .into(),
        )
    }
}

/// Lists `copied` in `dest/.git/info/exclude`, so a snapshot never takes
/// them in: Tower's git there reads none of your global excludes, which may
/// be all that ignores them in your repository.
fn keep_out_of_snapshots(dest: &Path, copied: &[String]) -> Result<()> {
    if copied.is_empty() || !std::fs::symlink_metadata(dest.join(".git")).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    let exclude = dest.join(".git").join("info").join("exclude");
    let mut text = satellite::read_regular(&exclude).ok().flatten().unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str("# Local files Tower copied from your repository\n");
    for rel in copied {
        // Anchored, and every character a pattern would read as one escaped.
        text.push('/');
        for ch in rel.chars() {
            if matches!(ch, '*' | '?' | '[' | '\\' | ' ' | '!' | '#') {
                text.push('\\');
            }
            text.push(ch);
        }
        text.push('\n');
    }
    Ok(write_inside(dest, ".git/info/exclude", text.as_bytes())?)
}

/// Refuses a checkout whose `.git` names another directory as the one that
/// holds its configuration (`commondir`): only linked worktrees' own
/// metadata has that file, never the `.git` of a checkout Tower runs in, so
/// one there was planted to make git read a configuration of someone's
/// choosing.
fn refuse_redirect(cwd: &Path) -> Result<()> {
    let commondir = cwd.join(".git").join("commondir");
    if std::fs::symlink_metadata(&commondir).is_ok() {
        return Err(GitError::Invalid(format!("{} redirects git; refusing to run git there", commondir.display())));
    }
    Ok(())
}

fn rename_target(path: &str) -> String {
    if let (Some(open), Some(close)) = (path.find('{'), path.find('}')) {
        let inner = &path[open + 1..close];
        let new = inner.split(" => ").nth(1).unwrap_or(inner);
        let joined = format!("{}{}{}", &path[..open], new, &path[close + 1..]);
        return joined.replace("//", "/");
    }
    path.split(" => ").last().unwrap_or(path).to_string()
}

/// Writes `bytes` to `root/rel` without ever following a symlink: `root`
/// may hold content someone else controls (an agent's checkout), and a
/// planted link at `rel` or in one of its directories would otherwise send
/// the write elsewhere. An existing link at `rel` is replaced by the file, as
/// is a FIFO, which would hold the write until someone read it; a link among
/// the directories is refused.
pub fn write_inside(root: &Path, rel: &str, bytes: &[u8]) -> std::io::Result<()> {
    let target = inside(root, rel, true)?;
    if std::fs::symlink_metadata(&target).is_ok_and(|m| !m.is_file() && !m.is_dir()) {
        std::fs::remove_file(&target)?;
    }
    // create_new would refuse an existing file; truncate an existing regular
    // file instead, with O_NOFOLLOW and O_NONBLOCK as a last guard against a
    // racing link or FIFO.
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags((nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK).bits())
        .open(&target)?;
    std::io::Write::write_all(&mut f, bytes)
}

/// Reads `root/rel` as [`write_inside`] writes it, never following a link; `None` when no regular file is there, which
/// is when `write_inside` would make one.
pub fn read_inside(root: &Path, rel: &str) -> std::io::Result<Option<Vec<u8>>> {
    use std::os::unix::fs::OpenOptionsExt;
    let target = match inside(root, rel, false) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        target => target?,
    };
    if !std::fs::symlink_metadata(&target).is_ok_and(|m| m.is_file()) {
        return Ok(None);
    }
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags((nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK).bits())
        .open(&target)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut bytes)?;
    Ok(Some(bytes))
}

/// `root/rel`, once no directory on the way is a link; `create` makes the ones that are missing.
fn inside(root: &Path, rel: &str, create: bool) -> std::io::Result<PathBuf> {
    let rel = Path::new(rel);
    if rel.is_absolute() || rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("not a plain relative path: {}", rel.display()),
        ));
    }
    let mut dir = root.to_path_buf();
    let parts: Vec<_> = rel.components().collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        dir.push(part);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("{} is a symbolic link", dir.display()),
                ));
            }
            Ok(m) if m.is_dir() => {}
            Ok(_) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("{} is not a directory", dir.display()),
                ));
            }
            Err(_) if create => std::fs::create_dir(&dir)?,
            Err(e) => return Err(e),
        }
    }
    Ok(root.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_targets_are_resolved() {
        assert_eq!(rename_target("a.txt"), "a.txt");
        assert_eq!(rename_target("old.txt => new.txt"), "new.txt");
        assert_eq!(rename_target("src/{a => b}/x.rs"), "src/b/x.rs");
        assert_eq!(rename_target("src/{ => b}/x.rs"), "src/b/x.rs");
    }
}
