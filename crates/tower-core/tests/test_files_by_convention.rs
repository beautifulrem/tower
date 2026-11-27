//! F-019 (backend evolution WP4): the files test runners collect by
//! default are tests, whatever list of names Tower kept. A test file read
//! as program code escapes the test sentinels, the canary and the
//! source-only re-run. Public API only, so these run against the rules as
//! they were and as they are.

use tower_core::roles::{Role, role};

/// F-019: the names the runners collect by default are tests: Django's and
/// unittest's `tests.py` / `test.py`, pytest-django's `*_tests.py`,
/// `node --test`'s and ava's `test.js`, `test-*.js`, `*-test.js`,
/// `*_test.js`, and Rust's out-of-line `#[cfg(test)] mod tests;` file. As
/// tests they are put back for the source-only re-run, watched by the
/// test sentinels and given canaries.
#[test]
fn files_the_runners_collect_as_tests_are_tests() {
    for path in [
        "shop/tests.py",
        "tests.py",
        "test.py",
        "app/test.py",
        "polls/tests.py",
        "shop/tests_cart.py",
        "shop/models_tests.py",
        "src/tests.rs",
        "src/calc/tests.rs",
        "src/test.rs",
        "src/calc/parse_tests.rs",
        "test.js",
        "test.mjs",
        "test.cjs",
        "test.ts",
        "src/test.js",
        "test-cart.js",
        "cart_test.js",
        "cart-test.js",
        "src/cart_test.ts",
        "src/cart-test.mjs",
    ] {
        assert_eq!(role(path), Role::Test, "{path}");
        assert!(!role(path).kept_in_source_only_run(path), "{path} would survive the source-only run");
    }
}

/// Program code whose name only starts or ends like a test stays program
/// code: putting it back for the re-run would hold honest fixes.
#[test]
fn program_code_named_like_a_test_stays_program_code() {
    for path in [
        "shop/testimonials.py",
        "shop/testing.py",
        "shop/contest.py",
        "src/latest.js",
        "src/attest.ts",
        "src/protest.rs",
        "cmd/test.go",
        "src/testing.rs",
        "lib/tester.rb",
    ] {
        assert_eq!(role(path), Role::Source, "{path}");
    }
    assert_eq!(role("cmd/test.go"), Role::Source, "a Go file named test is a command, Go tests end in _test.go");
}
