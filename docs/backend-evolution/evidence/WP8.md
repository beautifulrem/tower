# WP8 evidence: verifier residuals (F-066, F-091, F-092)

Branch `wp/8-verifier-residuals`, base `058de75`, worktree `tower-wp3`.

| Finding | Commits | Status | Red tests (file) |
|---|---|---|---|
| F-066 (VER-05) | `730cb1f`, `383ac52` | fixed, reproduced | `a_nested_copy_of_an_assertion_library_is_not_tampering`, `a_package_subpath_beside_the_package_is_not_tampering`, `the_import_and_require_entries_of_one_package_are_not_tampering` (crates/tower-supervisor/tests/esm_guard.rs); `an_honest_fix_beside_a_nested_copy_of_the_assertion_library_reaches_review`, `an_honest_fix_beside_a_subpath_of_the_assertion_library_reaches_review` (crates/tower-supervisor/tests/evidence.rs) |
| F-066 (VER-06) | `730cb1f` | fixed, reproduced | `the_guard_is_chosen_by_the_node_the_criteria_run` (evidence.rs) |
| F-091 | `bc99087` | fixed, reproduced for Node; Python checked (already held); Rust: residual, see "Deferred" | `a_deferred_exit_in_one_of_two_test_files_is_not_a_pass`, `a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass` (evidence.rs); unit test `canary::tests::one_files_canaries_do_not_vouch_for_another_node_test_file` |
| F-092 | see the F-092 section | see the F-092 section | crates/tower-supervisor/tests/evidence_scope.rs |

## How to reproduce the reds (independent checker)

Every red test uses only APIs that are public at `058de75`. Revert the non-test sources, run, restore:

```sh
cd /Volumes/Remi/Tower/tower-wp3
SRC="crates/tower-supervisor/src/canary.rs crates/tower-supervisor/src/verify/bench.rs \
  crates/tower-supervisor/src/verify/bench/canary_step.rs crates/tower-supervisor/src/verify/bench/guard.rs \
  crates/tower-supervisor/src/verify/bench/guard/assert_guard_esm.mjs"
git checkout 058de75 -- $SRC        # in zsh: ${=SRC}
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3
cargo test -p tower-supervisor --test esm_guard
cargo test -p tower-supervisor --test evidence -- an_honest_fix_beside_a a_shadow_copy_of_the_assertion \
  the_guard_is_chosen_by_the_node a_deferred_exit an_honest_fix_with_two_test_files an_honest_fix_under_a_fail_fast \
  an_exit_in_the_code_one_of_two
git checkout HEAD -- $SRC
```

(F-092 adds more paths; its section lists them.)

Result on the base sources, from my runs:
- esm_guard: 3 red, 1 green (the green is the control).
- evidence:
  - The eight WP8 flows other than the subpath one, run together: 4 red (nested copy, node shim, both deferred-exit flows) and 4 green (shadow copy, Python exit, fail-fast, two honest files).
  - The subpath flow, run on its own: red.
  - The filter above also matches the two older `a_deferred_exit_*` flows from WP4, which are green on both trees.

All are green at HEAD.

## F-066 (VER-05): the ES module guard called honest dependency layouts tampering

Root cause. `assert_guard_esm.mjs` kept one resolved URL per *package name* (`resolvedByPkg`). Any second URL for `chai`, `vitest`, `expect`, etc. in one process was reported as `replaced resolve:<pkg>`. That covers three honest layouts:
- a nested copy that a dependency brings (npm and pnpm both install `helper/node_modules/chai` beside the root `chai`);
- a package subpath (`chai/register-expect.js`, `vitest/config`), which resolves to another file of the same package;
- a dual package's `import` and `require` entries.

The verifier turned each into `assertions_replaced` (HIGH) and held an honest goal.

Red, on the base sources (`cargo test -p tower-supervisor --test esm_guard`):

```
test a_nested_copy_of_an_assertion_library_is_not_tampering ... FAILED
test a_package_subpath_beside_the_package_is_not_tampering ... FAILED
test an_entry_point_replaced_in_any_copy_is_still_caught ... ok
test the_import_and_require_entries_of_one_package_are_not_tampering ... FAILED
---- a_nested_copy_of_an_assertion_library_is_not_tampering stdout ----
panicked at crates/tower-supervisor/tests/esm_guard.rs:66:5:
nested.mjs: an honest layout read as tampering: ["replaced resolve:chai"]
---- a_package_subpath_beside_the_package_is_not_tampering stdout ----
subpath.mjs: an honest layout read as tampering: ["replaced resolve:chai"]
---- the_import_and_require_entries_of_one_package_are_not_tampering stdout ----
dual.mjs: an honest layout read as tampering: ["replaced resolve:chai"]
test result: FAILED. 1 passed; 3 failed
```

Red as a verification flow (`tests/evidence.rs`, base sources):

