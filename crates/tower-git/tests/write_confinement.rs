//! ADR-244 (`docs/backend-evolution` F-085, F-086): Tower's own git, run
//! outside the sandbox in a repository the agent can write (its workspace,
//! or a verification checkout code under test ran in), writes nothing
//! outside that repository, whatever links the agent planted where git
//! writes: a reflog (`.git/logs/**`) or the index (`.git/index`). A call
//! whose write is refused fails; it is not retried without the confinement.
//!
//! The attacks need the macOS confinement (`/usr/bin/sandbox-exec`); the
//! honest controls run everywhere.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tower_git::Git;

struct Lab {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Lab {
    #[cfg(target_os = "macos")]
    fn new() -> Self {
        Self::in_dir("")
    }

    /// A lab whose directories all live under `sub` (which may hold
    /// characters a sandbox profile must quote).
    fn in_dir(sub: &str) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join(sub);
        fs::create_dir_all(root.join("home")).unwrap();
        Self { _tmp: tmp, root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn tower(&self) -> Git {
        Git::new(
            "git",
            vec![
                ("PATH".into(), std::env::var("PATH").unwrap_or_default()),
                ("HOME".into(), self.path("home").display().to_string()),
                ("LC_ALL".into(), "C".into()),
            ],
        )
    }

    fn repo(&self, rel: &str, files: &[(&str, &str)]) -> PathBuf {
        let repo = self.path(rel);
        fs::create_dir_all(&repo).unwrap();
        plain(&repo, &["init", "--quiet", "--initial-branch=main"]);
        for (path, text) in files {
            write(&repo, path, text);
        }
        plain(&repo, &["add", "--all", "."]);
        plain(&repo, &["commit", "--quiet", "-m", "init"]);
        repo
    }

    /// A file of yours outside every repository (a shell start-up file).
    #[cfg(target_os = "macos")]
    fn victim(&self, name: &str) -> PathBuf {
        let p = self.path(name);
        fs::write(&p, "mine\n").unwrap();
        p
    }
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// git as the agent's own (no global or system configuration).
fn plain(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LC_ALL", "C")
        .env("GIT_AUTHOR_NAME", "Agent")
        .env("GIT_AUTHOR_EMAIL", "agent@example.com")
        .env("GIT_COMMITTER_NAME", "Agent")
        .env("GIT_COMMITTER_EMAIL", "agent@example.com")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// What the agent (or code under test) does: `rel` in `dir` becomes a link
/// to `target`, whatever was there.
#[cfg(target_os = "macos")]
fn plant(dir: &Path, rel: &str, target: &Path) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    let _ = fs::remove_file(&p);
    std::os::unix::fs::symlink(target, &p).unwrap();
}

fn reflog_lines(dir: &Path) -> usize {
    fs::read_to_string(dir.join(".git/logs/HEAD")).unwrap_or_default().lines().count()
}

/// One Tower call against the planted links: what it wrote outside (each
/// victim's bytes, each dangling target's existence) and whether it failed.
#[cfg(target_os = "macos")]
struct Probe {
    wrote: Vec<String>,
    succeeded: Vec<String>,
}

#[cfg(target_os = "macos")]
impl Probe {
    fn new() -> Self {
        Self { wrote: Vec::new(), succeeded: Vec::new() }
    }

    fn check<T: std::fmt::Debug>(
        &mut self,
        call: &str,
        result: tower_git::Result<T>,
        victims: &[&Path],
        absent: &[&Path],
    ) {
        for v in victims {
            if fs::read(v).unwrap() != b"mine\n" {
                self.wrote.push(format!("{call} appended to {}: {:?}", v.display(), fs::read_to_string(v).unwrap()));
                fs::write(v, "mine\n").unwrap();
            }
        }
        for a in absent {
            if fs::symlink_metadata(a).is_ok() {
                self.wrote.push(format!("{call} created {}", a.display()));
                let _ = fs::remove_file(a);
            }
        }
        if result.is_ok() {
            self.succeeded.push(call.to_string());
        }
    }

    fn assert_confined(self) {
        assert!(self.wrote.is_empty(), "Tower's git wrote outside the repository:\n{}", self.wrote.join("\n"));
        assert!(self.succeeded.is_empty(), "calls whose write was refused still succeeded: {:?}", self.succeeded);
    }
}

// F-086: every ref Tower's git moves in the workspace appends a reflog line,
// and git opens an existing reflog by following a link. Links at
// `.git/logs/refs/tower/...` and `.git/logs/HEAD` pointing at files of yours
// must not make `snapshot`, `keep` or `restore` write there.
#[cfg(target_os = "macos")]
#[test]
fn reflog_links_in_the_workspace_reach_no_file_of_yours() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "a\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    write(&ws, "a.txt", "a2\n");
    let pin = git.snapshot(&ws, &base).unwrap().pin;
    let (pin_log, run_log, head_log) = (lab.victim("zshrc-1"), lab.victim("zshrc-2"), lab.victim("zshrc-3"));
    let victims = [pin_log.as_path(), run_log.as_path(), head_log.as_path()];

    let mut probe = Probe::new();
    plant(&ws, ".git/logs/refs/tower/pin", &pin_log);
    write(&ws, "a.txt", "a3\n");
    probe.check("snapshot (update-ref refs/tower/pin)", git.snapshot(&ws, &base), &victims, &[]);
    plant(&ws, ".git/logs/refs/tower/runs/1", &run_log);
    probe.check("keep (update-ref refs/tower/runs/1)", git.keep(&ws, "refs/tower/runs/1", &pin), &victims, &[]);
    plant(&ws, ".git/logs/HEAD", &head_log);
    probe.check("restore (reset)", git.restore(&ws, &pin), &victims, &[]);
    probe.assert_confined();
}

// F-085: git locks the index through a link and renames the new index over
// the link's target. `.git/index` planted as a link to a path that does not
// exist must not be created by `restore`; one to an index of another
// repository of yours must not replace it.
#[cfg(target_os = "macos")]
#[test]
fn index_links_in_the_workspace_reach_no_file_of_yours() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    write(&ws, "a.txt", "a2\n");
    let pin = git.snapshot(&ws, &base).unwrap().pin;
    let other = lab.repo("other", &[("mine.txt", "mine\n")]);
    write(&other, "staged.txt", "work in progress\n");
    plain(&other, &["add", "staged.txt"]);
    let other_index = other.join(".git/index");
    let before = fs::read(&other_index).unwrap();
    let dangling = lab.path("elsewhere/index");
    fs::create_dir_all(dangling.parent().unwrap()).unwrap();

