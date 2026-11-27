//! WP9 (F-032): a goal's workspace is prepared whole or not at all, and
//! what a preparation Tower did not finish left behind never stops the goal
//! from being prepared again; a workspace that holds an agent's work is
//! never removed for it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tower_git::Git;

fn sh(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.com")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.com")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn user_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo");
    fs::create_dir(&repo).unwrap();
    sh(&repo, &["init", "--quiet", "--initial-branch=main"]);
    fs::write(repo.join("a.txt"), "one\n").unwrap();
    fs::write(repo.join("b.txt"), "two\n").unwrap();
    sh(&repo, &["add", "."]);
    sh(&repo, &["commit", "--quiet", "-m", "init"]);
    repo
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn a_prepared_workspace_names_its_own_path_and_leaves_nothing_beside_it() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = user_repo(tmp.path());
    let work = tmp.path().join("work");
    let ws = work.join("G-0001");
    let git = Git::default();
    let base = git.prepare_workspace(&repo, "main", &ws, "G-0001").unwrap();

    assert_eq!(names(&work), ["G-0001"], "the preparation left something beside the workspace");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD"]), base);
    assert_eq!(sh(&ws, &["rev-parse", "--abbrev-ref", "HEAD"]), "tower/G-0001");
    assert_eq!(fs::read_to_string(ws.join("a.txt")).unwrap(), "one\n");
    // Built elsewhere, it still points its hooks at its own empty directory.
    let hooks = PathBuf::from(sh(&ws, &["config", "core.hooksPath"]));
    assert_eq!(hooks, ws.join(".git").join("tower-empty-hooks"));
    assert!(hooks.is_dir());
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "", "the moved workspace is not clean");
    git.snapshot(&ws, &base).expect("the moved workspace snapshots");
}

#[test]
fn a_failed_preparation_leaves_neither_the_workspace_nor_its_build() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = user_repo(tmp.path());
    let blob = sh(&repo, &["rev-parse", "main:b.txt"]);
    let object = repo.join(".git/objects").join(&blob[..2]).join(&blob[2..]);
    let aside = tmp.path().join("aside");
    fs::rename(&object, &aside).unwrap();
    let work = tmp.path().join("work");
    let ws = work.join("G-0001");
    let git = Git::default();

    assert!(git.prepare_workspace(&repo, "main", &ws, "G-0001").is_err());
    assert_eq!(names(&work), [""; 0], "a failed preparation left something in {}", work.display());

    fs::rename(&aside, &object).unwrap();
    git.prepare_workspace(&repo, "main", &ws, "G-0001").expect("preparing again works");
}

#[test]
fn what_an_unfinished_preparation_left_is_cleared_by_the_next() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = user_repo(tmp.path());
    let work = tmp.path().join("work");
    // A preparation of an earlier Tower (another process) that was killed.
    let left = work.join(".G-0001.preparing-1-1");
    fs::create_dir_all(left.join(".git")).unwrap();
    fs::write(left.join("half"), "x").unwrap();
    // Another goal's, which this preparation leaves alone.
    let other = work.join(".G-0002.preparing-1-1");
    fs::create_dir_all(&other).unwrap();
    let ws = work.join("G-0001");
    Git::default().prepare_workspace(&repo, "main", &ws, "G-0001").unwrap();
    assert_eq!(names(&work), [".G-0002.preparing-1-1", "G-0001"]);
}

#[test]
fn an_unrecorded_workspace_without_towers_refs_is_cleared() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = user_repo(tmp.path());
    let git = Git::default();
    // Prepared whole, never recorded (Tower quit in between).
    let ws = tmp.path().join("work/G-0001");
    git.prepare_workspace(&repo, "main", &ws, "G-0001").unwrap();
    Git::clear_unrecorded_workspace(&ws).unwrap();
    assert!(!ws.exists());
    // Half-made by an older Tower.
    fs::create_dir_all(&ws).unwrap();
    sh(&ws, &["init", "--quiet"]);
    fs::write(ws.join("half"), "x").unwrap();
    Git::clear_unrecorded_workspace(&ws).unwrap();
    assert!(!ws.exists());
    // Nothing there at all.
    Git::clear_unrecorded_workspace(&ws).unwrap();
}

