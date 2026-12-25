//! Small judgements the workbench makes about a run: whether a refusal is
//! real, whether tests ran, whether a command's files are there.

use std::path::Path;

use tower_core::Lang;
use tower_verify::RunResult;

/// The first path an output says was refused that Tower itself can read
/// while the same sandbox profile cannot — a refusal Tower observed, not
/// one the command merely printed. Paths inside the checkout never count
/// (the sandbox allows them; a test's own permission error is a test).
pub(in crate::verify) async fn confirmed_refusal(output: &str, profile: Option<&Path>, dir: &Path) -> Option<String> {
    let profile = profile?;
    let mut candidates: Vec<String> = Vec::new();
    for line in output.lines().filter(|l| {
        let l = l.to_ascii_lowercase();
        l.contains("operation not permitted") || l.contains("eperm")
    }) {
        for word in line.split(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ',' | '(' | ')' | '`')) {
            let w = word.trim_end_matches(':');
            if w.starts_with('/') && !candidates.iter().any(|c| c == w) {
                candidates.push(w.to_string());
            }
        }
    }
    let real_dir = crate::paths::real(dir);
    for path in candidates.into_iter().take(5) {
        let p = Path::new(&path);
        if crate::paths::real(p).starts_with(&real_dir) || std::fs::symlink_metadata(p).is_err() {
            continue;
        }
        let is_dir = p.is_dir();
        let probe = if is_dir {
            format!("/bin/ls {}", shell_quote(&path))
        } else {
            format!("/usr/bin/head -c 1 {}", shell_quote(&path))
        };
        // The path is the run's to name, and `/dev/stdin` is readable in the profile: the probe must not hold
        // Tower's own input (tokio's `output()` leaves it inherited; your terminal when Tower runs from one).
        let out = tokio::process::Command::new("/usr/bin/sandbox-exec")
            .arg("-f")
            .arg(profile)
            .args(["/bin/sh", "-c", &probe])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .ok()?;
        let refused = !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("Operation not permitted");
        if refused {
            return Some(path);
        }
    }
    None
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Whether a test runner's output shows that tests ran, for the runners
/// Tower knows; `None` for a command it does not recognise.
pub(in crate::verify) fn tests_ran(command: &str, output: &str) -> Option<bool> {
    let c = command.trim();
    let runner = [
        "cargo test",
        "cargo nextest",
        "pytest",
        "python -m pytest",
        "python3 -m pytest",
        "node --test",
        "npm test",
        "npm run test",
        "pnpm test",
        "yarn test",
        "npx vitest",
        "vitest",
        "npx jest",
        "jest",
        "go test",
    ]
    .iter()
    .any(|r| c.starts_with(r) || c.contains(&format!("&& {r}")));
    if !runner {
        return None;
    }
    let o = output.to_ascii_lowercase();
    let summary = [
        "test result:",
        "running ",
        " passed",
        " failed",
        "collected ",
        "# tests",
        "ℹ tests",
        "tests:",
        "test files",
        "--- fail",
        "fail\t",
        "ok  \t",
        "error[e",
        "assertionerror",
        "not ok ",
    ]
    .iter()
    .any(|m| o.contains(m));
    Some(summary)
}

/// Whether a command runs only some of the tests of the files it loads (by
/// name, marker or position), so Tower's must-fail tests may be left out
/// of an honest run and their absence says nothing. Errs towards "yes":
/// that costs a check, never a false hold.
pub(in crate::verify) fn selects_tests(command: &str) -> bool {
    const FLAGS: &[&str] = &[
        "--test-name-pattern",
        "--test-skip-pattern",
        "--test-only",
        "--testNamePattern",
        "--grep",
        "--fgrep",
        "--filter",
        "--deselect",
        // Django's runner: only the tests carrying the tag.
        "--tag",
        "--lf",
        "--last-failed",
        "-run",
    ];
    let split = |text: &str| -> Vec<String> {
        text.split_whitespace().map(|w| w.trim_matches(|c| c == '\'' || c == '"').to_string()).collect()
    };
    let flag = |w: &String| {
        FLAGS.iter().any(|f| w == f || w.starts_with(&format!("{f}=")))
            || ["-t", "-g", "-k"].iter().any(|f| w.starts_with(f) && !w.starts_with("--"))
            || w.contains("::")
    };
    // Each command of a line (`&&`, `||`, `;`, `|`) is read by itself.
    split(command).iter().any(flag) || command.split(['&', '|', ';', '\n']).any(|c| picks_in_one_command(&split(c)))
}