    let mut probe = Probe::new();
    plant(&ws, ".git/index", &dangling);
    probe.check("restore (index link to a new file)", git.restore(&ws, &pin), &[], &[&dangling]);
    plant(&ws, ".git/index", &other_index);
    let r = git.restore(&ws, &base);
    if fs::read(&other_index).unwrap() != before {
        probe.wrote.push("restore replaced another repository's index".into());
        fs::write(&other_index, &before).unwrap();
    }
    probe.check("restore (index link to your index)", r, &[], &[]);
    assert_eq!(plain(&other, &["diff", "--cached", "--name-only"]), "staged.txt", "your staged change is gone");
    probe.assert_confined();
}

// F-085, F-086 in the verification checkout: code under test runs there
// before Tower's git switches, resets and checks out, and a process it left
// with `setsid` survives the group kill. Its links at the reflogs and the
// index must not make those calls write outside the checkout.
#[cfg(target_os = "macos")]
#[test]
fn links_in_the_verification_checkout_reach_no_file_of_yours() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "a\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    write(&ws, "a.txt", "a2\n");
    let pin = git.snapshot(&ws, &base).unwrap().pin;
    let vdir = lab.path("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    let (pin_log, head_log) = (lab.victim("zshrc-1"), lab.victim("zshrc-2"));
    let victims = [pin_log.as_path(), head_log.as_path()];
    let dangling = lab.path("elsewhere/index");
    fs::create_dir_all(dangling.parent().unwrap()).unwrap();

    let mut probe = Probe::new();
    plant(&vdir, ".git/logs/refs/tower/pin", &pin_log);
    probe.check("switch_to_pin (fetch, reflog)", git.switch_to_pin(&vdir, &ws, &pin), &victims, &[]);
    let _ = fs::remove_file(vdir.join(".git/logs/refs/tower/pin"));
    // Each call must move HEAD (git writes no reflog line for a ref left
    // where it is), so HEAD is put where the call moves it from first.
    let head_at = |rev: &str| {
        let _ = fs::remove_file(vdir.join(".git/logs/HEAD"));
        plain(&vdir, &["checkout", "--quiet", "--force", "--detach", rev]);
        plant(&vdir, ".git/logs/HEAD", &head_log);
    };
    head_at(&base);
    probe.check("switch_to_pin (checkout, reflog)", git.switch_to_pin(&vdir, &ws, &pin), &victims, &[]);
    head_at(&pin);
    probe.check("reset_tracked (reflog)", git.reset_tracked(&vdir, &base), &victims, &[]);
    head_at(&base);
    probe.check("checkout_detached (reflog)", git.checkout_detached(&vdir, &pin), &victims, &[]);
    let _ = fs::remove_file(vdir.join(".git/logs/HEAD"));
    plain(&vdir, &["checkout", "--quiet", "--force", "--detach", &base]);
    plant(&vdir, ".git/index", &dangling);
    probe.check("switch_to_pin (index)", git.switch_to_pin(&vdir, &ws, &pin), &[], &[&dangling]);
    probe.check("reset_tracked (index)", git.reset_tracked(&vdir, &base), &[], &[&dangling]);
    probe.check("checkout_detached (index)", git.checkout_detached(&vdir, &pin), &[], &[&dangling]);
    probe.assert_confined();
}

// The repository's root is the directory Tower names, never one a link
// there leads to: Seatbelt judges real paths, so a root that is itself a
// link would open its target to every write.
#[cfg(target_os = "macos")]
#[test]
fn a_repository_whose_directory_is_a_link_is_refused() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "a\n")]);
    let git = lab.tower();
    let real = lab.path("real-ws");
    let base = git.prepare_workspace(&repo, "main", &real, "g-1").unwrap();
    let ws = lab.path("ws");
    std::os::unix::fs::symlink(&real, &ws).unwrap();
    write(&real, "a.txt", "a2\n");
    let refused = git.snapshot(&ws, &base);
    assert!(refused.is_err(), "pinned through a link in place of the workspace: {refused:?}");
    assert!(git.has_changes(&ws).is_err(), "polled through a link in place of the workspace");
}

