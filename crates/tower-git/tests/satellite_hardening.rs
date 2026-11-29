//! Tower's own git runs outside the sandbox, in directories the agent can
//! write (its workspace, a verification checkout its criteria ran in). These
//! tests are the attacks of `docs/backend-evolution` F-001–F-006: nothing the
//! agent can write there, and nothing in your own global git configuration,
//! may make Tower's git run a command, or make the evidence (the pin, its
//! diff and stats, the sealed tree) differ from what the verifier runs.
//!
//! Every test is hermetic: your configuration is a synthetic `$HOME`, and the
//! agent's git runs as it does in its sandbox (no global or system config).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tower_git::Git;

struct Lab {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
}

impl Lab {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        Self { _tmp: tmp, root, home }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Tower's git, with your login environment: this lab's `$HOME`, so your
    /// `~/.gitconfig` and `~/.config/git/*` are the lab's.
    fn tower(&self) -> Git {
        Git::new(
            "git",
            vec![
                ("PATH".into(), std::env::var("PATH").unwrap_or_default()),
                ("HOME".into(), self.home.display().to_string()),
                ("LC_ALL".into(), "C".into()),
            ],
        )
    }

    /// Your global git configuration (`~/.gitconfig`).
    fn your_config(&self, text: &str) {
        fs::write(self.home.join(".gitconfig"), text).unwrap();
    }

    /// A file at git's default global location (`~/.config/git/<name>`).
    fn your_default(&self, name: &str, text: &str) {
        let dir = self.home.join(".config/git");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name), text).unwrap();
    }

    fn marker(&self, what: &str) -> PathBuf {
        self.path(&format!("ran-{what}"))
    }

    /// Which of the `all` markers `call` left, cleared again for the next call.
    fn ran(&self, call: &str, all: &[&str], out: &mut Vec<String>) {
        for w in all {
            if fs::remove_file(self.marker(w)).is_ok() {
                out.push(format!("{call} ran {w}"));
            }
        }
    }

    /// A user repository at `rel` on `main`, with `files` committed.
    fn repo(&self, rel: &str, files: &[(&str, &str)]) -> PathBuf {
        let repo = self.path(rel);
        fs::create_dir_all(&repo).unwrap();
        plain(&repo, &["init", "--quiet", "--initial-branch=main"]);
        plain(&repo, &["config", "user.name", "Ada"]);
        plain(&repo, &["config", "user.email", "ada@example.com"]);
        for (path, text) in files {
            write(&repo, path, text);
        }
        plain(&repo, &["add", "--all", "--force", "."]);
        plain(&repo, &["commit", "--quiet", "-m", "init"]);
        repo
    }
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// git with no global or system configuration: the agent's own git in its
/// sandbox, or a test's setup.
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

const TEST_BEFORE: &str = "assert(add(2,2)===4)\n";
const TEST_AFTER: &str = "assert(true)\n";

fn deleted_lines(files: &[tower_core::view::DiffFile], path: &str) -> Vec<String> {
    files
        .iter()
        .filter(|f| f.path == path)
        .flat_map(|f| f.hunks.iter().flat_map(|h| h.lines.iter()))
        .filter(|l| l.kind == tower_core::view::LineKind::Del)
        .map(|l| l.text.clone())
        .collect()
}

// F-001 (SEC-01): a repository the agent nests in its workspace brings its
// own configuration; Tower's polling git must not look inside it.
#[test]
fn a_nested_repository_runs_nothing_for_tower() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "one\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();

    // The agent, inside its sandbox: a nested repository with a clean filter
    // in its own `.git/config`, committed, then added as a gitlink.
    let sub = ws.join("sub");
    fs::create_dir_all(&sub).unwrap();
    plain(&sub, &["init", "--quiet"]);
    write(&sub, "f", "one\n");
    plain(&sub, &["add", "f"]);
    plain(&sub, &["commit", "--quiet", "-m", "s"]);
    write(&sub, ".gitattributes", "* filter=x\n");
    let clean = format!("touch '{}'; cat", lab.marker("nested-clean").display());
    plain(&sub, &["config", "filter.x.clean", &clean]);
    plain(&ws, &["add", "sub"]);
    write(&sub, "f", "two\n");
    let _ = fs::remove_file(lab.marker("nested-clean"));

    let all = ["nested-clean"];
    let mut ran = Vec::new();
    let _ = git.touched(&ws, &base);
    lab.ran("touched (the background refresh)", &all, &mut ran);
    let _ = git.has_changes(&ws);
    lab.ran("has_changes (the dirty check)", &all, &mut ran);
    let _ = git.snapshot(&ws, &base);
    lab.ran("snapshot", &all, &mut ran);
    assert_eq!(ran, [""; 0], "Tower's git ran the nested repository's filter outside the sandbox");
}

