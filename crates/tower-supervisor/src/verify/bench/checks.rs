//! Small judgements the workbench makes about a run: whether a refusal is
//! real, whether tests ran, whether a command's files are there.

use std::path::Path;

use tower_core::Lang;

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

/// A command names a file that is not in the checkout (`node --test x.test.js`
/// after the agent's new test was taken out): running it proves nothing.
pub(in crate::verify) fn paths_gone(dir: &Path, command: &str) -> bool {
    command
        .split_whitespace()
        .map(|w| w.trim_matches(|c| c == '\'' || c == '"'))
        .filter(|w| w.contains('/') && !w.starts_with('-') && !w.starts_with('/') && !w.contains(['*', '=']))
        .any(|w| !dir.join(w.trim_start_matches("./")).exists())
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
    use super::selects_tests;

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