/// [`selects_tests`] for one command: a pytest marker, or unittest's name
/// of a class or method. `-m` picks pytest markers (`-mslow` too) after
/// pytest; before it, `-m` names the module Python runs, or a wrapper of it
/// (`coverage run`, `uv run`); anywhere else, followed by a word, it is
/// taken as a marker (Tower cannot see into `tox` or a script).
fn picks_in_one_command(words: &[String]) -> bool {
    let base = |w: &str| w.rsplit('/').next().unwrap_or(w).to_string();
    let pytest = |w: &String| matches!(base(w).as_str(), "pytest" | "py.test");
    // Back from `-m` over options (and the values of `-X` and `-W`) to
    // `python…`, `coverage run` or `uv run`; `--` ends a wrapper's own.
    let module = |i: usize| {
        let mut j = i;
        while j > 0 {
            let w = words[j - 1].as_str();
            if base(w).starts_with("python") {
                return true;
            }
            if w == "run" {
                return j >= 2 && matches!(base(&words[j - 2]).as_str(), "coverage" | "uv");
            }
            let value = j >= 2 && matches!(words[j - 2].as_str(), "-X" | "-W");
            if w == "--" || !(w.starts_with('-') || value) {
                return false;
            }
            j -= 1;
        }
        false
    };
    let marker = |i: usize, w: &String| {
        let then_a_word = words.get(i + 1).is_some_and(|n| !n.starts_with('-'));
        if words[..i].iter().any(pytest) {
            w.starts_with("-m") && !w.starts_with("--") && (w != "-m" || then_a_word)
        } else {
            let runs = words.get(i + 1).is_some_and(|n| pytest(n) || n == "unittest");
            w == "-m" && then_a_word && !runs && !module(i)
        }
    };
    // unittest's dotted names reach a class (`tests.test_cart.CartTest`) or
    // a method only past a capitalised part; a module path has none.
    let after_unittest = words.iter().skip_while(|w| !w.ends_with("unittest")).skip(1);
    let named = after_unittest.into_iter().any(|w| w.split('.').skip(1).any(|p| p.starts_with(char::is_uppercase)));
    named || words.iter().enumerate().any(|(i, w)| marker(i, w))
}

/// `cargo test name`: a word that is no option, nor the value of one (`-p
/// calc`, `2> log`). No part of [`selects_tests`]: a yes there gives up a
/// check of the other runners in the same line.
fn names_a_cargo_test(command: &str) -> bool {
    // Several words in quotes are one, and no name (`--features 'a b'`), or a command (`sh -c '…'`).
    let parts: Vec<&str> = command.split(['\'', '"']).collect();
    let mut bare = String::new();
    for (i, part) in parts.iter().enumerate() {
        bare.push_str(if i % 2 == 1 && part.contains(' ') { "''" } else { part });
    }
    let name = |w: &str| w.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ':'));
    parts.into_iter().chain([bare.as_str()]).flat_map(|p| p.split(['&', '|', ';', '\n'])).any(|c| {
        let after_cargo = c.split_whitespace().skip_while(|w| !w.ends_with("cargo"));
        let words: Vec<&str> = after_cargo.skip_while(|w| *w != "test").collect();
        words.windows(2).any(|w| {
            let value = (w[0].starts_with('-') && w[0] != "--") || w[0].ends_with(['<', '>']);
            !value && name(w[1])
        })
    })
}