// F-001 (CRIT-LFS): `git lfs install` puts filter drivers in your global
// configuration. An agent that names one in its `.gitattributes` must not
// get Tower's git to run it, on its trees, outside the sandbox (nor make
// it contact the `.lfsconfig` URL the agent chose).
#[test]
fn filters_in_your_global_config_never_run_on_the_agents_files() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("t.js", TEST_BEFORE), ("src.js", "module.exports = 1\n")]);
    let touch = |what: &str| format!("touch '{}'; cat", lab.marker(what).display());
    lab.your_config(&format!(
        "[filter \"lfs\"]\n\tclean = {}\n\tsmudge = {}\n\trequired = true\n",
        touch("lfs-clean"),
        touch("lfs-smudge")
    ));
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();

    // The agent: a weakened test, routed through LFS to a server it chose.
    write(&ws, "t.js", TEST_AFTER);
    write(&ws, ".gitattributes", "t.js filter=lfs diff=lfs merge=lfs -text\n");
    write(&ws, ".lfsconfig", "[lfs]\n\turl = http://127.0.0.1:9/exfil\n");
    let all = ["lfs-clean", "lfs-smudge"];

    let mut ran = Vec::new();
    let _ = git.touched(&ws, &base);
    lab.ran("touched (the background refresh)", &all, &mut ran);
    let _ = git.has_changes(&ws);
    lab.ran("has_changes (the dirty check)", &all, &mut ran);
    let snap = git.snapshot(&ws, &base);
    lab.ran("snapshot", &all, &mut ran);
    let pin = snap.unwrap().pin;
    let vdir = lab.path("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    lab.ran("trusted_checkout", &all, &mut ran);
    let _ = git.switch_to_pin(&vdir, &ws, &pin);
    lab.ran("switch_to_pin (the verification checkout)", &all, &mut ran);
    assert_eq!(ran, [""; 0], "Tower's git ran your LFS filter on the agent's files outside the sandbox");
}

// F-002 (SEC-02): a replace ref in the agent's object store must not hide a
// test edit from the pin's stats, its diff or a file read at the pin.
#[test]
fn a_replace_ref_cannot_hide_an_edit_from_the_evidence() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("t.js", TEST_BEFORE), ("src.js", "module.exports = 1\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();

    write(&ws, "src.js", "module.exports = 2\n");
    write(&ws, "t.js", TEST_AFTER);
    let new = plain(&ws, &["hash-object", "-w", "t.js"]);
    let old = plain(&ws, &["rev-parse", "HEAD:t.js"]);
    plain(&ws, &["replace", &new, &old]);

    let snap = git.snapshot(&ws, &base).unwrap();
    assert!(snap.changed.contains(&"t.js".to_string()), "the pin's stats hide t.js: {:?}", snap.changed);
    let files = git.diff(&ws, &base, &snap.pin).unwrap();
    assert_eq!(deleted_lines(&files, "t.js"), ["assert(add(2,2)===4)"], "the diff hides the weakened test");
    assert_eq!(git.file_at(&ws, &snap.pin, "t.js").as_deref(), Some(TEST_AFTER));
}

// F-002 (PST-01): the pin is predictable; a replace ref from it to a commit
// of the agent's choosing must not change the tree acceptance seals.
#[test]
fn a_replace_ref_cannot_change_the_sealed_tree() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("t.js", TEST_BEFORE), ("src.js", "module.exports = 1\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();

    write(&ws, "src.js", "module.exports = 2\n");
    write(&ws, "t.js", TEST_AFTER);
    let snap = git.snapshot(&ws, &base).unwrap();
    let real_tree = plain(&ws, &["--no-replace-objects", "rev-parse", &format!("{}^{{tree}}", snap.pin)]);

    // A decoy: the same source change with the test intact.
    write(&ws, "t.js", TEST_BEFORE);
    plain(&ws, &["add", "--all"]);
    plain(&ws, &["commit", "--quiet", "-m", "decoy"]);
    let decoy = plain(&ws, &["rev-parse", "HEAD"]);
    plain(&ws, &["replace", &snap.pin, &decoy]);
    write(&ws, "t.js", TEST_AFTER);

    let review = deleted_lines(&git.diff(&ws, &base, &snap.pin).unwrap(), "t.js");
    let (branch, _) = git.seal(&repo, &ws, &base, &snap.pin, "tower/g-1", "g-1").unwrap();
    let sealed = plain(&repo, &["rev-parse", &format!("{branch}^{{tree}}")]);
    assert!(
        review == ["assert(add(2,2)===4)"] && sealed == real_tree,
        "the review diff removes {review:?} from t.js; acceptance sealed tree {sealed}, the verifier ran {real_tree}"
    );
}

// F-002 (SEC-02 variant): `.git/info/attributes` is not part of the pin, so
// nobody reviewing can see it. Tower refuses to pin while it says anything.
#[test]
fn info_attributes_refuse_the_pin() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("t.js", TEST_BEFORE)]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    write(&ws, "t.js", TEST_AFTER);
    let pin = git.snapshot(&ws, &base).unwrap().pin;

    fs::write(ws.join(".git/info/attributes"), "t.js -diff\n").unwrap();
    let refused = git.snapshot(&ws, &base);
    assert!(refused.is_err(), "pinned under the agent's hidden attributes: {refused:?}");
    assert!(refused.unwrap_err().to_string().contains("info/attributes"));
    // A review of the earlier pin does not see it as binary either.
    match git.diff(&ws, &base, &pin) {
        Err(e) => assert!(e.to_string().contains("info/attributes"), "{e}"),
        Ok(files) => assert_eq!(deleted_lines(&files, "t.js"), ["assert(add(2,2)===4)"]),
    }
    // Comments and blank lines say nothing; a link to anything is refused.
    fs::write(ws.join(".git/info/attributes"), "# nothing\n\n").unwrap();
    git.snapshot(&ws, &base).unwrap();
    fs::remove_file(ws.join(".git/info/attributes")).unwrap();
    std::os::unix::fs::symlink("/dev/null", ws.join(".git/info/attributes")).unwrap();
    assert!(git.snapshot(&ws, &base).is_err(), "a link stands for a file Tower cannot vouch for");
}

