//! What Tower seals is the tree verification ran (F-088). A unit test
//! module (not `tests/`): it uses `ToSeal`, which an older Tower lacks, and
//! must not keep the crate's integration tests from compiling there.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::{Git, GitError, ToSeal};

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

struct Goal {
    _tmp: tempfile::TempDir,
    repo: std::path::PathBuf,
    ws: std::path::PathBuf,
    vdir: std::path::PathBuf,
    base: String,
    git: Git,
}

fn goal(files: &[(&str, &[u8])]) -> Goal {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    sh(&repo, &["init", "--quiet", "--initial-branch=main"]);
    sh(&repo, &["config", "user.name", "Ada"]);
    sh(&repo, &["config", "user.email", "ada@example.com"]);
    for (path, bytes) in files {
        let p = repo.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
    sh(&repo, &["add", "."]);
    sh(&repo, &["commit", "--quiet", "-m", "init"]);
    let git = Git::default();
    let ws = tmp.path().join("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    let vdir = tmp.path().join("verify");
    Goal { repo, ws, vdir, base, git, _tmp: tmp }
}

// Sealing with the tree the verifier's checkout reported: that tree is
// sealed; with any other, nothing is written to your repository.
#[test]
fn only_the_tree_verification_ran_is_sealed() {
    let g = goal(&[("a.txt", b"a\n")]);
    fs::write(g.ws.join("a.txt"), "verified\n").unwrap();
    let pin = g.git.snapshot(&g.ws, &g.base).unwrap().pin;
    g.git.trusted_checkout(&g.repo, &g.base, &g.vdir).unwrap();
    let ran = g.git.switch_to_pin(&g.vdir, &g.ws, &pin).unwrap();
    assert_eq!(ran, sh(&g.ws, &["rev-parse", &format!("{pin}^{{tree}}")]), "the checkout reports the pin's tree");

    let base_tree = sh(&g.repo, &["rev-parse", "main^{tree}"]);
    let other = ToSeal { pin: &pin, verified_tree: Some(&base_tree) };
    let refused = g.git.seal_snapshot(&g.repo, &g.ws, &g.base, other, "tower/g-1", "g-1");
    assert!(matches!(&refused, Err(GitError::NotVerified { verified, .. }) if *verified == base_tree), "{refused:?}");
    assert!(sh(&g.repo, &["branch", "--list", "tower/*"]).is_empty(), "a refused seal wrote a branch");

    let snap = ToSeal { pin: &pin, verified_tree: Some(&ran) };
    let (branch, commit) = g.git.seal_snapshot(&g.repo, &g.ws, &g.base, snap, "tower/g-1", "g-1").unwrap();
    assert_eq!(branch, "tower/g-1");
    assert_eq!(sh(&g.repo, &["rev-parse", &format!("{commit}^{{tree}}")]), ran);
    assert_eq!(sh(&g.repo, &["show", &format!("{commit}:a.txt")]), "verified");

    // An update of the sealed branch is held to the same rule.
    fs::write(g.ws.join("a.txt"), "fixed\n").unwrap();
    let pin2 = g.git.snapshot(&g.ws, &g.base).unwrap().pin;
    let stale = ToSeal { pin: &pin2, verified_tree: Some(&ran) };
    let refused = g.git.seal_update_snapshot(&g.repo, &g.ws, &commit, stale, "tower/g-1", "fix");
    assert!(matches!(refused, Err(GitError::NotVerified { .. })), "{refused:?}");
    assert_eq!(sh(&g.repo, &["rev-parse", "tower/g-1"]), commit, "a refused update moved the branch");
    let ran2 = g.git.switch_to_pin(&g.vdir, &g.ws, &pin2).unwrap();
    let fresh = ToSeal { pin: &pin2, verified_tree: Some(&ran2) };
    let moved = g.git.seal_update_snapshot(&g.repo, &g.ws, &commit, fresh, "tower/g-1", "fix").unwrap();
    assert_eq!(sh(&g.repo, &["rev-parse", "tower/g-1"]), moved);
}

// Rows from before the tree was recorded seal as they always did.
#[test]
fn a_seal_with_no_recorded_tree_behaves_as_before() {
    let g = goal(&[("a.txt", b"a\n")]);
    fs::write(g.ws.join("a.txt"), "b\n").unwrap();
    let pin = g.git.snapshot(&g.ws, &g.base).unwrap().pin;
    let old = ToSeal { pin: &pin, verified_tree: None };
    let (_, commit) = g.git.seal_snapshot(&g.repo, &g.ws, &g.base, old, "tower/g-1", "g-1").unwrap();
    assert_eq!(sh(&g.repo, &["show", &format!("{commit}:a.txt")]), "b");
}