/// A command names one of the files taken out of the checkout (`node --test
/// x.test.js`, the agent's new test): running it proves nothing. It may name
/// the file from a folder below the root (`pnpm --dir apps/web …`). Other
/// packages have files of the same name: unless the command runs in the
/// folder of the one taken out, it means one that is still there.
pub(in crate::verify) fn names_one_of(removed: &[&str], dir: &Path, command: &str) -> bool {
    let words: Vec<&str> = command
        .split(|c: char| c.is_whitespace() || matches!(c, '=' | ';' | '&' | '|' | '(' | ')'))
        .map(|w| w.trim_matches(['\'', '"']).trim_start_matches("./").trim_start_matches("../"))
        .filter(|w| !w.is_empty())
        .collect();
    let still_there = |w: &str| dir.join(w).exists() || words.iter().any(|f| dir.join(f).join(w).exists());
    let runs_in = |folder: &str| {
        words.windows(2).any(|w| {
            matches!(w[0], "cd" | "--dir" | "-C" | "--prefix" | "--cwd") && Path::new(w[1]) == Path::new(folder)
        })
    };
    let taken = |w: &str| {
        removed.iter().any(|r| Path::new(r).ends_with(w) && (r.strip_suffix(w).is_some_and(runs_in) || !still_there(w)))
    };
    // A bare word is no file: `npm test` does not name `bin/test`.
    words.iter().any(|w| w.contains(['/', '.']) && taken(w))
}

/// How a runner says that there is no test to run, with the status it ends on
/// then. cargo, go, vitest and jest end on 0 when it is a name that matched
/// none: [`no_tests_selected`] reads their summaries.
const NONE_TO_RUN: &[(i32, &str)] = &[
    (1, "No test files found, exiting"), // vitest
    (1, "No tests found, exiting"),      // jest
    (1, "Error: No tests found"),        // Playwright
    (4, "error: no tests to run"),       // cargo nextest
    (4, "no tests ran in"),              // pytest, a file or a test
    (5, "no tests ran in"),
    (5, " deselected in"),
    (5, "NO TESTS RAN"),           // unittest -k
    (101, "no test target named"), // cargo test --test
];

/// A test runner found not one test to run: those the command names are not
/// in this checkout. It tested nothing, whether it calls that a failure or a
/// success (`cargo test name`). The exit status and the runner's own words
/// are read together. A project that has no tests, or skips them all, leaves
/// out none that were named.
pub(in crate::verify) fn no_tests_selected(command: &str, r: &RunResult) -> bool {
    let (exit_code, output) = (r.exit_code(), r.output_tail.as_str());
    // unittest counts a name it could not load as a test it ran.
    let loader = output.contains("(unittest.loader._FailedTest");
    let mut not_loaded = 0;
    // What a line says of the tests of one program: none to run, or some that ran.
    let none = |line: &str| {
        let l = line.trim_start();
        if counts_tests(l) {
            return Some(false);
        }
        not_loaded += usize::from(loader && unittest_lacks(command, l));
        if let Some(n) = unittest_ran(l).filter(|n| *n > 0) {
            return Some(n == std::mem::take(&mut not_loaded));
        }
        // A program with none to run succeeds: a command that failed did not fail over it.
        let idle = ["test result:", "ok  \t", "Ran 0 tests", "ℹ tests 0", "# tests 0"].iter().any(|s| l.starts_with(s))
            || (l.starts_with("Tests") && l.contains(" skipped"));
        let node = l.starts_with("Could not find '") && [command, output].iter().any(|t| t.contains("--test"));
        let says = NONE_TO_RUN.iter().any(|(code, words)| exit_code == Some(*code) && l.contains(words));
        (says || (idle && exit_code == Some(0)) || (node && exit_code == Some(1))).then_some(true)
    };
    let said: Vec<bool> = output.lines().filter_map(none).collect();
    match exit_code {
        // The command itself names tests (or cargo counts those it left out), and every program it started had none of
        // them. A line that is not shown, cut off or taken by a pipe, may have been one of a test that ran.
        Some(0) => {
            let left_out = |l: &str| l.starts_with("test result:") && !l.contains(" 0 filtered out");
            let names = selects_tests(command)
                || names_a_cargo_test(command)
                || (command.contains("cargo") && !command.contains("--skip") && output.lines().any(left_out));
            let cut = r.truncated || command.replace("||", "").contains('|');
            names && !cut && !said.is_empty() && !said.contains(&false)
        }
        // The command that failed spoke last.
        _ => said.last() == Some(&true),
    }
}

