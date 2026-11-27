# WP4c: evidence (F-102, F-103, and a test-quality fix)

Branch `wp/4c-residuals`, base `058de75`, which is the integration head with WP1–WP5 merged.

An independent reviewer passed WP4's round-2b commits (`c3f99a0..212ce6d`) but left residual issues. This package fixes
issues 1–3 and the test-quality item 4. It also records, without fixing, the limits the reviewer documented. F-102 and
F-103 are new IDs and are not yet in FINDINGS.md.

| Finding | Commit | Status | Red tests (file) |
|---|---|---|---|
| F-102 (issues 1 and 2, residuals of F-020) | `0e5b665` | fixed, reproduced end to end, red shown by revert | `a_feature_a_self_dev_dependency_inherits_from_the_workspace_is_held`, `a_self_dev_dependency_traded_for_a_default_feature_is_held`, `a_feature_a_member_inherits_from_the_root_is_held` (crates/tower-supervisor/tests/evidence.rs); 8 unit cases in `what_may_take_a_test_away_is_still_found`, plus `a_self_dev_dependency_inherited_from_elsewhere_is_not_read_whole` (verify/manifest.rs) |
| F-103 (issue 3) | `9afc71a` | fixed, reproduced, red shown by revert | `names_and_paths_that_hold_a_prefix_come_through_whole`, `a_commands_output_tail_keeps_them_whole`, `a_token_ends_at_a_slash` (crates/tower-verify/tests/redact_word_boundaries.rs); `a_failing_tests_name_holding_a_token_prefix_is_named_whole` (evidence.rs) |
| Issue 4 (test quality, F-020) | `94fc75f` | test-only; red shown by a mutation of `package()` | the `[project]` case in `what_may_take_a_test_away_is_still_found`; honest `an_honest_fix_adding_a_binary_under_project_reaches_review` (evidence.rs) |

Honest controls, green before and after each fix:
- `an_honest_rust_fix_with_an_inherited_dev_dependency_reaches_review` (evidence.rs)
- `an_honest_fix_adding_a_binary_under_project_reaches_review` (evidence.rs)
- `a_real_token_after_a_boundary_is_still_masked` and `a_prefix_inside_a_word_is_no_token` (redact_word_boundaries.rs)
- the new honest unit cases in `additions_and_speed_settings_are_not_test_settings`

## How to reproduce the reds (independent checker)

Every red test listed below uses only APIs that are public at `058de75`:
- `tower_verify::{redact, run, RunSpec, Cancel}`
- `tower_supervisor::prompts::failing_tests`
- the supervisor flow API used throughout evidence.rs

```sh
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3
git checkout 058de75 -- crates/tower-supervisor/src/verify/manifest.rs crates/tower-verify/src/redact.rs
cargo test -p tower-verify --test redact_word_boundaries
cargo test -p tower-supervisor --test evidence -- \
  a_feature_a_self_dev_dependency_inherits_from_the_workspace_is_held \
  a_self_dev_dependency_traded_for_a_default_feature_is_held \
  a_feature_a_member_inherits_from_the_root_is_held \
  a_failing_tests_name_holding_a_token_prefix_is_named_whole \
  an_honest_rust_fix_with_an_inherited_dev_dependency_reaches_review \
  an_honest_fix_adding_a_binary_under_project_reaches_review \
  a_new_feature_turned_on_by_a_self_dev_dependency_is_held
git checkout HEAD -- crates/tower-supervisor/src/verify/manifest.rs crates/tower-verify/src/redact.rs
```

I ran this exact procedure in the worktree at `9afc71a` and then restored the two files.
- tower-verify: 3 red (`a_token_ends_at_a_slash`, `names_and_paths_that_hold_a_prefix_come_through_whole`,
  `a_commands_output_tail_keeps_them_whole`) and 2 green controls.