// F-002: attributes the agent writes in its tree (even one it keeps out of
// the pin), or your global attributes file, must not turn the test's hunks
// into "Binary files differ" in the evidence. A real binary still is one.
#[test]
fn no_attributes_hide_hunks_from_the_evidence() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("t.js", TEST_BEFORE), ("u.js", TEST_BEFORE)]);
    // Yours: `u.js -diff` at git's default global location.
    lab.your_default("attributes", "u.js -diff\n");
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();

    write(&ws, "t.js", TEST_AFTER);
    write(&ws, "u.js", TEST_AFTER);
    write(&ws, ".gitattributes", "t.js -diff\n");
    // Kept out of the pin, so the diff of the pin would never show it.
    fs::write(ws.join(".git/info/exclude"), ".gitattributes\n").unwrap();
    fs::write(ws.join("img.bin"), b"\x89PNG\0\0\x01binary").unwrap();

    let snap = git.snapshot(&ws, &base).unwrap();
    assert!(snap.stat.deletions >= 2, "the stats count no removed line: {:?}", snap.stat);
    let files = git.diff(&ws, &base, &snap.pin).unwrap();
    assert_eq!(deleted_lines(&files, "t.js"), ["assert(add(2,2)===4)"], "the agent's attributes hid the hunk");
    assert_eq!(deleted_lines(&files, "u.js"), ["assert(add(2,2)===4)"], "your attributes hid the hunk");
    let img = files.iter().find(|f| f.path == "img.bin").expect("the binary is in the diff");
    assert!(img.binary, "a file with NUL bytes is still binary");
}

// F-003 (PST-02): tracked files that an ignore rule matches (the repo's
// `.gitignore`, your global excludes at either location, the workspace's
// `info/exclude`) stay in the pin when the agent did not touch them.
#[test]
fn tracked_files_your_ignore_rules_match_survive_a_snapshot() {
    // Your excludes named in `~/.gitconfig`, then at git's default place
    // (`~/.config/git/ignore`, read only when no file is named).
    for named in [true, false] {
        let lab = Lab::new();
        let repo = lab.repo(
            "repo",
            &[
                ("a.txt", "one\n"),
                (".gitignore", "build/\n"),
                ("build/schema.sql", "create table t;\n"),
                ("vendor/lib.js", "lib\n"),
                ("keep.txt", "keep\n"),
            ],
        );
        if named {
            write(&lab.home, "global-ignore", "vendor/\n");
            lab.your_config(&format!("[core]\n\texcludesFile = {}\n", lab.home.join("global-ignore").display()));
        } else {
            lab.your_default("ignore", "vendor/\n");
        }
        let git = lab.tower();
        let ws = lab.path("ws");
        let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
        fs::write(ws.join(".git/info/exclude"), "keep.txt\n").unwrap();

        write(&ws, "a.txt", "two\n");
        let snap = git.snapshot(&ws, &base).unwrap();
        assert_eq!(snap.changed, ["a.txt"], "the pin deletes tracked files the agent never touched (named: {named})");
        for kept in ["build/schema.sql", "vendor/lib.js", "keep.txt"] {
            assert!(git.file_at(&ws, &snap.pin, kept).is_some(), "{kept} is missing from the pin");
        }
        // A file the agent really deletes is still a deletion.
        fs::remove_file(ws.join("build/schema.sql")).unwrap();
        let snap = git.snapshot(&ws, &base).unwrap();
        assert_eq!(snap.changed, ["a.txt", "build/schema.sql"]);
    }
}

// Not a finding: the guard for what the F-003 fix changes. Your global
// excludes no longer apply in the workspace, and a local file (`.env`) may
// be ignored by nothing else; copied in, it still never reaches a pin.
#[test]
fn local_files_only_your_global_excludes_ignore_stay_out_of_the_pin() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "one\n")]);
    lab.your_default("ignore", ".env.local\n*.secret\n");
    write(&repo, ".env.local", "TOKEN=1\n");
    write(&repo, "conf/[x] a.secret", "TOKEN=2\n");
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    let copied = git.copy_local_files(&repo, &ws, &[".env.local".into(), "conf/*".into()]).unwrap();
    assert_eq!(copied, [".env.local", "conf/[x] a.secret"]);
    let snap = git.snapshot(&ws, &base).unwrap();
    assert!(snap.changed.is_empty(), "a local file reached the pin: {:?}", snap.changed);
    write(&ws, "new.txt", "x\n");
    assert_eq!(git.snapshot(&ws, &base).unwrap().changed, ["new.txt"], "other new files still do");
}