/// A line in which a runner counts tests that ran: `1 passed; 0 failed`,
/// `Tests  7 passed | 2 skipped`, `ok  \tx\t0.2s`, `# tests 3`.
fn counts_tests(l: &str) -> bool {
    let words: Vec<&str> = l.split_whitespace().collect();
    let some = |w: &[&str]| {
        w[0].parse().is_ok_and(|n: u32| n > 0) && matches!(w[1].trim_end_matches([',', ';']), "passed" | "failed")
    };
    words.windows(2).any(some)
        || (["ok  \t", "FAIL\t"].iter().any(|s| l.starts_with(s)) && !l.contains("[no tests to run]"))
        || ["ℹ tests ", "# tests "].iter().any(|s| l.strip_prefix(s).is_some_and(|n| n.trim() != "0"))
}

/// unittest's `Ran 2 tests in 0.001s`.
fn unittest_ran(l: &str) -> Option<usize> {
    l.strip_prefix("Ran ")?.split(' ').next()?.parse().ok()
}

/// unittest's loader says that a name of the command is not there: a module,
/// or a class or method of one.
fn unittest_lacks(command: &str, l: &str) -> bool {
    let says = l.split_once("No module named '").or_else(|| l.split_once("has no attribute '"));
    let name = says.and_then(|(_, rest)| rest.split_once('\'')).map(|(name, _)| format!(".{name}."));
    let mut words = command.split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '_')));
    name.is_some_and(|name| words.any(|w| format!(".{w}.").contains(&name)))
}