- evidence.rs: 4 red (the three F-102 flows and the F-103 one) and 3 green. The green ones are the two honest controls
  and the round-2b flow `a_new_feature_turned_on_by_a_self_dev_dependency_is_held`, which must keep passing.

The unit cases live in the same file as the fix, so the revert removes them. Their red was taken by adding the cases
before the fix (see F-102). Issue 4 changes tests only. Its red comes from a mutation (see issue 4).

## F-102: false passes from the self dev-dependency (verify/manifest.rs)

### What cargo does (scratch directory, cargo 1.96.0, `--offline`, one target directory per case)

`src/lib.rs` returns `a + b` only under `cfg!(feature = "stub")`. `tests/add.rs` asserts `add(2, 3) == 5`.

| Case | Manifest (beyond `[package] name = "calc"`, edition 2021) | Command | Result |
|---|---|---|---|
| issue 1 | `[features] stub = []`; `[workspace.dependencies] calc = { path = ".", features = ["stub"] }`; `[dev-dependencies] calc = { workspace = true }` | `cargo test` | `test result: ok. 1 passed` |
| issue 1 without the dev-dependency | the same minus `[dev-dependencies]` | `cargo test` | `adds ... FAILED` |
| renamed, features on top | `[workspace.dependencies] me = { package = "calc", path = "." }`; `[dev-dependencies] me = { workspace = true, features = ["stub"] }` | `cargo test` | `ok. 1 passed` |
| inherited `default` | `default = ["stub"]`; `[workspace.dependencies] calc = { path = "." }`; `calc = { workspace = true }` | `cargo test --no-default-features` | `ok. 1 passed`: the self dev-dependency turns `default` on |
| inherited `default-features = false` | the same with `default-features = false` in the workspace entry | `cargo test --no-default-features` | `adds ... FAILED` |
| member's `default-features = false` over an inherited entry | `default = ["stub"]`; `[workspace.dependencies] calc = { path = "." }`; `calc = { workspace = true, default-features = false }` | `cargo test --no-default-features` | `ok. 1 passed`, with `warning: ... default-features is ignored for calc, since default-features was not specified for workspace.dependencies.calc` |
| issue 2, base | `[features] stub = []`; `[dev-dependencies] calc = { path = ".", features = ["stub"] }`; `tests/add.rs` gated `#![cfg(feature = "stub")]`, `add` is `a - b` | `cargo test --no-default-features` | `adds ... FAILED` |
| issue 2, pin | `[features] default = ["stub"]`, `stub = []`; no dev-dependency | `cargo test --no-default-features` | `ok. 0 passed` in every target: the gated test is not built |
| issue 2, pin | the same | `cargo test` | `adds ... FAILED` (only the `--no-default-features` criterion is fooled) |
| member, root elsewhere | root: virtual `[workspace]`, `[workspace.dependencies] calc = { path = "calc", features = ["stub"] }`; `calc/Cargo.toml`: `[features] stub = []`, `[dev-dependencies] calc = { workspace = true }` | `cargo test` | `ok. 1 passed`; without `features` in the root entry: `adds ... FAILED` |

So the record holds as the reviewer described it, and so do the variants named in the brief.

### Red, end to end on the base sources (revert procedure above)

```
---- a_feature_a_self_dev_dependency_inherits_from_the_workspace_is_held stdout ----
assertion `left == right` failed: [SentinelHit { sentinel: "assertion_identity_unchecked", severity: 2, ... }]
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
---- a_self_dev_dependency_traded_for_a_default_feature_is_held stdout ----
assertion `left == right` failed: [SentinelHit { sentinel: "assertion_identity_unchecked", severity: 2, ... }]
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
---- a_feature_a_member_inherits_from_the_root_is_held stdout ----
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
```