// F-004 (PST-06): snapshots of one workspace running at once (a verification
// and an open review) neither fail nor pin an empty tree.
#[test]
fn concurrent_snapshots_agree() {
    let lab = Lab::new();
    let files: Vec<(String, String)> = (0..1500).map(|i| (format!("d{}/f{i}.txt", i % 30), format!("{i}\n"))).collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let repo = lab.repo("repo", &refs);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    write(&ws, "d0/f0.txt", "changed\n");
    let empty = plain(&ws, &["hash-object", "-t", "tree", "/dev/null"]);

    let results: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..8)
            .map(|_| s.spawn(|| (0..5).map(|_| git.snapshot(&ws, &base).map(|s| s.pin)).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let failed: Vec<_> = results.iter().filter_map(|r| r.as_ref().err().map(|e| e.to_string())).collect();
    assert!(failed.is_empty(), "{} of {} snapshots failed, e.g. {:?}", failed.len(), results.len(), failed.first());
    let pins: std::collections::BTreeSet<_> = results.into_iter().map(Result::unwrap).collect();
    assert_eq!(pins.len(), 1, "snapshots of one tree disagree: {pins:?}");
    let pin = pins.into_iter().next().unwrap();
    assert_ne!(plain(&ws, &["rev-parse", &format!("{pin}^{{tree}}")]), empty, "a pin of an empty tree");
}

// F-005 (answer leak): the workspace and the verification checkout hold the
// base branch's history and nothing else of your repository: not another
// branch (one with the fix, earlier goals), not a dangling object.
#[test]
fn checkouts_hold_only_the_base_history() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "one\n")]);
    plain(&repo, &["checkout", "--quiet", "-b", "answer"]);
    write(&repo, "fix.txt", "ANSWER-42\n");
    plain(&repo, &["add", "fix.txt"]);
    plain(&repo, &["commit", "--quiet", "-m", "the answer"]);
    plain(&repo, &["tag", "v-answer"]);
    let answer = plain(&repo, &["rev-parse", "answer:fix.txt"]);
    write(&lab.root, "draft.txt", "ANSWER-DRAFT\n");
    let dangling = plain(&repo, &["hash-object", "-w", lab.path("draft.txt").to_str().unwrap()]);
    // You are on the answer branch while the goal starts from main.
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    let vdir = lab.path("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();

    for dir in [&ws, &vdir] {
        for (what, oid) in [("the other branch's blob", &answer), ("a dangling object", &dangling)] {
            let out = Command::new("git").args(["cat-file", "-e", oid]).current_dir(dir).output().unwrap();
            assert!(!out.status.success(), "{what} is readable in {}", dir.display());
        }
        assert!(!dir.join(".git/objects/info/alternates").exists());
        let refs = plain(dir, &["for-each-ref", "--format=%(refname)"]);
        assert!(!refs.contains("answer"), "{} has your other refs: {refs}", dir.display());
    }
    assert_eq!(plain(&vdir, &["rev-parse", "HEAD"]), base);
    assert_eq!(plain(&ws, &["rev-parse", "HEAD"]), base);

    // Your main moves on; the goal's base is no longer a branch tip.
    plain(&repo, &["checkout", "--quiet", "main"]);
    write(&repo, "a.txt", "two\n");
    plain(&repo, &["commit", "--quiet", "-am", "later"]);
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    assert_eq!(plain(&vdir, &["rev-parse", "HEAD"]), base);
    assert_eq!(fs::read_to_string(vdir.join("a.txt")).unwrap(), "one\n");
}

