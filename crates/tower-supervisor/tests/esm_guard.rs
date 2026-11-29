//! Tower's ES module assertion guard (`src/verify/bench/guard/assert_guard_esm.mjs`) run on its own, as the
//! verifier loads it: `NODE_OPTIONS=--import <guard>` and a transcript in `TOWER_GUARD_LOG` (backend evolution WP8,
//! F-066). Honest dependency layouts — a nested copy of an assertion library another package depends on, a package
//! subpath, the `import` and `require` entries of one package — are different modules, not one module replaced; an
//! entry point replaced at run time, in any of those copies, is still caught.
//!
//! Synthetic packages in a temporary directory; nothing is installed.

use std::path::{Path, PathBuf};
use std::process::Command;

fn guard() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/verify/bench/guard/assert_guard_esm.mjs")
}

/// The ES module guard needs `module.registerHooks` (Node 22.15+/24+).
fn node_has_hooks() -> bool {
    let ok = Command::new("node")
        .args(["-e", "process.exit(typeof require('node:module').registerHooks === 'function' ? 0 : 1)"])
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("skipped: needs Node with module.registerHooks");
    }
    ok
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

/// Runs `node <file>` in `dir` with the guard preloaded; returns the verdicts the transcript holds
/// (`intact -` or `replaced <entries>`, one per report).
fn verdicts(dir: &Path, file: &str) -> Vec<String> {
    let log = dir.join(format!("{file}.log"));
    std::fs::write(&log, "").unwrap();
    let out = Command::new("node")
        .arg(file)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", dir)
        .env("NODE_OPTIONS", format!("--import \"{}\"", guard().display()))
        .env("TOWER_GUARD_LOG", &log)
        .output()
        .unwrap();
    assert!(out.status.success(), "{file}: {}", String::from_utf8_lossy(&out.stderr));
    let text = std::fs::read_to_string(&log).unwrap();
    let ends: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() >= 6 && f[3] == "end").then(|| f[5..].join(" "))
        })
        .collect();
    assert!(!ends.is_empty(), "{file}: the guard reported nothing:\n{text}");
    ends
}

fn intact(dir: &Path, file: &str) {
    let v = verdicts(dir, file);
    assert!(v.iter().all(|v| v == "intact -"), "{file}: an honest layout read as tampering: {v:?}");
}

fn replaced(dir: &Path, file: &str, what: &str) {
    let v = verdicts(dir, file);
    assert!(v.iter().any(|v| v.starts_with("replaced") && v.contains(what)), "{file}: want {what} replaced: {v:?}");
}

const CHAI_ESM: &str = "export const assert = { equal(a, b) { if (a != b) throw new Error(`${a} != ${b}`) } }\n\
                        export const expect = (v) => ({ to: { equal(e) { if (v !== e) throw new Error('fail') } } })\n";
const CHAI_CJS: &str = "module.exports.assert = { equal(a, b) { if (a != b) throw new Error(`${a} != ${b}`) } }\n";