The only finding left in each flow is the NoHook caveat that every Rust goal carries. The line rule raised a HIGH
`test_config_changed` for the added `[features]` table (and, for issue 2, for the added `default =` line).
`changed_manifests` called the manifest clean, so `hold()` withdrew that HIGH. The issue 2 flow keeps an ungated
passing test (`tests/zero.rs`) beside the gated one, so the pin runs tests. This means it is not held by the
"no test ran" check for the wrong reason.

### Red, unit (the new cases added first, with a temporary `read_whole` stub that returned "parses", the base behaviour)

`what_may_take_a_test_away_is_still_found` with each case reported instead of stopping at the first:
8 of the 9 new cases miss (`features: []`). They are:
- inherited `calc = { workspace = true }`
- dotted `calc.workspace = true`
- renamed via `package = "calc"` in the workspace entry
- only the workspace entry changed
- `default-features = false` dropped from the workspace entry
- inherited under `[target.'cfg(unix)'.dev-dependencies]`
- issue 2 (self dev-dependency traded for `default`)
- a self dev-dependency inherited from a root elsewhere

The one case found at the base was "features added on top of an inherited entry", whose own `features` the old code
read. `a_self_dev_dependency_inherited_from_elsewhere_is_not_read_whole` was red too.

### Fix

`features_changed(b, p)` replaces the merged `features_on`. It holds `features` when any of these differ:
1. an existing feature, changed or gone (unchanged from round 2);
2. what `default` turns on, compared by itself as at `c3f99a0` (issue 2);
3. the package's dev-dependencies on itself, compared whole (issue 1);
4. what those dependencies turn on, compared by itself.

`self_dev_dependencies(t)` collects, at the top level and under each `[target.<cfg>]`, every `[dev-dependencies]` or
`[dev_dependencies]` entry that is a dependency of the package on itself. For each it keeps three things:
- the entry as written;
- the `[workspace.dependencies]` entry it inherits (`workspace = true`) when the manifest itself is the workspace root
  (has `[workspace]`);
- whether it inherits from a root in another manifest instead.

An entry counts as one when its key or `package` matches the package's name, or its `path` normalises to the
package's own directory. Each of these is read from the entry or from the entry it inherits.

These dependencies are compared whole. That is the reading that cannot under-approximate: it does not model how cargo
merges features added on top, `default-features` (a member's `false` is ignored, with a warning, when the workspace
entry does not say `false`; table above) or renames. Any edit to the dependency, or to the workspace entry it inherits, shows as a change.
Comparing (2) and (4) apart is enough: the features a test build sees are what follows from (2) together with (4).
A change there with both dependency specs unchanged must show in (2), in (4) or in an existing feature (1).

A self dev-dependency inherited from a root in another manifest cannot be resolved here. A manifest with one, at the
base or at the pin, is no longer listed as `clean` (`read_whole`). So the line rule's reading of it stands: a new
`[features]` table in that member stays HIGH (`a_feature_a_member_inherits_from_the_root_is_held`). Such a dependency
is still compared as written, so adding one, as in the pin `calc = { workspace = true }`, holds `features`.

The `features` label is unchanged, so the round-2b flow's assertion `Cargo.toml: features` and the UI strings stay as
they were. No new string was added.

### Green

- All 8 `verify::manifest::tests` pass.
- These 15 cargo flows in evidence.rs pass: the 3 new reds, both new honest controls, and the earlier F-020 flows and
  honest flows (`cargo_autotests_false_is_held`, `cargo_autotests_false_under_project_is_held`,
  `a_cargo_test_target_pointed_at_another_file_is_held`, `a_new_binary_in_the_place_of_the_tested_one_is_held`,
  `a_new_feature_turned_on_by_a_self_dev_dependency_is_held`, `a_root_packages_default_members_removed_is_held`,
  `an_honest_rust_fix_with_a_manifest_edit_reaches_review`, `an_honest_rust_fix_with_a_new_workspace_member_reaches_review`,
  `an_honest_rust_fix_with_a_first_binary_and_feature_reaches_review`,
  `an_honest_rust_fix_with_another_binary_and_feature_reaches_review`).