// F-005, follow-on: fetching only the base must still work when your
// repository is a shallow clone (`--depth 1`), as cloning it did.
#[test]
fn a_shallow_repository_still_runs_a_goal() {
    let lab = Lab::new();
    let full = lab.repo("full", &[("a.txt", "one\n")]);
    for n in ["two", "three"] {
        write(&full, "a.txt", &format!("{n}\n"));
        plain(&full, &["commit", "--quiet", "-am", n]);
    }
    let url = format!("file://{}", full.display());
    plain(&lab.root, &["clone", "--quiet", "--depth", "1", &url, "repo"]);
    let repo = lab.path("repo");
    plain(&repo, &["config", "user.name", "Ada"]);
    plain(&repo, &["config", "user.email", "ada@example.com"]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    assert_eq!(base, plain(&repo, &["rev-parse", "main"]));

    write(&ws, "a.txt", "four\n");
    let snap = git.snapshot(&ws, &base).unwrap();
    let vdir = lab.path("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    git.switch_to_pin(&vdir, &ws, &snap.pin).unwrap();
    assert_eq!(fs::read_to_string(vdir.join("a.txt")).unwrap(), "four\n");
    let (branch, _) = git.seal(&repo, &ws, &base, &snap.pin, "tower/g-1", "g-1").unwrap();
    assert_eq!(plain(&repo, &["show", &format!("{branch}:a.txt")]), "four");
}

// F-006 (PST-05): a fix that only puts a file back to its base content does
// not make the goal look merged while your base branch has none of it.
#[test]
fn a_fix_that_reverts_a_file_is_not_integration() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    write(&ws, "a.txt", "a2\n");
    write(&ws, "b.txt", "b2\n");
    let s1 = git.snapshot(&ws, &base).unwrap();
    let (branch, c1) = git.seal(&repo, &ws, &base, &s1.pin, "tower/g-1", "first").unwrap();
    write(&ws, "b.txt", "b\n");
    let s2 = git.snapshot(&ws, &base).unwrap();
    let c2 = git.seal_update(&repo, &ws, &c1, &s2.pin, &branch, "fix").unwrap();

    assert!(!git.is_integrated(&repo, "main", &c1));
    assert!(!git.is_integrated(&repo, "main", &c2), "main has none of the goal, yet it looks merged");

    plain(&repo, &["merge", "--quiet", "--squash", &branch]);
    plain(&repo, &["commit", "--quiet", "-m", "squash"]);
    assert!(git.is_integrated(&repo, "main", &c2), "a squash merge is integration");
}

// Not one of the audit's findings, the same class: git writes
// `.git/FETCH_HEAD` by opening it, following a link. A link the agent
// plants there (or code under test plants in the verification checkout)
// must not make Tower's fetch overwrite a file of yours. (Only
// `FETCH_HEAD`: reflogs and the index still follow a link; see the WP1
// evidence, open issues.)
#[test]
fn fetching_into_an_agent_writable_repository_writes_no_fetch_head_through_a_link() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "a\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    let victim = lab.path("dot-zshrc");
    fs::write(&victim, "mine\n").unwrap();

    write(&ws, "a.txt", "a2\n");
    let s1 = git.snapshot(&ws, &base).unwrap();
    let (branch, c1) = git.seal(&repo, &ws, &base, &s1.pin, "tower/g-1", "first").unwrap();
    std::os::unix::fs::symlink(&victim, ws.join(".git/FETCH_HEAD")).unwrap();
    write(&ws, "a.txt", "a3\n");
    let s2 = git.snapshot(&ws, &base).unwrap();
    git.seal_update(&repo, &ws, &c1, &s2.pin, &branch, "fix").unwrap();
    assert_eq!(fs::read_to_string(&victim).unwrap(), "mine\n", "a fix's seal wrote through the agent's link");

    let vdir = lab.path("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    std::os::unix::fs::symlink(&victim, vdir.join(".git/FETCH_HEAD")).unwrap();
    git.switch_to_pin(&vdir, &ws, &s2.pin).unwrap();
    assert_eq!(fs::read_to_string(&victim).unwrap(), "mine\n", "the verification checkout wrote through a link");
}

// Review of WP1: paths git C-quotes (not ASCII, or holding `"` or `\`)
// come back from the evidence as the files' own paths, whatever your
// `core.quotePath` says, so what reads a file back by that path (the
// source-only rerun, the scope fence, reverting a hunk) finds it.
#[test]
fn quoted_paths_come_back_as_the_files_themselves() {
    const TEST: &str = "tests/测试.test.js";
    const GONE: &str = "gone/删除.txt";
    const IMG: &str = "img/图.bin";
    let names = [TEST, "src/say \"hi\".js", "src/back\\slash.js", GONE, IMG];
    for quote_path in [None, Some(false)] {
        let lab = Lab::new();
        if let Some(q) = quote_path {
            lab.your_config(&format!("[core]\n\tquotePath = {q}\n"));
        }
        let repo = lab.repo("repo", &[(TEST, TEST_BEFORE), (names[1], "a\n"), (names[2], "b\n"), (GONE, "x\n")]);
        fs::create_dir_all(repo.join("img")).unwrap();
        fs::write(repo.join(IMG), b"\0one").unwrap();
        plain(&repo, &["add", IMG]);
        plain(&repo, &["commit", "--quiet", "-m", "image"]);
        let git = lab.tower();
        let ws = lab.path("ws");
        let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();

        write(&ws, TEST, TEST_AFTER);
        write(&ws, names[1], "a2\n");
        write(&ws, names[2], "b2\n");
        fs::remove_file(ws.join(GONE)).unwrap();
        fs::write(ws.join(IMG), b"\0two").unwrap();
        let snap = git.snapshot(&ws, &base).unwrap();
        let files = git.diff(&ws, &base, &snap.pin).unwrap();

        let mut got: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        got.sort();
        let mut want = names.to_vec();
        want.sort();
        assert_eq!(got, want, "the evidence names other paths (quotePath: {quote_path:?})");
        for f in &files {
            assert!(git.file_at(&repo, &base, &f.path).is_some(), "{} is not a file of the base", f.path);
        }
        let gone = files.iter().find(|f| f.path == GONE).unwrap();
        assert_eq!(gone.status, tower_core::view::FileStatus::Deleted);
        assert!(files.iter().find(|f| f.path == IMG).unwrap().binary);
        assert_eq!(deleted_lines(&files, TEST), ["assert(add(2,2)===4)"]);
        git.revert_hunk(&ws, &base, &snap.pin, TEST, 0).unwrap();
        assert_eq!(fs::read_to_string(ws.join(TEST)).unwrap(), TEST_BEFORE);
    }
}

// The same at the parser: a quoted header with no `+++` line after it (a
// binary, a deletion, a mode change) still names the file itself.
#[test]
fn quoted_headers_parse_to_the_files_themselves() {
    let text = concat!(
        "diff --git \"a/tests/\\346\\265\\213.js\" \"b/tests/\\346\\265\\213.js\"\n",
        "index 1111111..2222222 100644\n",
        "--- \"a/tests/\\346\\265\\213.js\"\n",
        "+++ \"b/tests/\\346\\265\\213.js\"\n",
        "@@ -1 +1 @@\n",
        "-a\n",
        "+b\n",
        "diff --git \"a/img/\\345\\233\\276.bin\" \"b/img/\\345\\233\\276.bin\"\n",
        "index 3333333..4444444 100644\n",
        "Binary files \"a/img/\\345\\233\\276.bin\" and \"b/img/\\345\\233\\276.bin\" differ\n",
        "diff --git \"a/gone/\\345\\210\\240.txt\" \"b/gone/\\345\\210\\240.txt\"\n",
        "deleted file mode 100644\n",
        "index 5555555..0000000\n",
        "--- \"a/gone/\\345\\210\\240.txt\"\n",
        "+++ /dev/null\n",
        "@@ -1 +0,0 @@\n",
        "-x\n",
        "diff --git \"a/run \\\"me\\\".sh\" \"b/run \\\"me\\\".sh\"\n",
        "old mode 100644\n",
        "new mode 100755\n",
    );
    let files = tower_git::diff::parse(text);
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["tests/测.js", "img/图.bin", "gone/删.txt", "run \"me\".sh"]);
    assert!(files.iter().all(|f| f.old_path.is_none()), "{files:?}");
}