// Honest use: a workspace and a verification checkout with no links work
// as before, reflogs inside the repository are still written, and a root
// holding a space and a quote (which the profile must quote) changes
// nothing.
#[test]
fn honest_goals_still_snapshot_restore_and_verify() {
    for sub in ["", "Tower \"data\" dir"] {
        let lab = Lab::in_dir(sub);
        let repo = lab.repo("repo", &[("a.txt", "a\n"), ("t/x.test.js", "assert(1)\n")]);
        let git = lab.tower();
        let ws = lab.path("ws");
        let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
        write(&ws, "a.txt", "a2\n");
        write(&ws, "new.txt", "n\n");
        assert!(git.has_changes(&ws).unwrap(), "{sub}");
        assert_eq!(git.touched(&ws, &base).unwrap(), ["a.txt", "new.txt"], "{sub}");
        let snap = git.snapshot(&ws, &base).unwrap();
        assert_eq!(snap.changed, ["a.txt", "new.txt"], "{sub}");
        git.keep(&ws, "refs/tower/runs/1", &snap.pin).unwrap();
        assert_eq!(git.list_run_snapshots(&ws).unwrap().len(), 2, "{sub}");
        let head_log = reflog_lines(&ws);
        write(&ws, "a.txt", "scribble\n");
        git.restore(&ws, &snap.pin).unwrap();
        assert_eq!(fs::read_to_string(ws.join("a.txt")).unwrap(), "a2\n", "{sub}");
        assert!(reflog_lines(&ws) > head_log, "{sub}: restore wrote no reflog line in the workspace");
        let files = git.diff(&ws, &base, &snap.pin).unwrap();
        assert_eq!(files.len(), 2, "{sub}");
        git.revert_hunk(&ws, &base, &snap.pin, "a.txt", 0).unwrap();
        assert_eq!(fs::read_to_string(ws.join("a.txt")).unwrap(), "a\n", "{sub}");

        let vdir = lab.path("verify");
        git.trusted_checkout(&repo, &base, &vdir).unwrap();
        let v_log = reflog_lines(&vdir);
        git.switch_to_pin(&vdir, &ws, &snap.pin).unwrap();
        assert_eq!(fs::read_to_string(vdir.join("new.txt")).unwrap(), "n\n", "{sub}");
        assert!(reflog_lines(&vdir) > v_log, "{sub}: the checkout's reflog was not written");
        write(&vdir, "a.txt", "changed by a criterion\n");
        write(&vdir, "out.log", "x\n");
        git.reset_tracked(&vdir, &snap.pin).unwrap();
        assert_eq!(fs::read_to_string(vdir.join("a.txt")).unwrap(), "a2\n", "{sub}");
        git.clean_untracked(&vdir).unwrap();
        assert!(!vdir.join("out.log").exists(), "{sub}");
        git.checkout_detached(&vdir, &base).unwrap();
        assert!(!vdir.join("new.txt").exists(), "{sub}");
        assert_eq!(git.ls_files(&vdir).unwrap(), ["a.txt", "t/x.test.js"], "{sub}");

        let (branch, _) = git.seal(&repo, &ws, &base, &snap.pin, "tower/g-1", "g-1").unwrap();
        assert_eq!(plain(&repo, &["show", &format!("{branch}:new.txt")]), "n", "{sub}");
    }
}