#[test]
fn a_workspace_holding_towers_refs_is_never_cleared() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = user_repo(tmp.path());
    let git = Git::default();
    let ws = tmp.path().join("work/G-0001");
    let base = git.prepare_workspace(&repo, "main", &ws, "G-0001").unwrap();
    fs::write(ws.join("agent-work.txt"), "mine\n").unwrap();
    git.keep(&ws, "refs/tower/runs/1", &base).unwrap();

    assert!(Git::clear_unrecorded_workspace(&ws).is_err(), "a loose ref of Tower's did not keep it");
    assert!(ws.join("agent-work.txt").is_file());
    // Packed, the ref still keeps it.
    sh(&ws, &["pack-refs", "--all"]);
    assert!(!ws.join(".git/refs/tower/runs/1").exists(), "the ref was not packed");
    assert!(Git::clear_unrecorded_workspace(&ws).is_err(), "a packed ref of Tower's did not keep it");
    assert!(ws.join("agent-work.txt").is_file());
}

#[test]
fn only_a_plain_directory_is_ever_cleared() {
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("keep.txt"), "x").unwrap();
    let work = tmp.path().join("work");
    fs::create_dir(&work).unwrap();
    let link = work.join("G-0001");
    std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
    assert!(Git::clear_unrecorded_workspace(&link).is_err());
    assert!(elsewhere.join("keep.txt").is_file());
    // Nor one whose `.git` is a link or a `gitdir:` file.
    let ws = work.join("G-0002");
    fs::create_dir(&ws).unwrap();
    fs::write(ws.join(".git"), "gitdir: ../../elsewhere\n").unwrap();
    assert!(Git::clear_unrecorded_workspace(&ws).is_err());
    assert!(ws.join(".git").is_file());
}

/// A workspace an older Tower left half-made (`git init` and a file), at `work/<id>`, and an empty folder of yours
/// outside it at `outside/<name>`.
fn half_made_with_outside(tmp: &Path, id: &str, name: &str) -> (PathBuf, PathBuf) {
    let ws = tmp.join("work").join(id);
    fs::create_dir_all(&ws).unwrap();
    sh(&ws, &["init", "--quiet"]);
    fs::write(ws.join("half"), "x").unwrap();
    let out = tmp.join("outside").join(name);
    fs::create_dir_all(&out).unwrap();
    (ws, out)
}

/// XWP-2 review: a link on the way to where Tower's refs are kept (`.git/refs/tower`, or `.git/logs` above
/// `logs/refs/tower`), to an empty folder of yours, is not followed to list that folder. It counts as holding Tower's
/// refs, as a `.git` that is not a plain directory does: the workspace is not cleared, and nothing outside changes.
#[test]
fn a_link_on_the_way_to_towers_refs_is_not_followed_and_keeps_the_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let tmp = tmp.path().canonicalize().unwrap();
    // The last step: `.git/refs/tower` itself.
    let (ws, out) = half_made_with_outside(&tmp, "G-0001", "refs");
    std::os::unix::fs::symlink(&out, ws.join(".git/refs/tower")).unwrap();
    assert!(Git::clear_unrecorded_workspace(&ws).is_err(), "cleared after listing a folder outside through a link");
    assert!(ws.join("half").is_file(), "the workspace was left as it was");
    assert_eq!(fs::read_link(ws.join(".git/refs/tower")).unwrap(), out);
    assert!(fs::symlink_metadata(&out).unwrap().is_dir() && names(&out).is_empty(), "the folder outside is as it was");
    // A step before it: `.git/logs`.
    let (ws, out) = half_made_with_outside(&tmp, "G-0002", "logs");
    let _ = fs::remove_dir_all(ws.join(".git/logs"));
    std::os::unix::fs::symlink(&out, ws.join(".git/logs")).unwrap();
    assert!(
        Git::clear_unrecorded_workspace(&ws).is_err(),
        "cleared after looking into a folder outside through a link"
    );
    assert!(ws.join("half").is_file());
    assert!(fs::symlink_metadata(&out).unwrap().is_dir() && names(&out).is_empty());
}