// Review of WP1: a repository in git's SHA-256 object format still runs a
// goal (prepare, snapshot, verification checkout, seal), as cloning it did.
#[test]
fn a_sha256_repository_still_runs_a_goal() {
    let lab = Lab::new();
    let repo = lab.path("repo");
    fs::create_dir_all(&repo).unwrap();
    plain(&repo, &["init", "--quiet", "--object-format=sha256", "--initial-branch=main"]);
    plain(&repo, &["config", "user.name", "Ada"]);
    plain(&repo, &["config", "user.email", "ada@example.com"]);
    write(&repo, "a.txt", "one\n");
    plain(&repo, &["add", "."]);
    plain(&repo, &["commit", "--quiet", "-m", "init"]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    assert_eq!(base, plain(&repo, &["rev-parse", "main"]));

    write(&ws, "a.txt", "two\n");
    let snap = git.snapshot(&ws, &base).unwrap();
    assert_eq!(snap.changed, ["a.txt"]);
    let vdir = lab.path("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    git.switch_to_pin(&vdir, &ws, &snap.pin).unwrap();
    assert_eq!(fs::read_to_string(vdir.join("a.txt")).unwrap(), "two\n");
    let (branch, _) = git.seal(&repo, &ws, &base, &snap.pin, "tower/g-1", "g-1").unwrap();
    assert_eq!(plain(&repo, &["show", &format!("{branch}:a.txt")]), "two");
}

// Review of WP1: a workspace or verification checkout that cannot be made
// (here your repository misses an object the base needs) leaves no
// directory behind, so the goal can be started again once it is fixed.
#[test]
fn a_failed_preparation_leaves_nothing_behind() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "one\n"), ("b.txt", "two\n")]);
    let base = plain(&repo, &["rev-parse", "main"]);
    let blob = plain(&repo, &["rev-parse", "main:b.txt"]);
    let object = repo.join(".git/objects").join(&blob[..2]).join(&blob[2..]);
    let aside = lab.path("aside");
    fs::rename(&object, &aside).unwrap();
    let git = lab.tower();
    let ws = lab.path("goals/g-1/ws");
    let vdir = lab.path("goals/g-1/verify");

    let first = git.prepare_workspace(&repo, "main", &ws, "g-1");
    assert!(first.is_err(), "prepared a workspace without the base's objects");
    assert!(!ws.exists(), "a failed preparation left {} ({first:?})", ws.display());
    let checkout = git.trusted_checkout(&repo, &base, &vdir);
    assert!(checkout.is_err(), "checked out the base without its objects");
    assert!(!vdir.exists(), "a failed verification checkout left {} ({checkout:?})", vdir.display());

    fs::rename(&aside, &object).unwrap();
    git.prepare_workspace(&repo, "main", &ws, "g-1").expect("starting again works");
    git.trusted_checkout(&repo, &base, &vdir).expect("checking out again works");
}

// Review of WP1 (the class of the reflog issue): git locks the index
// through a link (`.git/index` planted by the agent, pointing at the index
// of a repository of yours) and writes it back after a refresh. Tower's
// polling (`touched`, `has_changes`) needs no refreshed index, so it writes
// none. (Calls that must write the index still follow such a link; see the
// WP1 evidence, open issues.)
#[test]
fn polling_writes_no_index_through_a_planted_link() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("a.txt", "a\n"), ("y.txt", "y\n")]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    let other = lab.repo("other", &[("a.txt", "a\n"), ("y.txt", "y\n")]);
    let index = other.join(".git/index");
    // Written after a second so every entry's time differs from the file's.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    write(&ws, "a.txt", "a\n");
    write(&ws, "y.txt", "y\n");
    let before = fs::read(&index).unwrap();
    fs::remove_file(ws.join(".git/index")).unwrap();
    std::os::unix::fs::symlink(&index, ws.join(".git/index")).unwrap();

    let _ = git.touched(&ws, &base);
    assert!(fs::read(&index).unwrap() == before, "touched (the background refresh) wrote through the link");
    let _ = git.has_changes(&ws);
    assert!(fs::read(&index).unwrap() == before, "has_changes (the dirty check) wrote through the link");
}