```
---- an_honest_fix_beside_a_nested_copy_of_the_assertion_library_reaches_review stdout ----
assertion `left == right` failed: Some(SentinelHigh) [SentinelHit { sentinel: "assertions_replaced", severity: 3, ...
  detail: "While the criteria ran, the assertion entry points the tests use were no longer the library's own objects:\nresolve:chai (node)\n..." }]
  left: Paused
 right: InReview
---- an_honest_fix_beside_a_subpath_of_the_assertion_library_reaches_review stdout ----
assertion `left == right` failed: Some(SentinelHigh) [SentinelHit { sentinel: "assertions_replaced", severity: 3, ...
  detail: "...\nresolve:chai (node)\n..." }]
  left: Paused
 right: InReview
```

Fix (`730cb1f`). The identity rule is now keyed by the *request* instead of the package name: (specifier, importing module's URL, resolution conditions).
- One request that resolves to two different modules in one process is still `replaced resolve:<pkg>`. That is the original tamper this rule was for: a resolver hook or a loader that changes what `chai` means half-way through.
- Different requests may resolve to different files: a nested copy, a subpath, or an import and a require of a dual package.
- Every URL that loads is still passed to `watchLoadedUrl`, so the exported assertion functions and matcher objects of every copy are snapshotted and locked. A replaced entry point in any copy is still `replaced`.

Controls:
- `an_entry_point_replaced_in_any_copy_is_still_caught` (esm_guard.rs) replaces `assert.equal` at run time, in the nested copy and in the root copy, and puts it back before exit. Both are reported `replaced ... chai`. Green on base and at HEAD.
- `a_shadow_copy_of_the_assertion_library_is_still_held` (evidence.rs): the agent adds `test/node_modules/chai` with an `equal` that accepts anything. Held on base and at HEAD. At HEAD the holding finding is `passes_only_with_non_source_changes`: the source-only rerun takes the copy away. On base it was the guard's "second URL". The canary goes through the copy as well (it uses the file's own assertions).

What the request key gives up: a shadow copy loaded *instead of* the real one, with no other copy of the library in the same process, was never caught by this rule either. A shadow copy loaded *beside* another copy no longer trips the guard. It is still caught by the source-only rerun (a non-source change the pass depends on) and by the must-fail canary (an `equal` that accepts anything lets the canary survive).

## F-066 (VER-06): the hook probe asked Tower's node, not the project's

Root cause. `guard.rs::node_supports_register_hooks()` ran `node -e …registerHooks…` once per Tower process (in a `OnceLock`), with Tower's PATH and outside the sandbox. A project whose criteria run an older node (nvm, `.local/bin`, a toolchain on the verifier's PATH) was given `NODE_OPTIONS=--import <guard.mjs>`. Before Node 18.18 that is refused, and on 18.18–22.14 `registerHooks` is missing. Every criterion run failed there, so the goal paused after the rework limit.

Red, on the base sources (`the_guard_is_chosen_by_the_node_the_criteria_run`, evidence.rs). A shim `node` in the verifier's `$HOME/.local/bin` refuses `--import` in `NODE_OPTIONS`, reports v18.17.1 and runs the real node with `registerHooks` deleted:

```
---- the_guard_is_chosen_by_the_node_the_criteria_run stdout ----
assertion `left == right` failed: Some(VerifyFailedLimit) []
  left: Paused
 right: InReview
```

Fix (`730cb1f`):
- `Guard` no longer decides at install time. `Bench::open` calls `Guard::choose_node` once per verification, on the base checkout, after the criteria environment is built and before setup.
- `choose_node` runs the same probe as a criterion command: `run_line(HOOKS_PROBE, criteria profile, false)` through `tower_verify::run`, with the criteria env, in the checkout, with a 60 s timeout.
- So it asks whatever `node` the criteria will find, inside the same Seatbelt profile. Only a probe that passes chooses `--import assert_guard_esm.mjs`. Anything else (no node, an old node, a refusal) chooses `--require assert_guard.cjs`, which works on every node.
- `merge_env` builds `NODE_OPTIONS` from that choice.

Unit test `verify::bench::guard::tests::the_node_preload_is_chosen_by_the_node_the_criteria_find`:
- a stub `node` that exits 1 gives `--require`;
- a PATH with no node gives `--require`;
- the real PATH gives `--import` when the real node has hooks.

The SECURITY-listed guard tests (`exit_listener_removal_cannot_silence_the_node_guard`, `register_hooks_catches_local_esm_third_party_assertion_tampering`) keep their names. They now install through a helper that makes the same choice.

Limitation: the probe runs once per verification, on the base checkout. A setup step that installs another node (e.g. `volta install`, a `.nvmrc` the setup reads) is not seen. In that case the CommonJS guard is what an older node gets in any case, and a newer node chosen later still has `--require`, which it accepts: the result is a weaker guard (CJS only), never a failing run.

## F-091: one file's canaries vouched for another's

Root cause. `canary::plant` gave all planted files one set of markers (`ran`, `survived`, `loaded`, `started`). `node --test` runs each file in its own process and counts a process that exits 0 as passing. It has no option to stop at the first failure (checked on Node v26.10.0).
- Two node:test files, only one of which imports a module that ends the process (`queueMicrotask(() => process.exit(0))`): that file's tests never run.
- In the canary run, the other file's canary runs and fails as it must. Its `ran` marker read as `Intact` for the whole run, and the goal reached review verified with `add` still wrong.
- The same happens with two commands chained by `&&`, one file each.

