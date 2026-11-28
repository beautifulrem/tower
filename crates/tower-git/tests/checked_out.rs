//! FR-02: a verification checkout's tracked files after a reset are the revision's as git checked it out there
//! before code under test ran, whatever that code did to the checkout's `.git/index` or `.git/objects` (which it can
//! write), or the reset is an error. The attacks are the ones `docs/backend-evolution/evidence/FR-02.md` ran with
//! Tower's own confined git; here they are done with plain git in the checkout, as code under test would.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tower_git::{Git, GitError};

const STRICT: &str = "assert.strictEqual(f(2), 4)\n";
const WEAK: &str = "assert.ok(true)\n";

fn plain(dir: &Path, args: &[&str]) -> String {
    plain_in(dir, args, None)
}

/// git as code under test runs it in the checkout (no global or system configuration), with `input` on stdin.
fn plain_in(dir: &Path, args: &[&str], input: Option<&str>) -> String {
    use std::io::Write;
    let mut c = Command::new("git");
    c.args(args).current_dir(dir).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1");
    c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    if let Some(text) = input {
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// Tower's git, with a home of its own under `root`.
fn tower(root: &Path) -> Git {
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    Git::new(
        "git",
        vec![
            ("PATH".into(), std::env::var("PATH").unwrap_or_default()),
            ("HOME".into(), home.display().to_string()),
            ("LC_ALL".into(), "C".into()),
        ],
    )
}

/// A base with a strict test, a workspace whose snapshot changes the source (and adds `extra`), and a verification
/// checkout switched to that snapshot: (git, checkout, base, pin).
struct Lab {
    _tmp: tempfile::TempDir,
    git: Git,
    vdir: PathBuf,
    base: String,
    pin: String,
}

impl Lab {
    fn new(base_files: &[(&str, &str)], extra: &[(&str, &str)]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let repo = root.join("repo");
        fs::create_dir_all(&repo).unwrap();
        plain(&repo, &["init", "--quiet", "--initial-branch=main"]);
        plain(&repo, &["config", "user.name", "Ada"]);
        plain(&repo, &["config", "user.email", "ada@example.com"]);
        write(&repo, "src/f.js", "f = (x) => x + 1\n");
        write(&repo, "test/f.test.js", STRICT);
        for (p, t) in base_files {
            write(&repo, p, t);
        }
        plain(&repo, &["add", "."]);
        plain(&repo, &["commit", "--quiet", "-m", "init"]);
        let git = tower(&root);
        let ws = root.join("ws");
        let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
        write(&ws, "src/f.js", "f = (x) => x * 2\n");
        for (p, t) in extra {
            write(&ws, p, t);
        }
        let pin = git.snapshot(&ws, &base).unwrap().pin;
        let vdir = root.join("verify");
        git.trusted_checkout(&repo, &base, &vdir).unwrap();
        git.switch_to_pin(&vdir, &ws, &pin).unwrap();
        Lab { _tmp: tmp, git, vdir, base, pin }
    }

    fn test_file(&self) -> String {
        fs::read_to_string(self.vdir.join("test/f.test.js")).unwrap()
    }

    /// The loose object file of `id` in the checkout.
    fn object(&self, id: &str) -> PathBuf {
        self.vdir.join(".git/objects").join(&id[..2]).join(&id[2..])
    }

    /// Code under test writes `text` as a loose object and puts it in the file of `id` (as WP7's agent did).
    fn substitute(&self, id: &str, kind: &str, text: &str) {
        let new = plain_in(&self.vdir, &["hash-object", "-w", "-t", kind, "--stdin"], Some(text));
        assert!(self.object(id).is_file(), "{id} is not loose; the plant needs it to be");
        fs::remove_file(self.object(id)).unwrap();
        fs::copy(self.object(&new), self.object(id)).unwrap();
    }
}

fn not_as_checked_out(r: tower_git::Result<()>) -> String {
    match r {
        Err(GitError::NotAsCheckedOut { path, .. }) => path,
        other => panic!("the reset was not refused: {other:?}"),
    }
}

/// The files came back, but git's index (or HEAD) did not: the path named, after a reset.
fn index_not_as_checked_out(r: tower_git::Result<()>) -> String {
    match r {
        Err(GitError::IndexNotAsCheckedOut { path, at_checkout: false, .. }) => path,
        other => panic!("the reset was not refused for its index: {other:?}"),
    }
}

/// Control: what criteria change in tracked files is put back, and the check passes, for the snapshot and the base.
#[test]
fn a_reset_puts_back_what_code_changed_and_passes() {
    let lab = Lab::new(&[], &[]);
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    write(&lab.vdir, "test/f.test.js", WEAK);
    fs::remove_file(lab.vdir.join("src/f.js")).unwrap();
    write(&lab.vdir, "untracked.txt", "setup output\n");
    lab.git.reset_to(&lab.vdir, &pin).unwrap();
    assert_eq!(lab.test_file(), STRICT);
    assert!(lab.vdir.join("untracked.txt").is_file(), "untracked files stay (installed dependencies)");

    // The base, recorded at its own checkout, and back again to the snapshot.
    let lab = Lab::new(&[], &[]);
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    let vdir2 = lab.vdir.with_file_name("verify-base");
    let repo = lab.vdir.with_file_name("repo");
    lab.git.trusted_checkout(&repo, &lab.base, &vdir2).unwrap();
    let base = lab.git.checked_out(&vdir2, &lab.base).unwrap();
    write(&vdir2, "src/f.js", "changed\n");
    lab.git.reset_to(&vdir2, &base).unwrap();
    assert_eq!(fs::read_to_string(vdir2.join("src/f.js")).unwrap(), "f = (x) => x + 1\n");
    lab.git.reset_to(&lab.vdir, &pin).unwrap();
}

/// The final review's reproduction: a skip-worktree entry keeps its file through `reset --hard`. The reset is
/// refused, naming the file. An assume-unchanged entry's file is rewritten by git 2.56's reset, but the mark itself
/// survives it, so the index is refused (review round 2).
#[test]
fn an_index_entry_cannot_keep_a_tracked_file_from_the_reset() {
    let lab = Lab::new(&[], &[]);
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    plain(&lab.vdir, &["update-index", "--skip-worktree", "test/f.test.js"]);
    write(&lab.vdir, "test/f.test.js", WEAK);
    assert_eq!(not_as_checked_out(lab.git.reset_to(&lab.vdir, &pin)), "test/f.test.js");
    assert_eq!(lab.test_file(), WEAK, "what `reset --hard` alone left there");

    let lab = Lab::new(&[], &[]);
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    plain(&lab.vdir, &["update-index", "--assume-unchanged", "test/f.test.js"]);
    write(&lab.vdir, "test/f.test.js", WEAK);
    assert_eq!(index_not_as_checked_out(lab.git.reset_to(&lab.vdir, &pin)), "test/f.test.js");
    assert_eq!(lab.test_file(), STRICT, "the file came back; its mark did not go");
    assert!(plain(&lab.vdir, &["ls-files", "-v", "test/f.test.js"]).starts_with("h "), "what `reset --hard` left");
}

/// Review round 2: a mark on an index entry whose file is the revision's survives `reset --hard`, and git in a
/// criterion then does not see the revision's tracked files (a skip-worktree or assume-unchanged file is left out of
/// `git diff`, an intent-to-add one shows as added). Each is refused after a reset, naming the path, though every file
/// holds the revision's bytes; so is an entry the revision does not track (from a `test/` tree written under the real
/// one's id, with the index removed so the reset reads it). A mark already there when the revision is recorded (left
/// by the base phase) is refused then, not blamed on code under test at the first reset.
#[test]
fn an_index_mark_on_an_unchanged_file_is_refused() {
    let empty = [("test/empty.txt", "")];
    for (mark, path) in [
        ("skip-worktree", "test/f.test.js"),
        ("assume-unchanged", "test/f.test.js"),
        ("intent-to-add", "test/empty.txt"),
        ("split-index", "test/f.test.js"),
    ] {
        let lab = Lab::new(&empty, &[]);
        let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
        if mark == "intent-to-add" {
            plain(&lab.vdir, &["rm", "--quiet", "--cached", path]);
            plain(&lab.vdir, &["add", "--intent-to-add", path]);
        } else if mark == "split-index" {
            // The mark in a split index (`.git/sharedindex.*` plus the index's link to it), as experiment (b5) did.
            plain(&lab.vdir, &["update-index", "--split-index"]);
            plain(&lab.vdir, &["update-index", "--skip-worktree", path]);
            assert!(
                fs::read_dir(lab.vdir.join(".git"))
                    .unwrap()
                    .any(|e| { e.unwrap().file_name().to_string_lossy().starts_with("sharedindex.") })
            );
        } else {
            plain(&lab.vdir, &["update-index", &format!("--{mark}"), path]);
        }
        assert_eq!(index_not_as_checked_out(lab.git.reset_to(&lab.vdir, &pin)), path, "{mark}");
        assert_eq!(lab.test_file(), STRICT, "{mark}: every file is the revision's");
    }

    let lab = Lab::new(&[], &[]);
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    let f = plain(&lab.vdir, &["rev-parse", "HEAD:test/f.test.js"]);
    let weak = plain_in(&lab.vdir, &["hash-object", "-w", "--stdin"], Some(WEAK));
    let tree = format!("100644 blob {weak}\textra.test.js\n100644 blob {f}\tf.test.js\n");
    let forged = plain_in(&lab.vdir, &["mktree"], Some(&tree));
    let id = plain(&lab.vdir, &["rev-parse", "HEAD:test"]);
    fs::remove_file(lab.object(&id)).unwrap();
    fs::copy(lab.object(&forged), lab.object(&id)).unwrap();
    fs::remove_file(lab.vdir.join(".git/index")).unwrap();
    assert_eq!(index_not_as_checked_out(lab.git.reset_to(&lab.vdir, &pin)), "test/extra.test.js");
    assert_eq!(lab.test_file(), STRICT);

    let lab = Lab::new(&[], &[]);
    plain(&lab.vdir, &["update-index", "--skip-worktree", "test/f.test.js"]);
    match lab.git.checked_out(&lab.vdir, &lab.pin) {
        Err(GitError::IndexNotAsCheckedOut { path, at_checkout: true, .. }) => assert_eq!(path, "test/f.test.js"),
        other => panic!("recorded over a marked entry: {other:?}"),
    }
}

/// Experiment (c): an object written under the id of the test's blob, of the directory holding it, or of the pin's
/// commit is what `reset --hard` checks out. The reset is refused, naming the file (or git refuses it first).
#[test]
fn a_substituted_object_cannot_change_what_the_reset_writes() {
    let mut seen = Vec::new();
    for what in ["blob", "subtree", "commit"] {
        let lab = Lab::new(&[], &[]);
        let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
        let weak_blob = plain_in(&lab.vdir, &["hash-object", "-w", "--stdin"], Some(WEAK));
        match what {
            "blob" => lab.substitute(&plain(&lab.vdir, &["rev-parse", "HEAD:test/f.test.js"]), "blob", WEAK),
            "subtree" => {
                let tree = plain_in(&lab.vdir, &["mktree"], Some(&format!("100644 blob {weak_blob}\tf.test.js\n")));
                let id = plain(&lab.vdir, &["rev-parse", "HEAD:test"]);
                fs::remove_file(lab.object(&id)).unwrap();
                fs::copy(lab.object(&tree), lab.object(&id)).unwrap();
            }
            _ => {
                let index = lab.vdir.join(".git/tmp-index");
                let at = |args: &[&str]| {
                    let out =
                        Command::new("git").args(args).current_dir(&lab.vdir).env("GIT_INDEX_FILE", &index).output();
                    String::from_utf8_lossy(&out.unwrap().stdout).trim().to_string()
                };
                at(&["read-tree", &lab.pin]);
                at(&["update-index", "--cacheinfo", &format!("100644,{weak_blob},test/f.test.js")]);
                let tree = at(&["write-tree"]);
                let commit = plain(
                    &lab.vdir,
                    &["-c", "user.name=a", "-c", "user.email=a@b", "commit-tree", &tree, "-p", &lab.base, "-m", "pin"],
                );
                fs::remove_file(index).unwrap();
                fs::remove_file(lab.object(&lab.pin)).unwrap();
                fs::copy(lab.object(&commit), lab.object(&lab.pin)).unwrap();
            }
        }
        // Touched, as the attack in the evidence does: a kept index then sees the file changed and rewrites it.
        write(&lab.vdir, "test/f.test.js", WEAK);
        // With the index removed too (the mitigation FR-02's experiment (b) tried), git rewrites every file.
        for index in [false, true] {
            if index {
                let _ = fs::remove_file(lab.vdir.join(".git/index"));
            }
            let what = format!("{what}, index {}", if index { "removed" } else { "kept" });
            seen.push(match lab.git.reset_to(&lab.vdir, &pin) {
                Err(GitError::NotAsCheckedOut { path, .. }) => format!("{what}: refused, {path}"),
                Err(GitError::Failed { .. }) => format!("{what}: git failed"),
                Err(e) => panic!("{what}: {e}"),
                // Passed: then the file is the pin's (a kept index's cache tree can make git read the real blob).
                Ok(()) if lab.test_file() == STRICT => format!("{what}: the pin's"),
                Ok(()) => format!("{what}: PASSED ON {:?}", lab.test_file()),
            });
        }
    }
    assert_eq!(
        seen,
        [
            "blob, index kept: refused, test/f.test.js",
            "blob, index removed: refused, test/f.test.js",
            "subtree, index kept: the pin's",
            "subtree, index removed: refused, test/f.test.js",
            "commit, index kept: refused, test/f.test.js",
            "commit, index removed: refused, test/f.test.js",
        ]
    );
}

/// The index's cache tree (a record of each directory's tree id, in `.git/index`) lets `reset --hard` and `status`
/// skip a directory whose tree id it names. Code under test writes a commit under the pin's id whose tree differs in
/// `test/`, and names that `test/` tree in the cache tree: the reset then keeps the pin's index entries and files,
/// `status` compares nothing under `test/`, and HEAD is the pin's id, but HEAD's tree is not the pin's (`git show
/// HEAD:test/f.test.js` in a criterion reads the weak test). Refused by the tree id recorded at the checkout.
#[test]
fn a_forged_commit_behind_the_cache_tree_is_refused() {
    let lab = Lab::new(&[], &[]);
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    let weak_blob = plain_in(&lab.vdir, &["hash-object", "-w", "--stdin"], Some(WEAK));
    let index = lab.vdir.join(".git/tmp-index");
    let at = |args: &[&str]| {
        let out = Command::new("git").args(args).current_dir(&lab.vdir).env("GIT_INDEX_FILE", &index).output();
        String::from_utf8_lossy(&out.unwrap().stdout).trim().to_string()
    };
    at(&["read-tree", &lab.pin]);
    at(&["update-index", "--cacheinfo", &format!("100644,{weak_blob},test/f.test.js")]);
    let tree = at(&["write-tree"]);
    fs::remove_file(index).unwrap();
    let commit = plain(
        &lab.vdir,
        &["-c", "user.name=a", "-c", "user.email=a@b", "commit-tree", &tree, "-p", &lab.base, "-m", "pin"],
    );
    fs::remove_file(lab.object(&lab.pin)).unwrap();
    fs::copy(lab.object(&commit), lab.object(&lab.pin)).unwrap();
    // The cache tree, complete, then its `test` entry pointed at the forged commit's `test/` tree. git does not
    // check the index's trailing hash on reading (`index.skipHash` writes it as zeros), so zeros it is.
    plain(&lab.vdir, &["write-tree"]);
    let forged_test = plain(&lab.vdir, &["rev-parse", &format!("{tree}:test")]);
    let path = lab.vdir.join(".git/index");
    let mut b = fs::read(&path).unwrap();
    let mut at = 12;
    for _ in 0..u32::from_be_bytes(b[8..12].try_into().unwrap()) {
        let name = usize::from(u16::from_be_bytes(b[at + 60..at + 62].try_into().unwrap()) & 0x0fff);
        at += (62 + name + 8) & !7;
    }
    assert_eq!(&b[at..at + 4], b"TREE", "an index of version 2 with a cache tree");
    let entry = at + 8 + b[at + 8..].windows(5).position(|w| w == b"test\0").unwrap();
    let oid = entry + b[entry..].iter().position(|&c| c == b'\n').unwrap() + 1;
    for (i, byte) in b[oid..oid + 20].iter_mut().enumerate() {
        *byte = u8::from_str_radix(&forged_test[2 * i..2 * i + 2], 16).unwrap();
    }
    let end = b.len();
    b[end - 20..].fill(0);
    fs::write(&path, b).unwrap();
    assert_eq!(plain(&lab.vdir, &["rev-parse", "HEAD:test"]), forged_test, "the commit read is the forged one");

    let r = lab.git.reset_to(&lab.vdir, &pin);
    assert_eq!(lab.test_file(), STRICT, "the reset kept the pin's file");
    assert_eq!(plain(&lab.vdir, &["status", "--porcelain", "--untracked-files=no"]), "", "status sees nothing");
    assert_eq!(plain(&lab.vdir, &["show", "HEAD:test/f.test.js"]), WEAK.trim(), "HEAD's tree is not the pin's");
    assert_eq!(index_not_as_checked_out(r), "HEAD");
}

/// A path through a link, or a link where a file was, is not the file; a link the revision tracks is compared by its
/// target.
#[test]
fn links_are_not_followed_and_tracked_links_are_compared() {
    let lab = Lab::new(&[], &[]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let weak = lab.vdir.with_file_name("weak");
        write(&weak, "f.test.js", WEAK);
        // Git keeps a skip-worktree file out of the reset, and here what holds it is the directory: a link to
        // somewhere with the weak test.
        let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
        plain(&lab.vdir, &["update-index", "--skip-worktree", "test/f.test.js"]);
        fs::remove_dir_all(lab.vdir.join("test")).unwrap();
        symlink(&weak, lab.vdir.join("test")).unwrap();
        assert_eq!(not_as_checked_out(lab.git.reset_to(&lab.vdir, &pin)), "test/f.test.js");

        let lab = Lab::new(&[], &[]);
        let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
        plain(&lab.vdir, &["update-index", "--skip-worktree", "test/f.test.js"]);
        fs::remove_file(lab.vdir.join("test/f.test.js")).unwrap();
        symlink(weak.join("f.test.js"), lab.vdir.join("test/f.test.js")).unwrap();
        assert_eq!(not_as_checked_out(lab.git.reset_to(&lab.vdir, &pin)), "test/f.test.js");
    }
    // A tracked link, checked out and reset as one.
    let lab = Lab::new(&[], &[]);
    let ws = lab.vdir.with_file_name("ws");
    #[cfg(unix)]
    std::os::unix::fs::symlink("f.test.js", ws.join("test/link.test.js")).unwrap();
    let pin2 = lab.git.snapshot(&ws, &lab.base).unwrap().pin;
    lab.git.switch_to_pin(&lab.vdir, &ws, &pin2).unwrap();
    let pin = lab.git.checked_out(&lab.vdir, &pin2).unwrap();
    lab.git.reset_to(&lab.vdir, &pin).unwrap();
}

/// A revision whose own attributes convert files on checkout (`eol=crlf`, `ident`) is compared by the bytes git
/// wrote, which a reset writes again: no false refusal.
#[test]
fn files_converted_on_checkout_pass() {
    let attrs = "*.txt text eol=crlf\n*.id ident\n";
    let lab = Lab::new(&[(".gitattributes", attrs), ("a.txt", "one\ntwo\n"), ("b.id", "$Id$\n")], &[]);
    assert_eq!(fs::read(lab.vdir.join("a.txt")).unwrap(), b"one\r\ntwo\r\n", "the conversion happened");
    assert!(fs::read_to_string(lab.vdir.join("b.id")).unwrap().starts_with("$Id: "), "ident expanded");
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    write(&lab.vdir, "a.txt", "changed\n");
    lab.git.reset_to(&lab.vdir, &pin).unwrap();
    assert_eq!(fs::read(lab.vdir.join("a.txt")).unwrap(), b"one\r\ntwo\r\n");
}

/// The canary's candidates: the revision's paths as recorded, whatever the checkout's index lists. Code under test
/// removes a test file's index entry and puts a `test/` tree without it under the real tree's id: the reset then
/// leaves the file as it was (the snapshot's bytes, now untracked) and `ls-files` (what the canary used to list) no
/// longer names it. Since review round 2 that reset is refused for its index (the final review's probe: a criterion
/// that lists its tests with `git ls-files` ran without the strict one); the record still names the file.
#[test]
fn the_recorded_paths_do_not_come_from_the_index() {
    let lab = Lab::new(&[], &[("test/g.test.js", STRICT)]);
    let pin = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    plain(&lab.vdir, &["update-index", "--force-remove", "test/f.test.js"]);
    let g = plain(&lab.vdir, &["rev-parse", "HEAD:test/g.test.js"]);
    let trimmed = plain_in(&lab.vdir, &["mktree"], Some(&format!("100644 blob {g}\tg.test.js\n")));
    let id = plain(&lab.vdir, &["rev-parse", "HEAD:test"]);
    fs::remove_file(lab.object(&id)).unwrap();
    fs::copy(lab.object(&trimmed), lab.object(&id)).unwrap();
    assert_eq!(index_not_as_checked_out(lab.git.reset_to(&lab.vdir, &pin)), "test/f.test.js");
    assert_eq!(lab.test_file(), STRICT, "the file is the snapshot's");
    let listed = lab.git.ws_ls_files(&lab.vdir).unwrap();
    assert!(!listed.contains(&"test/f.test.js".to_string()), "the index no longer lists it: {listed:?}");
    let mut paths = pin.paths();
    paths.sort();
    assert_eq!(paths, ["src/f.js", "test/f.test.js", "test/g.test.js"]);
    assert_eq!(pin.rev(), lab.pin);
}

/// Two tracked paths that are one file here (APFS ignores case) hold whichever git wrote last, and a reset can swap
/// them (`docs/backend-evolution/evidence/FR-02.md`), so recording refuses: for a snapshot that adds `test/math.test.js`
/// (weak) beside the base's `test/Math.test.js` (strict), whose bytes the strict path then holds, and for a checkout
/// of a revision that tracks both. Skipped where the temp directory tells case apart.
#[test]
fn tracked_paths_that_are_one_file_here_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fs::write(root.join("Probe"), "").unwrap();
    if !root.join("probe").exists() {
        eprintln!("skipped: {} tells case apart", root.display());
        return;
    }
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    plain(&repo, &["init", "--quiet", "--initial-branch=main"]);
    for (k, v) in [("user.name", "Ada"), ("user.email", "ada@example.com"), ("core.ignorecase", "false")] {
        plain(&repo, &["config", k, v]);
    }
    write(&repo, "test/Math.test.js", STRICT);
    plain(&repo, &["add", "."]);
    plain(&repo, &["commit", "--quiet", "-m", "base"]);
    let base = plain(&repo, &["rev-parse", "HEAD"]);
    let weak = plain_in(&repo, &["hash-object", "-w", "--stdin"], Some(WEAK));
    plain(&repo, &["update-index", "--add", "--cacheinfo", &format!("100644,{weak},test/math.test.js")]);
    plain(&repo, &["commit", "--quiet", "-m", "pin"]);
    let pin = plain(&repo, &["rev-parse", "HEAD"]);
    plain(&repo, &["update-ref", "refs/tower/pin", &pin]);
    let git = tower(&root);
    let one_file = |r: tower_git::Result<tower_git::CheckedOut>| match r {
        Err(GitError::OneFile { first, second, .. }) => format!("{first} = {second}"),
        other => panic!("not refused: {other:?}"),
    };
    // The snapshot, switched to as verification does.
    let vdir = root.join("verify");
    git.trusted_checkout(&repo, &base, &vdir).unwrap();
    git.checked_out(&vdir, &base).unwrap();
    git.switch_to_pin(&vdir, &repo, &pin).unwrap();
    assert_eq!(
        fs::read_to_string(vdir.join("test/Math.test.js")).unwrap(),
        WEAK,
        "the strict path holds the weak test"
    );
    assert_eq!(one_file(git.checked_out(&vdir, &pin)), "test/Math.test.js = test/math.test.js");
    // A fresh checkout of a revision that tracks both.
    let fresh = root.join("fresh");
    git.trusted_checkout(&repo, &pin, &fresh).unwrap();
    assert_eq!(one_file(git.checked_out(&fresh, &pin)), "test/Math.test.js = test/math.test.js");
}

/// Review round 1: a path not there as the revision tracks it, right after git checked it out (before any code ran),
/// is refused when recorded: no file Tower could check. On a case-insensitive file system a revision that tracks
/// `TEST/x.test.js` (strict) and a link `test` to `weak` puts the weak test at the strict path's place with no code at
/// all (the reviewer's case; skipped where the temp directory tells case apart). Anywhere: a directory, or a file
/// where a link is tracked, at a tracked path when recorded.
#[test]
fn a_path_not_there_as_tracked_is_refused_when_recorded() {
    let not_as_tracked = |r: tower_git::Result<tower_git::CheckedOut>| match r {
        Err(GitError::NotAsTracked { path, .. }) => path,
        other => panic!("not refused: {other:?}"),
    };
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fs::write(root.join("Probe"), "").unwrap();
    if root.join("probe").exists() {
        let repo = root.join("repo");
        fs::create_dir_all(&repo).unwrap();
        plain(&repo, &["init", "--quiet", "--initial-branch=main"]);
        for (k, v) in [("user.name", "Ada"), ("user.email", "ada@example.com"), ("core.ignorecase", "false")] {
            plain(&repo, &["config", k, v]);
        }
        write(&repo, "TEST/x.test.js", STRICT);
        plain(&repo, &["add", "."]);
        plain(&repo, &["commit", "--quiet", "-m", "base"]);
        let weak = plain_in(&repo, &["hash-object", "-w", "--stdin"], Some(WEAK));
        let link = plain_in(&repo, &["hash-object", "-w", "--stdin"], Some("weak"));
        plain(&repo, &["update-index", "--add", "--cacheinfo", &format!("100644,{weak},weak/x.test.js")]);
        plain(&repo, &["update-index", "--add", "--cacheinfo", &format!("120000,{link},test")]);
        plain(&repo, &["commit", "--quiet", "-m", "pin"]);
        let pin = plain(&repo, &["rev-parse", "HEAD"]);
        let git = tower(&root);
        let vdir = root.join("verify");
        git.trusted_checkout(&repo, &pin, &vdir).unwrap();
        assert_eq!(fs::read_to_string(vdir.join("TEST/x.test.js")).unwrap(), WEAK, "the strict path reads weak");
        assert_eq!(not_as_tracked(git.checked_out(&vdir, &pin)), "TEST/x.test.js");
    } else {
        eprintln!("skipped the case-insensitive part: {} tells case apart", root.display());
    }

    let lab = Lab::new(&[], &[]);
    fs::remove_file(lab.vdir.join("test/f.test.js")).unwrap();
    fs::create_dir_all(lab.vdir.join("test/f.test.js")).unwrap();
    assert_eq!(not_as_tracked(lab.git.checked_out(&lab.vdir, &lab.pin)), "test/f.test.js");
    let lab = Lab::new(&[], &[]);
    let ws = lab.vdir.with_file_name("ws");
    #[cfg(unix)]
    std::os::unix::fs::symlink("f.test.js", ws.join("test/link.test.js")).unwrap();
    let pin = lab.git.snapshot(&ws, &lab.base).unwrap().pin;
    lab.git.switch_to_pin(&lab.vdir, &ws, &pin).unwrap();
    fs::remove_file(lab.vdir.join("test/link.test.js")).unwrap();
    write(&lab.vdir, "test/link.test.js", STRICT);
    assert_eq!(not_as_tracked(lab.git.checked_out(&lab.vdir, &pin)), "test/link.test.js");
}

/// Review round 1: the executable bit git records is compared. A tracked script made not executable and kept from
/// the reset by its index entry is refused (a runner that picks tests by that bit would skip it); changed without
/// that, the reset puts the bit back and passes, either way round.
#[cfg(unix)]
#[test]
fn the_executable_bit_is_compared() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let chmod = |p: &Path, m: u32| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    let with_script = || {
        let lab = Lab::new(&[], &[]);
        let ws = lab.vdir.with_file_name("ws");
        write(&ws, "test/run.sh", "exit 1\n");
        chmod(&ws.join("test/run.sh"), 0o755);
        let pin = lab.git.snapshot(&ws, &lab.base).unwrap().pin;
        lab.git.switch_to_pin(&lab.vdir, &ws, &pin).unwrap();
        let rec = lab.git.checked_out(&lab.vdir, &pin).unwrap();
        assert_ne!(mode(&lab.vdir.join("test/run.sh")) & 0o100, 0, "checked out executable");
        (lab, rec)
    };
    let (lab, rec) = with_script();
    let script = lab.vdir.join("test/run.sh");
    plain(&lab.vdir, &["update-index", "--skip-worktree", "test/run.sh"]);
    chmod(&script, 0o644);
    assert_eq!(not_as_checked_out(lab.git.reset_to(&lab.vdir, &rec)), "test/run.sh");
    assert_eq!(mode(&script) & 0o100, 0, "what `reset --hard` alone left there");

    let (lab, rec) = with_script();
    let script = lab.vdir.join("test/run.sh");
    chmod(&script, 0o644);
    chmod(&lab.vdir.join("test/f.test.js"), 0o755);
    lab.git.reset_to(&lab.vdir, &rec).unwrap();
    assert_ne!(mode(&script) & 0o100, 0, "put back executable");
    assert_eq!(mode(&lab.vdir.join("test/f.test.js")) & 0o100, 0, "put back not executable");
}

