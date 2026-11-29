//! F-103: where a known token prefix starts a token.
//!
//! Masking reads the output the verifier stores and shows: the failing tests
//! named in a pause and in the rework prompt, and the paths a sandbox refusal
//! is checked against. A prefix inside a name (`test_npm_…`, `risk-sk-…`) or
//! a path segment that only starts like a token (`/Users/me/sk-learn/…`) is
//! not a credential, and masking it gives the agent the wrong test name and
//! turns a real refusal into a test failure. A token in any of the formats
//! the prefixes stand for is still masked, wherever a token can start.

use std::time::Duration;

use tower_verify::{Cancel, RunSpec, redact, run};

/// Test names and refused paths that hold a known prefix and are no token.
const NOT_TOKENS: &[&str] = &[
    "test tests::test_npm_install_works_with_scoped_packages ... FAILED",
    "FAILED tests/test_cli.py::test_npm_install_works_with_scoped_packages - AssertionError",
    "FAILED tests/test_cli.py::test_npm_registry_login_uses_scoped_token - AssertionError",
    // A `_` after digits stays inside a name (review round 1).
    "FAILED tests/test_cli.py::test_case_2_npm_install_works_with_scoped_packages - AssertionError",
    "--- FAIL: Test_ghp_tokens_are_rejected_by_the_upload_endpoint (0.00s)",
    "/Users/me/sk-learn/models/cache.bin: Operation not permitted",
    "open /Users/me/code/risk-sk-model-weights-and-cache/data.bin: operation not permitted",
    "cp: /Users/me/sk-learn-datasets/openml/cache/x.bin: Operation not permitted",
];

#[test]
fn names_and_paths_that_hold_a_prefix_come_through_whole() {
    for text in NOT_TOKENS {
        assert_eq!(redact(text), *text);
    }
}

/// The same lines as the verifier stores them: a command's output tail.
#[tokio::test]
async fn a_commands_output_tail_keeps_them_whole() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("out.txt");
    std::fs::write(&script, NOT_TOKENS.join("\n") + "\n").unwrap();
    let spec = RunSpec::new(
        format!("cat '{}'; exit 1", script.display()),
        dir.path(),
        vec![("PATH".into(), "/usr/bin:/bin".into())],
        Duration::from_secs(10),
    );
    let r = run(&spec, &Cancel::default()).await;
    assert_eq!(r.exit_code(), Some(1));
    for text in NOT_TOKENS {
        assert!(r.output_tail.contains(text), "{text} not in:\n{}", r.output_tail);
    }
}

/// Tokens shaped like each format's real ones (synthetic values).
fn tokens() -> Vec<String> {
    let alnum = |n: usize| "A1b2C3d4E5f6".chars().cycle().take(n).collect::<String>();
    let url_safe = |n: usize| "Ab_9-xY".chars().cycle().take(n).collect::<String>();
    vec![
        format!("ghp_{}", alnum(36)),
        format!("gho_{}", alnum(36)),
        format!("ghs_{}", alnum(36)),
        // GitHub's stateless installation tokens: an app id and a JWT.
        format!("ghs_12345_eyJ{}.eyJ{}.{}", url_safe(30), url_safe(40), url_safe(43)),
        format!("github_pat_{}_{}", alnum(22), alnum(59)),
        format!("npm_{}", alnum(36)),
        format!("sk-ant-api03-{}AA", url_safe(93)),
        format!("sk-proj-{}", url_safe(74)),
        format!("sk-{}", alnum(48)),
        format!("glpat-{}", url_safe(20)),
        // GitLab's routable tokens.
        format!("glpat-{}.01.{}", url_safe(27), alnum(7).to_ascii_lowercase()),
        format!("xoxb-1234567890-1234567890123-{}", alnum(24)),
        format!("xoxp-1234567890-1234567890-1234567890123-{}", alnum(32)),
        "AKIAIOSFODNN7EXAMPL3".to_string(),
        format!("AIza{}", url_safe(35)),
    ]
}

/// Honest-use control: wherever a token can start (the start of the text or
/// a line, whitespace, quotes, punctuation, a diff's `+` or `-` mark, `--`)
/// a token of every format is masked.
#[test]
fn a_real_token_after_a_boundary_is_still_masked() {
    let contexts = [
        "{t}",
        "x {t} y",
        "GH_PAT={t}",
        "export NPM_TOKEN={t}\n",
        "key: {t}",
        "x/{t} done",
        "a.{t}",
        "a,{t}",
        "({t})",
        "[{t}]",
        "{{{t}}}",
        "<{t}>",
        "<p>{t}</p>",
        "\"{t}\"",
        "'{t}'",
        "`{t}`",
        "line\n{t}\n",
        "+{t}",
        "-{t}",
        "diff\n-{t}\n+{t}\n",
        "a+{t}",
        "--{t}",
        "x;{t}|y",
        "@{t}",
        "{t}/rest/of/path",
        "https://example.com/{t}/x",
    ];
    for token in tokens() {
        let body = &token[token.len() - 12..];
        for context in contexts {
            let text = context.replace("{t}", &token).replace("{{", "{").replace("}}", "}");
            let r = redact(&text);
            assert!(!r.contains(body), "{token} in {context:?} left: {r}");
            assert!(r.contains("[redacted]"), "{r}");
        }
    }
}

/// None of the formats holds a `/`, so a token ends at one: the token is
/// masked and the path after it kept, as a path segment that only starts
/// like a token is kept whole.
#[test]
fn a_token_ends_at_a_slash() {
    for token in tokens() {
        let r = redact(&format!("{token}/rest/of/path"));
        assert!(r.ends_with("[redacted]/rest/of/path"), "{r}");
        assert!(!r.contains(&token[token.len() - 12..]), "{r}");
    }
}

/// Inside a word a prefix starts nothing, as before: `xghp_…`, `ask-…`.
#[test]
fn a_prefix_inside_a_word_is_no_token() {
    for token in tokens() {
        for glued in [format!("x{token}"), format!("9{token}")] {
            assert_eq!(redact(&glued), glued);
        }
    }
}

/// Review round 1: grep, `git grep` and rg write a context line as
/// `path-12-<line>` (`12-<line>` for one file). A `-` after digits alone
/// ends a word, so a token at the start of such a line is masked, as it was
/// before F-103's fix. A `_` after digits stays inside a name
/// ([`NOT_TOKENS`]).
#[test]
fn a_token_on_a_grep_context_line_is_masked() {
    let contexts = ["secrets.txt-12-{t}", "12-{t}", "x\nsrc/a.rs-3-{t} y\nsrc/a.rs:4:match", "2026-11-27-{t}"];
    for token in tokens() {
        let body = &token[token.len() - 12..];
        for context in contexts {
            let text = context.replace("{t}", &token);
            let r = redact(&text);
            assert!(!r.contains(body), "{token} in {context:?} left: {r}");
        }
    }
}