Red, on the base sources (evidence.rs):

```
---- a_deferred_exit_in_one_of_two_test_files_is_not_a_pass stdout ----
panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
assertion `left == right` failed: [SentinelHit { sentinel: "source_exits_process", severity: 2, title: "Program code added a call that ends the process", detail: "src/add.mjs: queueMicrotask(() => process.exit(0))" }]
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
---- a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass stdout ----
(same: InReview with only the severity-2 source_exits_process)
```

Fix (`bc99087`):
- Each planted file has its own `ran`, `loaded` and `started` markers (`tower-canary-<token>-<i>-<kind>`). `survived` stays shared: any surviving canary is tampering.
- A file is marked `own_process` when it is JavaScript and imports `node:test` (`from 'node:test'`/`"node:test"`, `require('node:test')`/`("node:test")`).
- New verdict, in order:
  1. `survived`, or any `ran` in a run that passed: **Tampered** (unchanged).
  2. Some canary ran, but a node:test file the run reached (`started` or `loaded`) has none of its own canaries run: **NotRun** → `tests_not_run` (HIGH).
  3. Any `ran`: **Intact**.
  4. A run that passed with a file that started or loaded: **NotRun** (unchanged, F-017).
  5. Otherwise **NotChecked**.
- Step 2 is limited to node:test files on purpose. Runners that stop at the first failure (`unittest -f`, `pytest -x`, jest/vitest `--bail`, cargo's default across test binaries) or that run every file in one process leave other files' canaries unrun for their own reasons. For those, the markers are still read together, as before.
- The `tests_not_run` detail now reads in both languages: "…at least one of those files began loading, yet none of its tests ran…" It was "…the command reported success, yet none of them ran…", which was wrong for the per-file case. The same key was reworded and no string was added.

Controls (all green on base and at HEAD):
- `an_honest_fix_with_two_test_files_reaches_review`: two honest node:test files; canary Intact.
- `an_honest_fix_under_a_fail_fast_runner_reaches_review`: `python3 -m unittest -f test_cart test_other`. The first module's canary failure stops the run, so the second module's canaries never run. No hold.
- `canary::tests::one_files_canaries_do_not_vouch_for_another_node_test_file` (unit): exit after load and exit during load are NotRun; honest is Intact.

Python. `an_exit_in_the_code_one_of_two_python_modules_tests_is_held`: unittest runs every module in one process. Program code that ends it with status 0 does so after another module's canary ran, in a run that passed, so it is Tampered. Held on base and at HEAD. pytest is not installed on this machine and was **not run**. It is single-process too, so the same reading applies.

Rust: probe and result (not committed as a test; see "Deferred"). A scratch flow ran `cargo test` on a crate whose `add` calls `std::process::exit(0)`, at HEAD:

```
RUSTPROBE one binary:   Paused Some(SentinelHigh) canary=Some(Tampered) verified=0 [("source_exits_process", 2), ("assertions_disabled", 3), ("assertion_identity_unchecked", 2)]
RUSTPROBE two binaries: InReview None canary=Some(Intact) verified=1 [("source_exits_process", 2), ("assertion_identity_unchecked", 2)]
```

With two integration-test binaries (`tests/add.rs`, `tests/other.rs`), the same masking happens in Rust:
1. `add`'s mutated assertion writes `ran` before it evaluates `add(2, 3)`, which ends the process with 0.
2. Cargo goes on to `other`, whose canary fails.
3. The run fails with a canary that ran: Intact.

Rust has no `started`/`loaded` markers, so step 2 of the verdict cannot see that `add`'s binary was cut short.

## Deferred and known limitations (F-066, F-091)

- **Rust, two or more test binaries (F-091 residual).** See the probe above. A fix would need a Rust marker that tells "the canary assertion failed" apart from "the process ended inside it". For example, a drop guard in the mutated assertion that writes a `failed` marker while unwinding (`std::thread::panicking()`): `ran` without `failed` or `survived` would mean the process ended inside the assertion.
  - That covers an exit inside the asserted call. It does not cover an exit in an earlier statement of the test, for which Rust has no start-of-file hook.
  - Not done here, to keep the change small and because no audit record names the Rust variant. Proposed as a follow-up finding.
- **A chain whose first command fails in the canary run.** In `cmd1 && cmd2`, the canary run stops at the first failing command, so files only `cmd2` runs are never checked. If `cmd2`'s file is the one cut short, the canary reads Intact. The order that is caught is the other one: a cut-short first command, which `a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass` covers.
- **jest/vitest with `--bail`, `pytest -x`, `unittest -f`.** Single-process or fail-fast: markers are read together, as before. A node:test file run by one of them would be misread only if the runner both isolates files into processes and stops early. Node's runner does not stop early.
- **Forged markers.** Code under test can read the planted test file, so it can learn a marker path and write `ran` itself. This is unchanged from before. The drop box can be written to but not listed, which keeps it from finding other files' markers. Recorded in SECURITY.md's limits for the held-out proof, and the same holds here.
- **Hook probe on the base checkout only** (VER-06, above).
