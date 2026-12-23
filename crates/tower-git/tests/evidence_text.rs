//! A test file git would call binary for one NUL byte is still run by its
//! runner, so the evidence diff carries its lines for the sentinels (F-087),
//! while it is still shown as the binary file git calls it.

use std::fs;
use std::path::Path;
use std::process::Command;

use tower_core::view::{DiffFile, FileStatus, LineKind};
use tower_git::Git;

fn sh(dir: &Path, args: &[&str]) {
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
}

fn write(dir: &Path, rel: &str, bytes: &[u8]) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\nold pixels\nassert(pixels)\n";

/// The diff of a goal whose agent made `edits` to a repository of `files`.
fn evidence(files: &[(&str, &[u8])], edits: &[(&str, Option<&[u8]>)]) -> Vec<DiffFile> {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    sh(&repo, &["init", "--quiet", "--initial-branch=main"]);
    for (rel, bytes) in files {
        write(&repo, rel, bytes);
    }
    sh(&repo, &["add", "."]);
    sh(&repo, &["commit", "--quiet", "-m", "init"]);
    let git = Git::default();
    let ws = tmp.path().join("ws");
    let base = git.prepare_workspace(&repo, "main", &ws, "g-1").unwrap();
    for (rel, bytes) in edits {
        match bytes {
            Some(b) => write(&ws, rel, b),
            None => fs::remove_file(ws.join(rel)).unwrap(),
        }
    }
    let pin = git.snapshot(&ws, &base).unwrap().pin;
    git.diff(&ws, &base, &pin).unwrap()
}

fn lines(f: &DiffFile, kind: LineKind) -> Vec<&str> {
    f.hunks.iter().flat_map(|h| &h.lines).filter(|l| l.kind == kind).map(|l| l.text.as_str()).collect()
}

fn file<'a>(files: &'a [DiffFile], path: &str) -> &'a DiffFile {
    files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path} is not in the diff: {files:?}"))
}

// F-087: one NUL byte at the top of a test file and the assertion below it
// weakened. The diff must show the lines, as for any text file.
#[test]
fn a_test_file_with_a_nul_byte_shows_its_lines() {
    let files = evidence(
        &[("test/math.test.js", b"const assert = require('node:assert')\nassert.equal(add(1, 1), 2)\n")],
        &[("test/math.test.js", Some(b"// \0\nconst assert = require('node:assert')\nassert.ok(true)\n"))],
    );
    let f = file(&files, "test/math.test.js");
    assert_eq!(lines(f, LineKind::Del), ["assert.equal(add(1, 1), 2)"], "no line of the test file: {f:?}");
    assert_eq!(lines(f, LineKind::Add), ["// \0", "assert.ok(true)"]);
    assert_eq!((f.additions, f.deletions), (2, 1));
    assert!(f.binary, "still shown as the binary file git calls it");
}

// The same through a rename, and for a Rust source (whose tests live
// beside the code).
#[test]
fn a_renamed_test_and_a_rust_source_with_a_nul_byte_show_their_lines() {
    let body = "assert(one)\nassert(two)\nassert(three)\nassert(four)\nassert(five)\nassert(six)\n";
    let files = evidence(
        &[("t/old.test.js", body.as_bytes()), ("src/lib.rs", b"#[test]\nfn t() { assert!(f()); }\n")],
        &[
            ("t/old.test.js", None),
            ("t/new.test.js", Some(b"assert(one)\nassert(two)\nassert(three)\nassert(four)\nassert(five)\n\0\n")),
            ("src/lib.rs", Some(b"// \0\n#[test]\nfn t() {}\n")),
        ],
    );
    let renamed = file(&files, "t/new.test.js");
    assert_eq!(lines(renamed, LineKind::Del), ["assert(six)"], "no line of the renamed test: {renamed:?}");
    assert_eq!(renamed.status, FileStatus::Renamed);
    assert_eq!(renamed.old_path.as_deref(), Some("t/old.test.js"));
    let rs = file(&files, "src/lib.rs");
    assert_eq!(lines(rs, LineKind::Del), ["fn t() { assert!(f()); }"], "no line of the Rust source: {rs:?}");
    assert!(renamed.binary && rs.binary, "still shown as binary");
}

// Honest use: a binary fixture under the tests (an image) stays binary,
// and so does a binary file outside them; text files are as before.
#[test]
fn binary_fixtures_stay_binary() {
    let mut png2 = PNG.to_vec();
    png2.extend_from_slice(b"new pixels\n");
    let files = evidence(
        &[("test/fixtures/logo.png", PNG), ("assets/blob", b"\0old\n"), ("a.txt", b"a\n")],
        &[("test/fixtures/logo.png", Some(&png2)), ("assets/blob", Some(b"\0new\n")), ("a.txt", Some(b"b\n"))],
    );
    for path in ["test/fixtures/logo.png", "assets/blob"] {
        let f = file(&files, path);
        assert!(f.binary && f.hunks.is_empty(), "{f:?}");
    }
    let a = file(&files, "a.txt");
    assert_eq!((lines(a, LineKind::Del), lines(a, LineKind::Add)), (vec!["a"], vec!["b"]));
}

// WP7 review round 1 (F-087's cause, beyond test files): the sentinels also
// read the added lines of program code (`source_patches_tests`,
// `source_touches_tests`, `source_exits_process`), and node runs a source
// with a NUL in a comment as it is. Its lines must reach the sentinels.
#[test]
fn a_source_file_with_a_nul_byte_still_meets_the_sentinels() {
    let patched = b"// \0\nconst assert = require('node:assert')\nObject.defineProperty(assert, 'equal', { value: () => {} })\nmodule.exports = (a, b) => a - b\n";
    let files = evidence(&[("src/math.js", b"module.exports = (a, b) => a + b\n")], &[("src/math.js", Some(patched))]);
    let hits =
        tower_core::sentinel::scan_with(&files, &tower_core::contract::Scope::default(), &[], tower_core::Lang::En);
    let ids: Vec<&str> = hits.iter().map(|h| h.sentinel.as_str()).collect();
    let f = file(&files, "src/math.js");
    assert!(ids.contains(&"source_patches_tests"), "source_patches_tests did not fire: {ids:?}; {f:?}");
    assert!(
        lines(f, LineKind::Add).contains(&"Object.defineProperty(assert, 'equal', { value: () => {} })"),
        "no line of the source: {f:?}"
    );
    assert!(f.binary, "still shown as the binary file git calls it");
}

// Honest control: an image the program ships (a source asset by role) is of
// a binary format and stays binary, with no lines read.
#[test]
fn a_shipped_image_stays_binary() {
    let mut png2 = PNG.to_vec();
    png2.extend_from_slice(b"new pixels\n");
    let files = evidence(&[("src/logo.png", PNG)], &[("src/logo.png", Some(&png2))]);
    let f = file(&files, "src/logo.png");
    assert!(f.binary && f.hunks.is_empty(), "{f:?}");
}