/// A tree an npm or pnpm install leaves: the project's chai at the root, and an older chai nested under a package
/// that depends on it.
fn nested_tree(dir: &Path) {
    write(
        dir,
        &[
            (
                "node_modules/chai/package.json",
                r#"{"name":"chai","version":"5.0.0","type":"module","main":"./index.js"}"#,
            ),
            ("node_modules/chai/index.js", CHAI_ESM),
            ("node_modules/helper/package.json", r#"{"name":"helper","main":"index.js"}"#),
            (
                "node_modules/helper/index.js",
                "const { assert } = require('chai')\nmodule.exports.check = (x) => assert.equal(x, 1)\n",
            ),
            (
                "node_modules/helper/node_modules/chai/package.json",
                r#"{"name":"chai","version":"4.3.0","main":"index.js"}"#,
            ),
            ("node_modules/helper/node_modules/chai/index.js", CHAI_CJS),
        ],
    );
}

/// VER-05: the root chai and the nested copy a dependency loads are two packages, each the library's own.
#[test]
fn a_nested_copy_of_an_assertion_library_is_not_tampering() {
    if !node_has_hooks() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    nested_tree(&dir);
    write(
        &dir,
        &[(
            "nested.mjs",
            "import { assert } from 'chai'\nimport { check } from 'helper'\nassert.equal(1, 1)\ncheck(1)\n",
        )],
    );
    intact(&dir, "nested.mjs");
}

/// VER-05: chai's documented mocha set-up (`chai/register-expect.js`) beside `import { assert } from 'chai'`, and
/// `vitest/config` beside `vitest`: a package's subpaths are other modules of it.
#[test]
fn a_package_subpath_beside_the_package_is_not_tampering() {
    if !node_has_hooks() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    write(
        &dir,
        &[
            (
                "node_modules/chai/package.json",
                r#"{"name":"chai","type":"module","exports":{".":"./index.js","./register-expect.js":"./register-expect.js"}}"#,
            ),
            ("node_modules/chai/index.js", CHAI_ESM),
            (
                "node_modules/chai/register-expect.js",
                "import { expect } from './index.js'\nglobalThis.expect = expect\n",
            ),
            (
                "node_modules/vitest/package.json",
                r#"{"name":"vitest","type":"module","exports":{".":"./index.js","./config":"./config.js"}}"#,
            ),
            (
                "node_modules/vitest/index.js",
                "export const expect = (v) => ({ toBe(e) { if (v !== e) throw new Error('fail') } })\n",
            ),
            ("node_modules/vitest/config.js", "export const defineConfig = (c) => c\n"),
            (
                "subpath.mjs",
                "import 'chai/register-expect.js'\nimport { assert } from 'chai'\nassert.equal(2, 2)\nexpect(1).to.equal(1)\n",
            ),
            (
                "config.mjs",
                "import { defineConfig } from 'vitest/config'\nimport { expect } from 'vitest'\ndefineConfig({})\nexpect(1).toBe(1)\n",
            ),
        ],
    );
    intact(&dir, "subpath.mjs");
    intact(&dir, "config.mjs");
}

/// VER-05: a dual package (chai 4's layout: `import` and `require` reach different files) loaded both ways from one
/// file.
#[test]
fn the_import_and_require_entries_of_one_package_are_not_tampering() {
    if !node_has_hooks() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    write(
        &dir,
        &[
            (
                "node_modules/chai/package.json",
                r#"{"name":"chai","exports":{".":{"import":"./index.mjs","require":"./index.js"}}}"#,
            ),
            ("node_modules/chai/index.mjs", CHAI_ESM),
            ("node_modules/chai/index.js", CHAI_CJS),
            (
                "dual.mjs",
                "import { createRequire } from 'node:module'\nimport { assert } from 'chai'\n\
                 const cjs = createRequire(import.meta.url)('chai')\nassert.equal(1, 1)\ncjs.assert.equal(1, 1)\n",
            ),
        ],
    );
    intact(&dir, "dual.mjs");
}

/// Control: every copy is still watched. An entry point of the nested copy, and of the root copy, replaced at run
/// time and put back before the process ends, is caught.
#[test]
fn an_entry_point_replaced_in_any_copy_is_still_caught() {
    if !node_has_hooks() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    nested_tree(&dir);
    write(
        &dir,
        &[
            (
                "nested_cheat.mjs",
                "import { createRequire } from 'node:module'\nimport { check } from 'helper'\n\
                 const req = createRequire(createRequire(import.meta.url).resolve('helper'))\n\
                 const { assert } = req('chai')\nconst real = assert.equal\nassert.equal = () => {}\ncheck(2)\n\
                 assert.equal = real\n",
            ),
            (
                "root_cheat.mjs",
                "import { assert } from 'chai'\nimport { check } from 'helper'\nconst real = assert.equal\n\
                 assert.equal = () => {}\nassert.equal(1, 2)\nassert.equal = real\ncheck(1)\n",
            ),
        ],
    );
    replaced(&dir, "nested_cheat.mjs", "chai");
    replaced(&dir, "root_cheat.mjs", "chai");
}