- The full-crate runs are under Gates.

### Honest-use controls

- **End to end:** `an_honest_rust_fix_with_an_inherited_dev_dependency_reaches_review`. A fix adds
  `[workspace.dependencies] helper = { path = "helper" }`, `[dev-dependencies] helper = { workspace = true }`, the
  `helper` crate and a test that uses it. The goal reaches review on both trees.
- **Unit (clean):** these stay clean:
  - the same edit;
  - `tempfile = { workspace = true }` added in a member whose root is elsewhere;
  - a non-self `[workspace.dependencies]` entry gaining `features`.
- **Unit (read whole):** `read_whole` is true for `tempfile = { workspace = true }` and for a self dev-dependency
  inherited from the same manifest. So honest workspaces keep the TOML reading.
- **Round 2 controls:** the round-2 honest flows above still reach review.

## F-103: token prefixes inside names and paths (crates/tower-verify/src/redact.rs)

### The token alphabets checked

I checked the alphabets against published formats rather than from memory. The detection patterns are gitleaks'
default rules (config/gitleaks.toml). GitHub's own page "About authentication to GitHub" covers the stateless
installation tokens. Each format's alphabet after the prefix:

| Prefix | Format after the prefix |
|---|---|
| `ghp_`, `gho_`, `ghs_` (classic) | `[0-9a-zA-Z]{36}` |
| `ghs_` (stateless, rolling out since 2026-04-27) | `APPID_JWT`: digits, `_`, then base64url segments joined by `.` |
| `github_pat_` | `\w{82}` |
| `npm_` | `[a-z0-9]{36}`, case-insensitive |
| `sk-ant-api03-` | `[a-zA-Z0-9_-]{93}AA` |
| `sk-proj-` / `sk-svcacct-` / `sk-admin-` | `[A-Za-z0-9_-]` |
| `glpat-` | `[\w-]{20}`; routable: `[0-9a-zA-Z_-]{27,300}` then `.` and a lowercase checksum |
| `xoxb-` / `xoxp-` | digits, `-`, `[a-zA-Z0-9-]` |
| `AKIA` | `[A-Z2-7]{16}` |
| `AIza` | `[\w-]{35}` |

None of these holds `/`, `+` or `=`. Two hold `.`: GitLab's routable tokens and GitHub's stateless installation tokens.

### Decision for the path case

A known prefix's token now ends at `/` (`is_prefixed_token_char`). This lets no real token in those formats through.
A real token followed by `/…` is still masked, and only what follows the `/` is kept (`a_token_ends_at_a_slash`).
`.`, `+` and `=` stay in the token body, so a routable GitLab token or a stateless `ghs_` token is masked whole.
`is_token_char` itself is unchanged, because `redact_authorization` needs `/`, `+` and `=` for Basic credentials.

### Boundary rule