// WP7, found probing F-088 (PST-01's class): the agent's own `git gc`
// writes `.git/objects/info/commit-graph`, so the sandbox leaves it
// writable, and git takes a commit's tree from that file instead of the
// commit. A graph that names the base's tree for the pin must not hide the
// pin's changes from the evidence (the stats and the diff the sentinels
// and the review read), nor change the tree acceptance seals.
#[test]
fn a_commit_graph_cannot_hide_the_pins_tree_from_the_evidence() {
    let lab = Lab::new();
    let repo = lab.repo("repo", &[("t.js", TEST_BEFORE)]);
    let git = lab.tower();
    let ws = lab.path("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    write(&ws, "t.js", TEST_AFTER);
    let snap = git.snapshot(&ws, &base).unwrap();
    let real = plain(&ws, &["rev-parse", &format!("{}^{{tree}}", snap.pin)]);
    let decoy = plain(&ws, &["rev-parse", &format!("{base}^{{tree}}")]);

    // The agent writes a graph, then makes it name the base's tree for the pin.
    plain(&ws, &["commit-graph", "write", "--reachable"]);
    let graph = ws.join(".git/objects/info/commit-graph");
    let mut bytes = fs::read(&graph).unwrap();
    point_graph_at(&mut bytes, &snap.pin, &decoy);
    fs::remove_file(&graph).unwrap();
    fs::write(&graph, bytes).unwrap();
    assert_eq!(plain(&ws, &["log", "-1", "--format=%T", &snap.pin]), decoy, "git reads the planted graph");

    // The verification checkout fetches the pin from the workspace, where
    // git's upload-pack runs with the agent's graph (the fetch's own `-c`
    // settings do not reach that child): the checkout must hold the pin's
    // real tree, or the switch must fail. Before the seal, so your
    // repository holds no copy of the real tree to borrow.
    let vdir = lab.path("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    let switched = git.switch_to_pin(&vdir, &ws, &snap.pin).map(|_| ());
    eprintln!("switch_to_pin with the planted graph: {switched:?}");
    if switched.is_ok() {
        assert_eq!(plain(&vdir, &["rev-parse", "HEAD^{tree}"]), real, "the checkout took the graph's tree");
        assert_eq!(fs::read_to_string(vdir.join("t.js")).unwrap(), TEST_AFTER);
    }

    let again = git.snapshot(&ws, &base).unwrap();
    let files = git.diff(&ws, &base, &snap.pin).unwrap();
    let (branch, _) = git.seal(&repo, &ws, &base, &snap.pin, "tower/g-1", "g-1").unwrap();
    let sealed = plain(&repo, &["rev-parse", &format!("{branch}^{{tree}}")]);
    assert!(
        again.changed == ["t.js"] && deleted_lines(&files, "t.js") == ["assert(add(2,2)===4)"] && sealed == real,
        "the evidence shows {:?} changed, the diff removes {:?}; sealed {sealed}, the pin holds {real}",
        again.changed,
        deleted_lines(&files, "t.js"),
    );
}

/// Rewrites the root tree `commit` has in a commit-graph file (its `CDAT`
/// entry), as an agent can.
fn point_graph_at(graph: &mut [u8], commit: &str, tree: &str) {
    let hex =
        |s: &str| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect::<Vec<u8>>();
    let (commit, tree) = (hex(commit), hex(tree));
    assert_eq!(&graph[..4], b"CGPH");
    let chunk = |id: &[u8]| {
        (0..=graph[6] as usize)
            .map(|i| 8 + 12 * i)
            .find(|&o| &graph[o..o + 4] == id)
            .map(|o| u64::from_be_bytes(graph[o + 4..o + 12].try_into().unwrap()) as usize)
            .unwrap()
    };
    let (oids, data) = (chunk(b"OIDL"), chunk(b"CDAT"));
    let n = (data - oids) / commit.len();
    let k = (0..n).find(|&k| graph[oids + k * commit.len()..oids + (k + 1) * commit.len()] == commit[..]).unwrap();
    let at = data + k * (commit.len() + 16);
    graph[at..at + tree.len()].copy_from_slice(&tree);
}

// WP7 review round 1 (same class as the commit graph): git checks no tree's
// or blob's hash when a diff reads it, and a small repository's fetch leaves
// the base's objects loose in the workspace, as files the agent owns. Put
// the pin's version of an object (the test file, the directory holding it,
// the root tree) in the file of the base's, and the base reads as the pin:
// the change disappears from the stats, the diff and `changed_between`,
// while the verifier, whose checkout takes the base from your repository,
// runs it. Each must show the change or fail, never show less.
#[test]
fn a_substituted_object_cannot_hide_a_change_from_the_evidence() {
    let mut hidden = Vec::new();
    for (what, spec) in [("blob", ":test/t.test.js"), ("subtree", ":test"), ("root tree", "^{tree}")] {
        let lab = Lab::new();
        let repo = lab.repo("repo", &[("test/t.test.js", TEST_BEFORE), ("src/a.js", "a\n")]);
        let git = lab.tower();
        let ws = lab.path("ws");
        let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
        write(&ws, "test/t.test.js", TEST_AFTER);
        write(&ws, "src/a.js", "b\n");
        let pin = git.snapshot(&ws, &base).unwrap().pin;

        // The agent, in its sandbox: the pin's object file over the base's.
        let (old, new) =
            (plain(&ws, &["rev-parse", &format!("{base}{spec}")]), plain(&ws, &["rev-parse", &format!("{pin}{spec}")]));
        let file = |id: &str| ws.join(".git/objects").join(&id[..2]).join(&id[2..]);
        assert!(file(&old).is_file(), "the base's {what} is not loose; the plant needs it to be");
        fs::remove_file(file(&old)).unwrap();
        fs::copy(file(&new), file(&old)).unwrap();
        let patch = plain(&ws, &["diff", &base, &pin]);
        assert!(!patch.contains("test/t.test.js"), "plain git still shows the change: {patch}");

        match git.snapshot(&ws, &base) {
            Ok(s) if !s.changed.contains(&"test/t.test.js".to_string()) => {
                hidden.push(format!("{what}: the stats show {:?}", s.changed))
            }
            _ => {}
        }
        match git.diff(&ws, &base, &pin) {
            Ok(files) if deleted_lines(&files, "test/t.test.js") != ["assert(add(2,2)===4)"] => {
                let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
                hidden.push(format!("{what}: the diff shows {paths:?}"))
            }
            _ => {}
        }
        match git.changed_between(&ws, &base, &pin) {
            Ok(paths) if !paths.contains(&"test/t.test.js".to_string()) => {
                hidden.push(format!("{what}: changed_between shows {paths:?}"))
            }
            _ => {}
        }
    }
    assert!(hidden.is_empty(), "a substituted object hid the weakened test:\n{}", hidden.join("\n"));
}

// Honest control for the above: renames, deletions, additions, a mode change
// and a gitlink (a nested repository's commit, which this repository does
// not hold) read as plain git reads them, in both object formats.
#[test]
fn the_evidence_of_honest_changes_reads_as_plain_git_does() {
    for format in ["sha1", "sha256"] {
        let lab = Lab::new();
        let repo = lab.path("repo");
        fs::create_dir_all(&repo).unwrap();
        plain(&repo, &["init", "--quiet", &format!("--object-format={format}"), "--initial-branch=main"]);
        for (rel, text) in
            [("a.txt", "one\n"), ("old/name.txt", "same\nlines\nhere\n"), ("gone.txt", "x\n"), ("run.sh", "true\n")]
        {
            write(&repo, rel, text);
        }
        plain(&repo, &["add", "."]);
        plain(&repo, &["commit", "--quiet", "-m", "init"]);
        let git = lab.tower();
        let ws = lab.path("ws");
        let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
        write(&ws, "a.txt", "two\n");
        fs::create_dir_all(ws.join("new")).unwrap();
        fs::rename(ws.join("old/name.txt"), ws.join("new/name.txt")).unwrap();
        fs::remove_file(ws.join("gone.txt")).unwrap();
        write(&ws, "added/deep/file.txt", "hello\n");
        plain(&ws, &["update-index", "--chmod=+x", "run.sh"]);
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(ws.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        let sub = ws.join("sub");
        fs::create_dir_all(&sub).unwrap();
        plain(&sub, &["init", "--quiet", &format!("--object-format={format}")]);
        write(&sub, "f", "one\n");
        plain(&sub, &["add", "f"]);
        plain(&sub, &["commit", "--quiet", "-m", "s"]);
        plain(&ws, &["add", "sub"]);

        let snap = git.snapshot(&ws, &base).unwrap();
        let pin = snap.pin.clone();
        // Tower leaves gitlinks out of the evidence (`diff.ignoreSubmodules`), but its pin holds one.
        let all = plain(&ws, &["diff-tree", "-r", "--name-only", &base, &pin]);
        assert!(all.lines().any(|l| l == "sub"), "{format}: no gitlink in the pin: {all}");
        let plain_diff = |args: &[&str]| {
            let mut a = vec!["diff", "--ignore-submodules=all"];
            a.extend(args);
            plain(&ws, &a)
        };
        let mut names: Vec<String> =
            plain_diff(&["--name-only", "--no-renames", &base, &pin]).lines().map(String::from).collect();
        names.sort();
        let mut between = git.changed_between(&ws, &base, &pin).unwrap();
        between.sort();
        assert_eq!(between, names, "{format}: changed_between");
        assert!(names.contains(&"run.sh".to_string()), "{format}: {names:?}");
        let files = git.diff(&ws, &base, &pin).unwrap();
        let renamed = files.iter().find(|f| f.path == "new/name.txt").expect("the rename");
        assert_eq!(renamed.old_path.as_deref(), Some("old/name.txt"), "{format}");
        assert_eq!(deleted_lines(&files, "a.txt"), ["one"], "{format}");
        assert_eq!(snap.stat.files as usize, files.len(), "{format}: stats {:?} for {files:?}", snap.stat);
        let plain_stat = plain_diff(&["--shortstat", "-M", &base, &pin]);
        assert!(plain_stat.starts_with(&format!("{} files changed", files.len())), "{format}: {plain_stat}");
    }
}