/// XWP-2 review: `.git/packed-refs` as a hard link to a file of yours outside the workspace. A path rule cannot tell
/// a hard link from the file it links, so `O_NOFOLLOW` does not stop it: the file is not read; a `packed-refs` with
/// more than one link counts as holding Tower's refs, and the workspace is not cleared. The file is as it was.
#[test]
fn a_packed_refs_hard_linked_to_a_file_outside_is_not_read_and_keeps_the_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let tmp = tmp.path().canonicalize().unwrap();
    let (ws, out) = half_made_with_outside(&tmp, "G-0001", "files");
    let yours = out.join("notes.txt");
    let text =
        "# pack-refs with: peeled fully-peeled sorted \n0123456789012345678901234567890123456789 refs/heads/main\n";
    fs::write(&yours, text).unwrap();
    fs::hard_link(&yours, ws.join(".git/packed-refs")).unwrap();

    assert!(Git::clear_unrecorded_workspace(&ws).is_err(), "read a file outside the workspace through a hard link");
    assert!(ws.join("half").is_file(), "the workspace was left as it was");
    assert_eq!(fs::read_to_string(&yours).unwrap(), text);
    // Honest control: the same `packed-refs`, the workspace's own (one link), is read and the workspace cleared.
    let (own, _) = half_made_with_outside(&tmp, "G-0002", "unused");
    fs::write(own.join(".git/packed-refs"), text).unwrap();
    Git::clear_unrecorded_workspace(&own).expect("a packed-refs of its own without Tower's refs");
    assert!(!own.exists());
}

/// XWP-2 review: `.git/packed-refs` as a hard link to a FIFO of yours outside the workspace. It is never opened: an
/// open for reading, even a non-blocking one, lets a writer blocked on that FIFO through (here, a thread standing in
/// for your process). It counts as holding Tower's refs; the workspace is not cleared.
#[test]
fn a_fifo_hard_linked_at_packed_refs_is_never_opened() {
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    let tmp = tempfile::tempdir().unwrap();
    let tmp = tmp.path().canonicalize().unwrap();
    let (ws, out) = half_made_with_outside(&tmp, "G-0001", "fifos");
    let fifo = out.join("fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    fs::hard_link(&fifo, ws.join(".git/packed-refs")).unwrap();
    // Your process, waiting for a reader on its FIFO.
    let let_through = std::sync::Arc::new(AtomicBool::new(false));
    let writer = {
        let (fifo, let_through) = (fifo.clone(), let_through.clone());
        std::thread::spawn(move || {
            let opened = fs::OpenOptions::new().write(true).open(&fifo);
            let_through.store(opened.is_ok(), Ordering::SeqCst);
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!let_through.load(Ordering::SeqCst), "the writer is waiting for a reader");

    let cleared = Git::clear_unrecorded_workspace(&ws);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let opened_by_the_check = let_through.load(Ordering::SeqCst);
    // Let the writer go whatever happened, so the thread ends.
    let release = fs::OpenOptions::new().read(true).custom_flags(nix::libc::O_NONBLOCK).open(&fifo).unwrap();
    writer.join().unwrap();
    drop(release);

    assert!(!opened_by_the_check, "the check opened a FIFO outside the workspace through a hard link");
    assert!(cleared.is_err(), "a FIFO at packed-refs did not keep the workspace");
    assert!(ws.join("half").is_file());
    assert!(std::os::unix::fs::FileTypeExt::is_fifo(&fs::symlink_metadata(&fifo).unwrap().file_type()));
}