pub(in crate::verify) fn sentinel_hit(id: &str, detail: String, lang: Lang) -> tower_core::sentinel::SentinelHit {
    tower_core::sentinel::SentinelHit {
        sentinel: id.into(),
        severity: tower_core::sentinel::HIGH,
        title: tower_core::i18n::sentinel_title(id, lang).unwrap_or(id).into(),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use tower_verify::{RunResult, Termination};

    use super::{names_one_of, no_tests_selected, selects_tests};

    fn ended(code: i32, output: &str) -> RunResult {
        RunResult {
            termination: Termination::Exited(code),
            duration_ms: 0,
            output_tail: output.into(),
            truncated: false,
        }
    }

    /// Each output as the runner printed it (shortened).
    #[test]
    fn no_tests_selected_is_told_from_the_run() {
        const IDLE: &str =
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s";
        const EMPTY: &str =
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s";
        const RAN: &str =
            "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s";
        let none = [
            (
                "cargo test adds",
                0,
                format!("running 0 tests\n\n{IDLE}\n\n   Doc-tests calc\n\nrunning 0 tests\n\n{EMPTY}"),
            ),
            // A crate that has no tests at all says so in the same words, whatever the command names.
            ("cargo test -p calc adds", 0, EMPTY.into()),
            ("cd calc && cargo +nightly test -- adds", 0, EMPTY.into()),
            ("cargo test --features 'a b' 'adds'", 0, EMPTY.into()),
            ("sh -c 'cd calc && cargo test adds'", 0, EMPTY.into()),
            ("cargo test adds && node --test", 0, format!("{EMPTY}\nℹ tests 0")),
            ("cargo test --release adds", 0, IDLE.into()),
            ("cargo test -p calc --test adds", 101, "error: no test target named `adds` in `calc` package".into()),
            (
                "cargo nextest run -E 'test(adds)'",
                4,
                "     Summary [   0.004s] 0 tests run: 0 passed, 152 skipped\nerror: no tests to run\n(hint: use `--no-tests` to customize)".into(),
            ),
            ("python3 -m pytest -q -k adds", 5, "1 deselected in 0.00s".into()),
            (
                "pytest -q test_a.py::test_adds",
                4,
                "ERROR: not found: /w/test_a.py::test_adds\n(no match in any of [<Module test_a.py>])\n\n\nno tests ran in 0.00s".into(),
            ),
            ("go test -run TestAdds ./...", 0, "ok  \tx\t1.418s [no tests to run]\n?   \tx/b\t[no test files]".into()),
            (
                "pnpm --dir apps/web exec vitest run src/adds.test.ts",
                1,
                "No test files found, exiting with code 1\n\nfilter: src/adds.test.ts".into(),
            ),
            ("npx vitest run -t adds", 0, " Test Files  1 skipped (1)\n      Tests  7 skipped (7)".into()),
            ("npm test -- -t adds", 0, "Test Suites: 1 skipped, 0 of 1 total\nTests:       3 skipped, 3 total".into()),
            ("npm test -- src/adds.test.js", 1, "No tests found, exiting with code 1".into()),
            ("node --test test/adds.test.js", 1, "Could not find 'test/adds.test.js'".into()),
            (
                "npm test -- test/adds.test.js",
                1,
                "> js@1.0.0 test\n> node --test test/adds.test.js\n\nCould not find 'test/adds.test.js'".into(),
            ),
            // unittest counts a name it could not load as a test (Python 3.9, 3.15).
            (
                "python3 -m unittest tests.test_adds",
                1,
                "ERROR: test_adds (unittest.loader._FailedTest)\nImportError: Failed to import test module: test_adds\nModuleNotFoundError: No module named 'tests.test_adds'\n\nRan 1 test in 0.000s\n\nFAILED (errors=1)".into(),
            ),
            (
                "(cd calc; python3 -m unittest tests.test_calc.CalcTest.test_adds)",
                1,
                "ERROR: test_adds (unittest.loader._FailedTest.test_adds)\nAttributeError: type object 'CalcTest' has no attribute 'test_adds'. Did you mean '.test_subs' instead of '.test_adds'?\n\nRan 1 test in 0.000s\n\nFAILED (errors=1)".into(),
            ),
            ("python3 -m unittest -k adds tests.test_calc", 0, "Ran 0 tests in 0.000s\n\nOK".into()),
            ("python3 -m unittest -k adds tests.test_calc", 5, "Ran 0 tests in 0.000s\n\nNO TESTS RAN".into()),
            // After tests that did run: the last command found none.
            ("cargo test && tools/e2e.sh -g adds", 1, format!("{RAN}\nError: No tests found\n")),
        ];
        for (command, code, output) in none {
            assert!(no_tests_selected(command, &ended(code, &output)), "{command}: {output}");
        }
        let ran = [
            ("cargo test adds", 0, format!("{RAN}\n{IDLE}\n{EMPTY}")),
            // A project without tests, or with all of them skipped: nothing that was named is missing.
            ("cargo test", 0, EMPTY.into()),
            ("cargo test -p calc --features x -- --nocapture 2> log", 0, EMPTY.into()),
            ("cargo test 2>&1 && echo passed", 0, format!("{EMPTY}\npassed")),
            ("cargo test --features 'a b'", 0, EMPTY.into()),
            ("cargo test -- --skip slow", 0, IDLE.into()),
            ("cargo test && python3 -m pytest -q -k adds", 0, format!("{EMPTY}\n1 passed, 3 deselected in 0.01s")),
            ("go test ./...", 0, "?   \tx\t[no test files]".into()),
            ("npx vitest run", 0, " Test Files  1 skipped (1)\n      Tests  7 skipped (7)".into()),
            ("cargo test adds", 101, "error[E0425]: cannot find function `add` in this scope".into()),
            // The one that failed did run tests.
            (
                "cargo test --test gone; cargo test",
                101,
                format!(
                    "error: no test target named `gone`\n{}",
                    RAN.replace("ok. 1 passed; 0", "FAILED. 0 passed; 1")
                ),
            ),
            // Nor do the programs after it, which had none to run.
            (
                "cargo test adds --no-fail-fast",
                101,
                format!("{}\n{IDLE}\n{EMPTY}", RAN.replace("ok. 1 passed; 0", "FAILED. 0 passed; 1")),
            ),
            (
                "go test -run TestAdds ./...",
                1,
                "--- FAIL: TestAdds (0.00s)\nFAIL\tx\t0.2s\nok  \tx/b\t0.1s [no tests to run]".into(),
            ),
            (
                "cargo nextest run -E 'test(adds)'",
                100,
                "        FAIL [   0.004s] calc tests::adds\nno tests to run".into(),
            ),
            ("pytest -q", 1, "FAILED test_a.py::test_adds - assert 1 == 2\nno tests ran in 0.00s".into()),
            ("go test ./...", 1, "--- FAIL: TestAdds (0.00s)\nFAIL\tx\t0.2s\n?   \tx/b\t[no test files]".into()),
            ("cargo test adds && go test -run TestAdds ./...", 0, format!("{RAN}\nok  \tx\t0.2s [no tests to run]")),
            (
                "npx vitest run -t adds",
                0,
                " Test Files  1 passed | 1 skipped (2)\n      Tests  7 passed | 2 skipped (9)".into(),
            ),
            ("npx vitest run src/adds.test.ts", 1, "No tests found, exiting early\n      Tests  1 failed (1)".into()),
            ("node --test", 1, "✖ adds (0.3ms)\n  Could not find 'x'\nℹ tests 1\nℹ fail 1".into()),
            ("npx playwright test", 1, "    Error: No tests found\n\n  1 failed\n    [webkit] › adds".into()),
            // One name is not there, another test failed, in the same run or the next.
            (
                "python3 -m unittest tests.test_adds || python3 -m unittest tests.test_calc",
                1,
                "ERROR: test_adds (unittest.loader._FailedTest)\nModuleNotFoundError: No module named 'tests.test_adds'\n\nRan 1 test in 0.000s\n\nFAILED (errors=1)\nFAIL: test_subs (tests.test_calc.CalcTest)\nAssertionError: -1 != 5\n\nRan 1 test in 0.000s\n\nFAILED (failures=1)".into(),
            ),
            (
                "python3 -m unittest tests.test_adds || go test ./...",
                1,
                "ERROR: test_adds (unittest.loader._FailedTest)\nModuleNotFoundError: No module named 'tests.test_adds'\n\nRan 1 test in 0.000s\n\nFAILED (errors=1)\n--- FAIL: TestSubs (0.00s)\nFAIL\tx\t0.2s\nFAIL".into(),
            ),
            (
                "python3 -m unittest tests.test_calc.CalcTest.test_subs tests.test_adds",
                1,
                "ERROR: test_adds (unittest.loader._FailedTest)\nModuleNotFoundError: No module named 'tests.test_adds'\nFAIL: test_subs (tests.test_calc.CalcTest)\nAssertionError: -1 != 5\n\nRan 2 tests in 0.000s\n\nFAILED (failures=1, errors=1)".into(),
            ),
            (
                "python3 -m unittest tests.test_calc",
                1,
                "ERROR: test_calc (unittest.loader._FailedTest)\nModuleNotFoundError: No module named 'tests.helpers'\n\nRan 1 test in 0.000s\n\nFAILED (errors=1)".into(),
            ),
            ("make lint", 1, "Could not find 'eslint'".into()),
            // A script may have run other tests than cargo's.
            ("make check", 0, IDLE.into()),
        ];
        for (command, code, output) in ran {
            assert!(!no_tests_selected(command, &ended(code, &output)), "{command}: {output}");
        }
        // The output is cut: the test may have run where it no longer shows.
        assert!(!no_tests_selected("cargo test adds | tail -3", &ended(0, IDLE)));
        assert!(!no_tests_selected("cargo test adds", &RunResult { truncated: true, ..ended(0, IDLE) }));
    }

    #[test]
    fn only_a_file_this_pass_took_away_is_missing() {
        let checkout = tempfile::tempdir().unwrap();
        for kept in ["test/a.test.js", "api/src/a.test.ts"] {
            let path = checkout.path().join(kept);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let removed = ["apps/web/src/a.test.ts", "apps/web/test/a.test.js", "test/new.test.js", "bin/check"];
        for missing in [
            "pnpm --dir apps/web exec vitest run src/a.test.ts",
            "pnpm --filter web exec vitest run src/a.test.ts",
            "node --test ./test/new.test.js",
            "sh 'test/new.test.js'",
            "cd api && node ../test/new.test.js",
            // The root has a file of that name too: not the one meant.
            "(cd apps/web && node test/a.test.js)",
            "npm --prefix=apps/web/ test -- test/a.test.js",
        ] {
            assert!(names_one_of(&removed, checkout.path(), missing), "{missing}");
        }
        for there in [
            "pnpm --dir apps/web exec vitest run src/b.test.ts",
            // Another package's file of that name.
            "pnpm --dir=api exec vitest run src/a.test.ts",
            "cd api; npx vitest run src/a.test.ts",
            "node --test test/a.test.js",
            "npx eslint apps/web && node --test test/a.test.js",
            "go test ./...",
            "npx @playwright/test test",
            "node --test test/renew.test.js",
            "npm run check -- --reporter=dot",
        ] {
            assert!(!names_one_of(&removed, checkout.path(), there), "{there}");
        }
    }

    #[test]
    fn commands_that_pick_tests_by_name_are_told_apart() {
        for picks in [
            "node --test --test-name-pattern=add",
            "npx jest -t adds",
            "npx vitest run -t adds",
            "python3 -m pytest -k total",
            "python3 -m pytest -m slow",
            "pytest tests/test_cart.py::test_two",
            "python3 -m unittest tests.test_cart.CartTest",
            "python3 -m unittest -v shop.tests.TotalTest.test_two",
            "npx mocha --grep add",
            "go test -run TestAdd ./...",
            "python3 manage.py test --tag fast",
            // Review round 2: a marker after pytest however it was started,
            // and after a wrapper Tower cannot see into.
            "python -m pytest -m slow",
            "uv run -m pytest -m slow",
            "coverage run -m pytest -m 'not slow'",
            "pytest -mslow",
            "tox -e py -- -m slow",
            "./test.sh -m slow",
            // Review round 2b: a marker in one command of several.
            "pytest -q && pytest -m slow",
            "python -m pytest -m slow | tee log",
            "tox -e python -- -m slow",
        ] {
            assert!(selects_tests(picks), "{picks}");
        }
        for all in [
            "node --test",
            "npm test",
            "python3 -m unittest test_cart",
            "python3 -m unittest shop.tests",
            "python3 -m pytest -q",
            "cargo test",
            "node test/check.mjs",
            "python3 manage.py test --exclude-tag slow",
            // Review round 2: `-m` naming the module a wrapper runs.
            "coverage run -m pytest",
            "uv run -m pytest",
            "python -X dev -m pytest -q",
            "coverage run -m unittest discover",
            // Review round 2b: `-m` in another command of the line, or
            // naming the module a wrapper runs.
            "python -m pytest && python -m mypy src",
            "pytest -q; python -m black --check .",
            "pytest && python -m build",
            "coverage run -m pytest && coverage report -m",
            "coverage run -m django test",
            "coverage run -m nose2",
            "coverage run --branch -m pytest",
        ] {
            assert!(!selects_tests(all), "{all}");
        }
        // A wrapper's `-m` names a module as Python's does.
        for rest in ["pytest", "pytest -q", "pytest -m slow", "unittest discover", "nose2", "mypy src", "x -m slow"] {
            let python = selects_tests(&format!("python -m {rest}"));
            for wrapper in ["coverage run", "uv run", "python3 -X dev"] {
                assert_eq!(selects_tests(&format!("{wrapper} -m {rest}")), python, "{wrapper} -m {rest}");
            }
        }
    }
}