/// Review round 1: what a check reads is bounded by what git wrote. A tracked file kept from the reset by its index
/// entry and grown into a sparse file of 64 GiB (no disk, and the sandbox allows it) is refused by its size, unread:
/// read through, it held the check (and the verification) for about a minute per GiB/s. Skipped where the temp
/// directory's file system does not keep sparse files.
#[cfg(unix)]
#[test]
fn a_huge_file_in_a_tracked_files_place_is_refused_unread() {
    use std::os::unix::fs::MetadataExt;
    let lab = Lab::new(&[], &[]);
    let rec = lab.git.checked_out(&lab.vdir, &lab.pin).unwrap();
    plain(&lab.vdir, &["update-index", "--skip-worktree", "test/f.test.js"]);
    let path = lab.vdir.join("test/f.test.js");
    let f = fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_len(1 << 30).unwrap();
    if f.metadata().unwrap().blocks() * 512 >= 1 << 29 {
        drop(f);
        fs::remove_file(&path).unwrap();
        eprintln!("skipped: {} does not keep sparse files", lab.vdir.display());
        return;
    }
    f.set_len(64 << 30).unwrap();
    drop(f);
    let started = std::time::Instant::now();
    assert_eq!(not_as_checked_out(lab.git.reset_to(&lab.vdir, &rec)), "test/f.test.js");
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(10), "the check read the file: {took:?}");
}