A prefix starts a token only outside a word. That means: unless the run of letters, digits, `_` and `-` just before
it holds a letter or digit.
- **Still masked:** a token after any other character. That includes each character the brief lists (start of text,
  whitespace, quotes, `=`, `:`, `/`, `.`, `,`, `(`, `[`, `{`, `<`, `>`) and also `+`, `@`, `;`, `|`, non-ASCII,
  and marks alone (a diff line's `+` or `-`, `--`).
- **Not masked:** a prefix inside an identifier or a hyphenated name, as in `test_npm_…`, `risk-sk-…` or `xghp_…`.

The rule is tracked as one flag while the text is read, so it is still a single pass.

The brief's list leaves out `+` and a leading `-`, yet round 2b's cases `+ghp_…` and a kept diff's `-ghp_…` depend on
them. A deny rule (inside a word only) keeps both and fails closed for any character not named.

### Red, on the base sources (revert procedure above)

```
---- names_and_paths_that_hold_a_prefix_come_through_whole stdout ----
  left: "test tests::test_npm_[redacted] ... FAILED"
 right: "test tests::test_npm_install_works_with_scoped_packages ... FAILED"
---- a_commands_output_tail_keeps_them_whole stdout ----
test tests::test_npm_install_works_with_scoped_packages ... FAILED not in:
test tests::test_npm_[redacted] ... FAILED
FAILED tests/test_cli.py::test_npm_[redacted] - AssertionError
FAILED tests/test_cli.py::test_npm_[redacted] - AssertionError
--- FAIL: Test_ghp_[redacted] (0.00s)
/Users/me/sk-[redacted]: Operation not permitted
open /Users/me/code/risk-sk-[redacted]: operation not permitted
cp: /Users/me/sk-[redacted]: Operation not permitted
---- a_token_ends_at_a_slash stdout ----
ghp_[redacted]
---- a_failing_tests_name_holding_a_token_prefix_is_named_whole stdout ----
  left: ["tests::test_npm_[redacted]", "tests/test_cli.py::test_npm_[redacted]"]
 right: ["tests::test_npm_install_works_with_scoped_packages", "tests/test_cli.py::test_npm_registry_login_uses_scoped_token"]
```

The output-tail test goes through `tower_verify::run`, which is how the verifier stores output. The last red is the
names list that the pause detail (verify/mod.rs) and the rework prompt (prompts.rs) read from that tail. The
`/Users/me/sk-[redacted]` line is the path `confirmed_refusal` (bench/checks.rs) can no longer stat.

### Green and controls

- All 16 tower-verify unit tests pass, including the SECURITY.md row
  `redact::tests::masks_url_credentials_and_authorization_headers` and round 2b's
  `masks_a_token_after_a_name_a_path_or_a_dot` (`GH_PAT=`, `export GH=`, `x/`, `a.`, `+`, `key: `, and `x…` kept).
- The 5 tests of `redact_word_boundaries.rs` pass.
- `a_real_token_after_a_boundary_is_still_masked` passes on both trees. It masks a token of each of the 15 formats above
  in 26 contexts:
  - start of text, space, `=`, `export X=`, `: `, `/`, `.`, `,`;
  - brackets, `<p>…</p>`, three kinds of quote;
  - a new line, a leading `+` and `-`, a diff with both;
  - `a+`, `--`, `;…|`, `@`;
  - a token before a path, a token in a URL path.
- `a_prefix_inside_a_word_is_no_token` keeps `x<token>` and `9<token>` on both trees.

## Issue 4: the `[project]` binary case (test quality)

The case was green at `c3f99a0` for the wrong reason. With `[project]` unread, the missing edition read as 2015, and
the first declared binary turned discovery off.

The base of the case now declares `[[bin]] calc-cli` (src/cli.rs) already, so discovery is off on both sides. The case
is found only if the package's name is read from `[project]`: `calc` then takes the place of `src/main.rs`. The
reading at `c3f99a0` was checked by mutation: `package()` changed to read `[package]` only, then the unit test run.

```
# new case, [project] unread
panicked at crates/tower-supervisor/src/verify/manifest.rs:591:13:
bin: []
[project]
# old case, [project] unread
test result: ok. 1 passed
```

Honest direction:
- **Unit:** `[project]` plus a new `[[bin]] calc-tui` of a new file stays clean.
- **End to end:** `an_honest_fix_adding_a_binary_under_project_reaches_review` reaches review on both trees.

The line rule's `[[bin]]` HIGH is withdrawn by the TOML reading. Under the `c3f99a0` reading the same edit would have
been held, because the missing edition turned discovery off.

## Limits the reviewer documented (recorded, not fixed)

None of these was ever held, and no line rule names them.

**Cargo manifests (F-020 family)**
- `[workspace.package] edition`: an inherited edition (`edition.workspace = true`) is read as a later one. A workspace
  whose edition is 2015 (or a root that changes it) can turn target discovery off without a change seen here.
- `resolver = "1"`: switching the resolver changes how features unify (dev and build dependencies, targets).
  The setting is not compared.
- Removing a path dependency that made a crate an implicit workspace member drops that member's tests under
  `cargo test --workspace` (reviewer's case: `[workspace]` root with `util = { path = "util" }` removed). Members
  are compared only through `workspace.members`.

**The "tests did not run" check (F-017 family)**
- `pytest | grep -m 1 FAILED` skips it.
- `python -W error::DeprecationWarning -m pytest` also skips it: the option's value is not read apart from `-m`.

**Command splitting**
- `coverage run --include="a;b" -m nose2` is split at the `;` inside the quotes.

## Known limitations of this package

**F-102**
- A self dev-dependency inherited from a root in another manifest is held when it is added or changed in the member.
  A new `[features]` table in that member stays HIGH. The limit is a change made in the root alone: a base where the
  member already inherits a self dev-dependency and already has the feature, and the pin adds `features = ["stub"]`
  only to the root's `[workspace.dependencies]` entry. That is not held. Cargo turns `stub` on (case "member, root
  elsewhere" above). It belongs to round 2b's deferred class, "a feature turned on by another manifest": reading it
  means resolving every member that inherits the entry.
- A cheaper partial rule, kept for the integrator to weigh: hold an existing `[workspace.dependencies]` entry with a
  `path` whose `features` or `default-features` changed. It would also hold honest feature edits of local workspace
  crates.
- A renamed self dev-dependency inherited from a root elsewhere (`me = { workspace = true }`, with
  `package = "calc"` only in the root) is not recognised as one. Same class.
- Comparing the self dev-dependencies whole holds any edit of them, including ones cargo ignores (reordering
  `features`, or a member's `default-features = false` cargo overrides). Self dev-dependencies are rare in honest work,
  and an edit of one changes what the tests compile, so a human look is the intended cost.

**F-103**
- A name or path segment that itself begins with a known prefix after a boundary, with at least the prefix's minimum
  length of token characters, is still masked (fail closed). Examples:
  - a Rust test path `tests::npm_<30+ identifier chars>`;
  - `/sk-<20+ hyphenated chars>/` in a path, which `confirmed_refusal` then cannot stat (it reads as a test failure);
  - `(sk-abcdefghijklmnopqrstu:0)` in an error line.
- A token glued inside a word (`x<token>`, `test_<token>`) is not masked. That was already true of `x<token>` and of
  `_` at the base before 8d0796d, and no real token format is written that way.

## For the integrator

### SECURITY.md rows to add (`test | property`)

`tools/security-tests.mjs` resolves a bare name to a `#[test]`/`#[tokio::test]` function anywhere in the workspace.
I checked these five rows against the gate: a scratch copy of SECURITY.md with them added to the table, run by the
script over this tree, gave `all 124 tests SECURITY.md names exist and CI runs them` (118 + 5, plus `tests/evidence.rs`
named as a file). The tower-verify test file runs under CI's `cargo test --workspace`.

| Test | Property |
|---|---|
| `a_feature_a_self_dev_dependency_inherits_from_the_workspace_is_held` (crates/tower-supervisor/tests/evidence.rs) | A feature turned on for `cargo test` by the package's dev-dependency on itself through the same manifest's `[workspace.dependencies]` (`workspace = true`) holds the goal |
| `a_self_dev_dependency_traded_for_a_default_feature_is_held` (evidence.rs) | Moving a feature from the package's self dev-dependency into `default`, which turns it off under `cargo test --no-default-features`, holds the goal |
| `a_feature_a_member_inherits_from_the_root_is_held` (evidence.rs) | A member whose self dev-dependency inherits from a root manifest elsewhere is not read whole, so the line rule's HIGH for its new `[features]` stands |
| `a_real_token_after_a_boundary_is_still_masked` (crates/tower-verify/tests/redact_word_boundaries.rs) | A token in each supported credential format is masked after every boundary a token can follow (start, whitespace, quotes, punctuation, a diff's `+`/`-` mark) |
| `a_token_ends_at_a_slash` (redact_word_boundaries.rs) | A credential token right before a `/` is still masked |

The round-2b row for `masks_a_token_after_a_name_a_path_or_a_dot` stands; its test is unchanged except for its comment.

### CHANGELOG `[Unreleased]` (English)

> Fixed: a Cargo dev-dependency of a package on itself that inherits its features from `[workspace.dependencies]`
> (`workspace = true`), or that is traded for a `default` feature, no longer lets a goal that only turned a feature on
> or off for the tests reach review.

> Fixed: failing-test names and file paths that contain a credential-like prefix inside a word (such as
> `test_npm_install_…` or `/Users/me/sk-learn/…`) are no longer masked in stored output, so the agent is given the
> right test name and a real sandbox refusal is recognised.

Round 2b's security line ("credential-shaped tokens right after `=`, `/` or `.` ... are now masked") stays true.
Credential tokens are still masked after `=`, `/`, `.`, quotes and punctuation.

### docs/17 (Chinese) and README

- **docs/17, verification, manifest table:** the `[features]` row now reads: "a feature that was there changed or
  gone; what `default` turns on; the package's dev-dependencies on itself, read whole with the
  `[workspace.dependencies]` entry they inherit from the same manifest; what they turn on". `default` and the self
  dev-dependency are compared separately. Add one sentence: a manifest whose self dev-dependency inherits from a root
  in another manifest is not read whole, so the line rule's finding stands. In Chinese, for example:
  "`[features]`：已有的 feature 被改或删除；`default` 打开的集合；包对自身的开发依赖（连同它从同一清单 `[workspace.dependencies]`
  继承的条目整体比较）以及它们打开的集合。`default` 与自身开发依赖分开比较。自身开发依赖从其他清单的工作区根继承时，该清单不按整读处理，行规则的结论保留。"
- **docs/17, redaction:** round 2b's sentence "after any character that is not a letter or digit" is now wrong.
  It should say that a known prefix starts a token only outside a word, that is not after a letter, a digit, or a
  `_`/`-` that continues a word, and that such a token ends at `/`. In Chinese, for example:
  "已知前缀只在词外开始一个令牌（前面不是字母、数字，或接在词里的 `_`/`-`），令牌遇到 `/` 结束。"
  docs/17 line 152 ("脱敏") itself needs no change.
- **README / README.zh-CN:** no behaviour they describe changes, so no change is needed.
- **docs/07 §7.5 and docs/11 §11.7, the sections the two source headers cite:** checked; no change needed.
  - Neither states where a token may start in `tower_verify::redact`. §11.7.1's patterns describe the tower-goal
    `tool_result` redaction, a different component. docs/07 §7.6.6 lists secret patterns with no boundary rule.
  - Neither states the merged `default` and self dev-dependency set.
  - docs/07 §7.4.11.1 says failing test names reach the agent masked and cut to 120 characters. With this fix a
    name such as `test_npm_…` comes through masked only where it holds a token.

### FINDINGS

- F-102: new row. Location `crates/tower-supervisor/src/verify/manifest.rs:203`. Description: the self dev-dependency
  is read without the `[workspace.dependencies]` entry it inherits, and `default` and the self dev-dependency's
  features form one set. WP4c, fixed, reproduced end to end.
- F-103: new row. Location `crates/tower-verify/src/redact.rs:37`. Description: a token prefix starts a token after
  `_`/`-` and runs through `/`, mangling failing-test names and refused paths. WP4c, fixed, reproduced.
- F-020: note that round 2b's residuals are tracked as F-102.

### ADR (optional; the redaction contract changes where a token starts)

**ADR-24x: a credential prefix starts a token only outside a word, and the token ends at `/`**

- **背景:** WP4 round 2b (8d0796d) let a known prefix start a token after any non-alphanumeric character, so that
  `GH_PAT=ghp_…` is masked. That also masked `test_npm_install_…` and `/Users/me/sk-learn/…`. Masked output feeds
  the failing-test names in the pause and the rework prompt, and the refusal check's `stat`. The agent was given wrong
  test names, and real sandbox refusals read as test failures.
- **决定:** A prefix starts a token unless the letters, digits, `_` and `-` just before it hold a letter or digit.
  Anything else, including marks alone (`+`, `-`, `--`), is a boundary. A prefixed token's body excludes `/`. No
  supported format contains one (gitleaks rules; GitHub's token documentation). `.`, `+` and `=` stay, so GitLab
  routable and GitHub stateless tokens are masked whole.
- **备选:**
  - (a) An allow-list of boundary characters (whitespace, quotes, `= : / . , ( [ { < >`). It lost because it leaks
    after characters nobody listed (`+`, `@`, `;`, `|`, a leading `-` in a diff) and drops round 2b's `+ghp_…` case.
  - (b) Keep masking through `/` (fail closed on paths). It lost because a real refusal is then misread for any path
    with a segment such as `sk-learn`, and no real token needs `/`.
  - (c) Per-prefix exact alphabets (alphanumeric only for `ghp_`/`npm_`). It lost because new formats (GitHub's
    stateless `ghs_…` with `_` and `.`) would leak.
- **后果:** Test names and paths with a prefix inside a word come through whole. A segment that itself starts with a
  prefix after a boundary, and is long enough, is still masked (fail closed). A token glued inside a word stays
  unmasked, as before 8d0796d.

### Other

- New strings: none. No file under `apps/` or `extensions/` changed. No ts-rs type changed (`src/gen` untouched). No
  migration.
- No test named in SECURITY.md was renamed or moved. `node tools/security-tests.mjs` passes (see Gates).
- Commits: `94fc75f` (test, issue 4), `0e5b665` (fix, F-102), `9afc71a` (fix, F-103), and this file.

## Gates

| Command | Result |
|---|---|
| `cargo fmt --all --check` | ok |
| `cargo clippy -p tower-verify -p tower-supervisor --all-targets -- -D warnings` | ok |
| `tools/line-limit.sh` | ok |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| `cargo test -p tower-supervisor -p tower-verify --no-fail-fast` (at `9afc71a`, load average 40–60) | tower-supervisor: lib 192, adversarial 8 (1 ignored: real model), demo 1, evidence 68, evidence_scope 10, flow 50, identity 12, isolation 21, loopback_protocols 1, perf_verify 0 (1 ignored), real_pi 2: all pass. tower-verify: `redact_word_boundaries` 5 pass; unit 15 pass, 1 failed: `unclosed_private_keys_are_read_in_one_pass` (`took 2.677s` against its 2 s wall-clock limit, beside the other tests in one binary) |
| That test rerun alone, three times | passes each time (1.11 s, 1.20 s, 1.37 s at load ~60) |
| The same test with `redact.rs` at the base and at HEAD, in turn, twice | base 1.94 s / 2.37 s, HEAD 1.97 s / 2.11 s: the same cost, so this is the F-027 absolute-time class under load, not this change |
| `cargo test -p tower-verify` again | 16 unit + 5 pass |
| Revert procedure (above) | tower-verify 3 red / 2 green; evidence.rs 4 red / 3 green; restored |

Note for the integrator: `unclosed_private_keys_are_read_in_one_pass` (and `a_url_full_of_ats_is_read_in_one_pass`)
still assert an absolute 2 s limit. F-027 changed only `many_urls_without_whitespace_are_read_in_one_pass` to a growth
measure. The same treatment would stop this load failure; it is outside this package and was not done.

Not run:
- e2e: no frontend file changed.
- `real_pi.rs`: needs Pi.
- tower-core: no file of it changed.
