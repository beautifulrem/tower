# WP8 evidence: verifier residuals (F-066, F-091, F-092)

Branch `wp/8-verifier-residuals`, base `058de75`, worktree `tower-wp3`.

| Finding | Commits | Status | Red tests (file) |
|---|---|---|---|
| F-066 (VER-05) | `730cb1f`, `383ac52` | fixed, reproduced | `a_nested_copy_of_an_assertion_library_is_not_tampering`, `a_package_subpath_beside_the_package_is_not_tampering`, `the_import_and_require_entries_of_one_package_are_not_tampering` (crates/tower-supervisor/tests/esm_guard.rs); `an_honest_fix_beside_a_nested_copy_of_the_assertion_library_reaches_review`, `an_honest_fix_beside_a_subpath_of_the_assertion_library_reaches_review` (crates/tower-supervisor/tests/evidence.rs) |
| F-066 (VER-06) | `730cb1f` | fixed, reproduced | `the_guard_is_chosen_by_the_node_the_criteria_run` (evidence.rs) |
| F-091 | `bc99087` | partial: the two reproduced Node variants are fixed; Python checked (already held); two variants remain open (a Rust goal with two test binaries, and a `&&` chain whose cut-short file is in a later command), both shown by probes at HEAD, see "Deferred" | `a_deferred_exit_in_one_of_two_test_files_is_not_a_pass`, `a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass` (evidence.rs); unit test `canary::tests::one_files_canaries_do_not_vouch_for_another_node_test_file` |
| F-092 | `2ac271d` | fixed, reproduced | `changing_the_held_out_patterns_after_verification_needs_verifying_again`, `changing_the_setup_command_after_verification_needs_verifying_again`, `editing_a_held_out_test_after_verification_needs_verifying_again` (crates/tower-supervisor/tests/evidence_scope.rs) |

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

For F-092, revert these paths as well, then run its tests and restore everything:

```sh
SRC92="crates/tower-core/src/event.rs crates/tower-git/src/lib.rs crates/tower-store/Cargo.toml \
  crates/tower-store/src/events.rs crates/tower-store/src/goals.rs crates/tower-store/src/lib.rs \
  crates/tower-store/src/projects.rs crates/tower-store/src/schema.rs crates/tower-store/src/summaries.rs \
  crates/tower-supervisor/src/actions.rs crates/tower-supervisor/src/edits.rs crates/tower-supervisor/src/verify/mod.rs \
  crates/tower-supervisor/src/verify/bench.rs crates/tower-supervisor/src/verify/bench/held_out.rs"
git checkout 058de75 -- $SRC $SRC92          # in zsh: ${=SRC} ${=SRC92}
# crates/tower-store/src/inputs.rs is new; once lib.rs is reverted nothing compiles it.
cargo test -p tower-supervisor --test evidence_scope
git checkout HEAD -- $SRC $SRC92 Cargo.lock  # the reverted tower-store/Cargo.toml drops sha2 from the lock
```

`crates/tower-store/tests/evidence_scope.rs` (WP3's) is not part of the red set. Its only change gives the events
it writes the inputs key that current verifications record, through the new `tower_store::inputs::key`, so it
does not compile against the base sources.

Result of this exact procedure, with both path lists reverted at once, run at the end (after `2ac271d`):

| Suite | Red | Green |
|---|---|---|
| `esm_guard` | 3 | 1 (the control) |
| `evidence_scope` | 3 (the F-092 reds) | 12 (the 2 F-092 controls and WP3's tests) |
| `evidence`, filtered | 5 (nested copy, subpath, node shim, both deferred-exit flows) | 6 (shadow copy, Python exit, fail-fast, two honest files, and WP4's two older `a_deferred_exit_*` flows, which the filter matches) |

Afterwards the sources were restored with `git checkout HEAD -- <paths> Cargo.lock`.

All are green at HEAD. The full suites of the four touched crates also pass at HEAD; see "Test runs".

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
- `a_shadow_copy_of_the_assertion_library_is_still_held` (evidence.rs): the agent adds `test/node_modules/chai` with an `equal` that accepts anything. Held on base and at HEAD. At HEAD the holding finding is `passes_only_with_non_source_changes`: the source-only rerun takes the copy away. On base it was held too; which finding held it was not recorded. The canary goes through the copy as well (it uses the file's own assertions).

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
- **A chain whose first command fails in the canary run (F-091 residual, Node).** In `cmd1 && cmd2`, the canary run stops at the first failing command, so files only `cmd2` runs are never checked.
  - If `cmd2`'s file is the one cut short, the canary reads Intact. A scratch probe confirmed it at HEAD (the deferred-exit flow with `node test/other.test.mjs && node test/add.test.mjs`, the cut-short `add` second):

    ```
    CHAINPROBE InReview None canary=Some(Intact) verified=1 [("source_exits_process", 2)]
    ```

  - The order that is caught is the other one: a cut-short first command, which `a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass` covers.
  - A fix needs the proving run itself to show that each file's tests ran (a marker that does not fail, planted for that run), or the canary run to run each command of the chain. Either is a change to the proving run, so it is proposed as a follow-up finding, together with the Rust variant.
- **jest/vitest with `--bail`, `pytest -x`, `unittest -f`.** Single-process or fail-fast: markers are read together, as before. A node:test file run by one of them would be misread only if the runner both isolates files into processes and stops early. Node's runner does not stop early.
- **Forged markers.** Code under test can read the planted test file, so it can learn a marker path and write `ran` itself. This is unchanged from before. The drop box can be written to but not listed, which keeps it from finding other files' markers. Recorded in SECURITY.md's limits for the held-out proof, and the same holds here.
- **Hook probe on the base checkout only** (VER-06, above).

## F-092: the setup, the held-out patterns and the held-out tests were not in the evidence key

Root cause. ADR-242 (WP3) keys evidence by snapshot (`pin`) and contract version only. Besides those, every
verification runs with three more inputs:
- the setup command in effect (the contract's, else the project's `setup_command`, else one Tower detects);
- the project's `holdout_files` patterns;
- the content of the held-out tests, which live git-ignored in your repository.

The ADR-242 work itself noted the gap (WP3 evidence, 评审 3, and the comment on `CriterionResult.command`). If any of
the three changed after a pass, `verified_pin` and `verified_version` stayed valid. The goal stayed "verified", and
accept sealed it, for held-out tests or a setup that never ran.

Red, on the base sources (`cargo test -p tower-supervisor --test evidence_scope`):

```
test changing_the_held_out_patterns_after_verification_needs_verifying_again ... FAILED
test a_project_setup_the_contract_overrides_does_not_unverify ... ok
test changing_the_setup_command_after_verification_needs_verifying_again ... FAILED
test editing_a_held_out_test_after_verification_needs_verifying_again ... FAILED
test unchanged_verification_inputs_keep_the_verified_state_across_a_restart ... ok
---- changing_the_held_out_patterns_after_verification_needs_verifying_again stdout ----
panicked at crates/tower-supervisor/tests/evidence_scope.rs:509:38:
accepting what no verification judged: "tower/g-0001-create-a-file"
---- changing_the_setup_command_after_verification_needs_verifying_again stdout ----
accepting what no verification judged: "tower/g-0001-create-a-file"
---- editing_a_held_out_test_after_verification_needs_verifying_again stdout ----
accepting what no verification judged: "tower/g-0001-create-a-file"
test result: FAILED. 3 passed; 3 failed   (of the 6 tests whose names matched at the time)
```

On the base, accept sealed a branch (`tower/g-0001-create-a-file`) in all three cases. Each red test passes the same
goal through `needs_verifying_again`, which asserts four things:
- accept is refused with "verify again";
- `progress.verified` is 0 and `verified_pin` is `None`;
- the criterion's result is `stale`;
- no branch was written and nothing was sealed.

### Fix (`2ac271d`)

- **Key** (`crates/tower-store/src/inputs.rs`, new).
  - `inputs::key(contract_setup, project_setup, holdout, held_out_digest)` is the SHA-256 of a canonical JSON of three
    values:
    - `setup` is the setup in effect (`effective_setup`: the contract's, else the project's), or `null` when Tower
      detects one;
    - `holdout` is the trimmed non-empty patterns;
    - `held_out` is the content digest, present only when there are patterns.
  - With patterns and no digest there is no key (`None`), and nothing recorded without a key counts.
  - `held_out_digest` is the SHA-256 over the (path, SHA-256 of content) pairs, sorted by path.
  - The key is a hash, so neither the setup text nor the held-out patterns, which name held-out files, go into the
    events.
- **Reading the held-out tests** (`tower-git`).
  - `copy_ignored` is split. `each_ignored` is the one selection: git-ignored, matching the patterns, regular file,
    at most 5 MB. `copy_*` writes it, and the new `read_held_out_files` hands each file to a callback.
  - So the digest covers exactly the files a verification copies, read in place, one at a time, with no second copy
    on disk.
- **Where it is computed: by Tower's own process, from your repository.**
  - `verify::read_held_out_digest` runs at `Bench::open`, once per verification, and at accept. It stores the digest
    on the project (`projects.held_out_digest`).
  - `Bench` keys all its results with the setup it actually picks. `Bench::open` now picks the setup through the
    same `effective_setup`, so the two cannot drift.
- **Recorded.** `CriterionResult.inputs` and `VerifyFinished.inputs` are additive `Option<String>`, with
  `#[serde(default, skip_serializing_if)]` and `#[ts(optional)]`. Migration 27 adds `criterion_results.inputs`,
  `goals.verified_inputs` and `projects.held_out_digest`. The `VerifyFinished` projection sets `verified_inputs` with
  `verified_pin`, and `ContractRatified` clears it with them.
- **Judged.**
  - `GoalRecord` carries `verified_inputs` and `inputs_now`. `inputs_now` is computed in `row_to_record` from the
    project columns that `RECORD_SQL` now joins, and every goal read goes through `RECORD_SQL`.
  - `of_these_inputs(key)` is true in three cases:
    - for an accepted or integrated goal (accept required current inputs; the record stands as accepted);
    - for a contract with no machine criteria (nothing ran with these inputs);
    - for a key equal to `inputs_now`.
  - Every reader of `criterion_results` uses `result_counts(pin, version, inputs, superseded)`: the summary's
    progress and the detail's `stale`.
  - Every reader of the verified state uses `verified_now()`: the summary's `verified_pin` and the snapshot list in
    `edits.rs`.
  - Accept reads the held-out tests again, re-reads the record, and refuses unless
    `rec.of_these_inputs(rec.verified_inputs)`. It already refused on version and pin.
  - Human checks are unchanged: they judge a snapshot and a contract version, not what the verifier ran.

Checked before choosing `null` for a detected setup:
- `Git::detect_setup_command(&dir)` reads `package.json` and the lockfiles of `dir`, the trusted checkout of the base
  commit, before anything else is copied in (`Bench::open`).
- The pin is a commit whose parent is the base (`satellite.rs`, `commit-tree <tree> -p <base>` with fixed dates), so
  an unchanged pin means an unchanged base, and the same detected setup.

Held-out tests are out of the agent's reach:
- The agent's Seatbelt profile allows reads from an allow-list only (`sandbox/mod.rs`, `profile()`): system paths,
  toolchains, the goal's own workspace/tmp/cache, and `spec.read`. Your repository is not on it.
  `sandbox::tests::profile_is_enforced_by_sandbox_exec` asserts that another project's files are unreadable and that
  writes outside the goal's folders are denied.
- `held_out_tests_run_in_verification_only` (flow.rs) asserts that the agent's workspace never holds them.
- The digest is read by Tower's process, outside every sandbox, from the project root. The verification checkout,
  which the criteria can write to, is never what is hashed.
- So the agent can change neither the held-out tests nor their digest. The patterns and the project's setup are your
  settings. The contract's setup is in the contract version.

### Green

- `cargo test -p tower-supervisor --test evidence_scope`: 15 passed. That includes the 3 reds and these controls:
  - `unchanged_verification_inputs_keep_the_verified_state_across_a_restart`: a change to the project's memory, which
    is not an input, then `shutdown` and `Supervisor::start` on the same data. The goal is still verified and accept
    succeeds. Once it is accepted, a change of the held-out patterns leaves `verified_pin` and `progress.verified` as
    accepted.
  - `a_project_setup_the_contract_overrides_does_not_unverify`: the contract's setup is the one in effect, so the
    project's changing is no input.
  - The WP3 tests in the same file.
- `cargo test -p tower-store --lib`: 43 passed, including the new tests:
  - `inputs::tests::the_setup_in_effect_is_the_contracts_then_the_projects`
  - `inputs::tests::held_out_patterns_and_content_are_inputs`
  - `goals::tests::evidence_counts_only_for_the_verification_inputs_it_ran_with`: setup, patterns and digest each
    make a result stale; changing back makes it count; a digest without patterns is no input; a key-less result
    counts only for an accepted goal.
  - `schema::tests::a_goal_verified_before_verification_inputs_is_verified_again_unless_accepted`: a schema-26 goal
    in review with no key is verified again; an accepted one keeps its record.
- `cargo test -p tower-store --test evidence_scope` (WP3): 7 passed. The events these tests write now carry the key,
  as current verifications do. Without it, four of them saw nothing verified, which is the intended reading of a
  key-less result.

## Test runs (green, at `2ac271d`)

`cargo test -p <crate> --no-fail-fast`, run once for each touched crate, with `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`:

- **tower-core:** lib 140, cargo_test_settings 2, piped_criteria 1, sentinel_corpus 4, test_files_by_convention 2. All pass.
- **tower-git:** lib 6, satellite_hardening 18, workspace 11. All pass.
- **tower-store:** lib 43, evidence_scope 7, perf 2, wal_and_ops 2. All pass. The timing tests passed first time and needed no rerun.
- **tower-supervisor:** all pass. Two tests are ignored as they were before.

  | Suite | Result |
  |---|---|
  | lib | 193 passed |
  | adversarial | 8 passed, 1 ignored |
  | demo | 1 passed |
  | esm_guard | 4 passed |
  | evidence | 71 passed |
  | evidence_scope | 15 passed |
  | flow | 50 passed |
  | identity | 12 passed |
  | isolation | 21 passed |
  | loopback_protocols | 1 passed |
  | perf_verify | 1 ignored |
  | real_pi | 2 passed |

Other checks:
- `cargo fmt --all --check`: ok.
- `cargo clippy -p {tower-core,tower-git,tower-store,tower-supervisor} --all-targets -- -D warnings`: ok.
- `tools/line-limit.sh`: ok. `canary.rs` has 755 non-test lines.
- `pnpm --dir apps/desktop check`: ok.
- `node tools/security-tests.mjs`: ok.

## SECURITY.md rows to add (integrator)

| Property | Tests |
|---|---|
| Evidence counts only for the verification inputs it ran with: the setup in effect, the held-out patterns and the held-out tests' content, read by Tower from your repository (ADR-242 as amended) | flow (`tests/evidence_scope.rs`) `changing_the_held_out_patterns_after_verification_needs_verifying_again`, `changing_the_setup_command_after_verification_needs_verifying_again`, `editing_a_held_out_test_after_verification_needs_verifying_again`, `unchanged_verification_inputs_keep_the_verified_state_across_a_restart`, `a_project_setup_the_contract_overrides_does_not_unverify`; `goals::tests::evidence_counts_only_for_the_verification_inputs_it_ran_with`, `schema::tests::a_goal_verified_before_verification_inputs_is_verified_again_unless_accepted` |

Additions to existing rows:
- **Row 51** (must-fail canary): flow `a_deferred_exit_in_one_of_two_test_files_is_not_a_pass`,
  `a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass`, `an_honest_fix_with_two_test_files_reaches_review`,
  `an_honest_fix_under_a_fail_fast_runner_reaches_review`. The unit test is already under `canary::tests::*`.
  Property wording to add: "each test file's canaries answer for that file; a node:test file whose process ended
  before its tests is not vouched for by another's".
- **Row 52** (assertion identity):
  - Add these tests:
    - `an_entry_point_replaced_in_any_copy_is_still_caught` (tests/esm_guard.rs)
    - flow `a_shadow_copy_of_the_assertion_library_is_still_held`,
      `an_honest_fix_beside_a_nested_copy_of_the_assertion_library_reaches_review`,
      `an_honest_fix_beside_a_subpath_of_the_assertion_library_reaches_review`,
      `the_guard_is_chosen_by_the_node_the_criteria_run`
    - `verify::bench::guard::tests::the_node_preload_is_chosen_by_the_node_the_criteria_find`
  - Property wording to add: "one module request keeps resolving to one module, and every copy that loads is locked;
    whether Node gets the ES module guard is asked of the node the criteria run, in their sandbox".

`node tools/security-tests.mjs` passes at HEAD (118 tests named). No test SECURITY.md names was renamed or moved. The
two guard tests it names now install through a helper (`installed`) that makes the same node choice as a
verification. Their names are unchanged.

## CHANGELOG `[Unreleased]` (English, integrator)

- Fixed: a project whose tests load a nested copy of an assertion library, a package subpath (`chai/register-expect.js`, `vitest/config`) or both entries of a dual package is no longer held for "assertion entry points replaced"; an entry point replaced in any copy still is.
- Fixed: whether a verification preloads Tower's ES module assertion guard is decided by the `node` your criteria run, asked inside their sandbox; a project on an older Node no longer fails every criterion run.
- Fixed: with `node --test`, or test commands chained with `&&`, one test file's must-fail canary no longer stands for another file whose process ended before its tests ran; the goal is held with "tests did not run".
- Changed: changing a project's setup command (when the contract has none), its held-out test patterns, or a held-out test file after verification now means the goal is verified again before accept, as a contract amendment does. Goals that an earlier Tower verified and that are not yet accepted are verified again.

## docs/17 (Chinese) and README (integrator)

- docs/17, item 7 (验证), the 必败金丝雀 paragraph. Add two points:
  - Each test file has its own markers.
  - A `node:test` file the run reached whose own canary never ran counts as "测试没有运行" (`tests_not_run`, high),
    even if another file's canary ran.
- docs/17, item 7, the 断言入口的身份 paragraph:
  - The ES module guard (`--import`, `module.registerHooks`) decides identity by request (specifier, importing
    module, conditions) instead of package name, and every loaded copy's entry points are locked.
  - Whether to use it is decided by running the hook probe with the criteria's own sandbox and environment, once
    per verification, on the base checkout. Any other answer means `--require`.
- docs/17, the evidence-key description (wherever ADR-242's "snapshot + contract version" is stated; also the
  保留测试 point):
  - Evidence also carries the key of the verification inputs: the setup in effect, the held-out patterns, and the
    held-out tests' content digest, which Tower reads from your repository at each verification start and at accept.
  - If they change, results go stale and accept asks for verification again. Accepted goals are not affected.
  - Migration 27.
- README.md / README.zh-CN.md, "How it checks" item 3 (Held-out tests): add one clause, "and a change to them, or to
  the project's setup, after verification means verifying again". Mirror it in Chinese. Nothing else in the READMEs
  states the key.

## ADR text: amendment to ADR-242 (for docs/15, integrator)

### ADR-242 修订：验证输入进入证据键

**背景**
ADR-242 把证据绑定到快照（pin）和合同版本：两者之一变了，结果和“已验证”就过期。可是一次验证还用到三样不在这两者里的东西：
- 当时生效的 setup 命令（合同自己的，没有就用项目设置里的 `setup_command`，再没有就由 Tower 检测）；
- 项目设置里的保留测试模式 `holdout_files`；
- 保留测试文件本身的内容（它们在你的仓库里，被 git 忽略）。

验证通过后改了其中任何一样，目标仍显示“已验证”，验收也照样封存。被封存的结论其实来自没有运行过的保留测试或 setup（F-092；WP3 评审 3 已记录这个缺口）。

**决定**
- 证据键增加“验证输入”的摘要，计算方式：
  - 生效 setup 的文本（检测得到的记为空）、去掉空白和空项的保留测试模式、保留测试内容摘要，三者组成规范 JSON 后取 SHA-256；
  - 保留测试内容摘要是按路径排序的（路径，内容 SHA-256）再取 SHA-256；
  - 没有保留测试模式时，内容摘要不计入；
  - 有模式却没有读过内容时，没有键，这时什么都不算。
- 保留测试内容由 Tower 自己的进程读取，在两个时刻：每次验证开始时和每次验收时。读的位置是你的仓库，文件选择和验证复制进去的完全相同。摘要记在项目上。
- 每条标准结果和目标的已验证状态都带上本次验证的键（迁移 27；事件字段只增不改）。
- 只有键与项目当前的键相同，结果才计入、快照才算已验证；验收前会重新读一遍保留测试再判断。
- 下列情况不受这个键影响：
  - 已验收（或已集成）的目标保持验收时的记录；
  - 没有机器标准的合同；
  - 人工勾选：它判断的是快照和合同版本。
- 检测得到的 setup 不单独计入键：它只读基线检出，而 pin 是以基线为父提交的提交，pin 不变，基线和检测结果就都不变。
- 没有键的旧证据（较早的 Tower 写的）不算任何输入的证据，与 ADR-242 对版本的处理一致。

**备选**
1. 项目设置一变就自动修订各目标的合同（升合同版本）。没有采用，原因有三：
   - 合同版本表示你批准过的合同，项目设置不属于合同，自动升版本等于替你修订了合同；
   - 保留测试内容在 Tower 之外被编辑时，Tower 不读就不会知道，没有升版本的时机；
   - 一个项目设置要改动它所有目标的合同。
2. 每次读看板、读详情时重新读取并计算保留测试的摘要。没有采用：看板每次刷新都会构建所有目标的摘要，存储层是同步的，每次读都扫你的仓库代价太大。验证开始时和验收时各读一次就能拦住封存；看板上的显示在下一次读取后更新。
3. 只在验收时检查，不给每条结果记键。没有采用：看板和详情会继续把已经不适用的结果显示为“已验证”，违背 ADR-242“显示的状态就是可用的证据”。
4. 在验证检出里计算保留测试摘要。没有采用：标准运行时可以写验证检出，摘要必须来自任何沙箱都读不到的你的仓库。
5. 把 setup 文本和模式原样记进事件。没有采用：模式会说出保留测试的文件名，Agent 不该知道；摘要什么也不透露。

**后果**
- 以下改动发生在验证通过之后、验收之前时，目标需要重新验证，与修订合同相同：
  - 在合同没有自己的 setup 时，修改项目的 setup 命令；
  - 修改保留测试模式；
  - 编辑保留测试文件。

  已验收的目标不变。
- 在 Tower 之外编辑保留测试，要到下一次读取时才显示为过期：同一项目任何目标开始验证时，或者验收时。验收总会先读，所以封存不会越过这次编辑。
- 升级后，较早的 Tower 验证过但还没验收的目标，验收前要重新验证。
- 下列各项仍不在键里：
  - 本地文件 `local_files`：它是本地配置而不是测试，可能含秘密，Tower 不读它的内容；
  - 工具链版本和 Tower 版本；
  - `loopback_open`：它由 Tower 在验证中凭证据自己打开；
  - 合同的网络和范围：已在合同版本里。
- 基线结果（BaselineResult）不因输入变化而重跑，下一次验证会重新得出。
- 一次验证在开始时读保留测试，运行时又复制进去。如果你在两者之间编辑保留测试，记下的键是开始时的内容；下一次读取（例如验收）会发现不同，要求重新验证。这种情况偏严，不会偏松。

## Known limitations (F-092)

- **When a held-out edit made outside Tower shows as stale.** Only at the next read: a verification of any goal in the
  project, or an accept attempt, which always reads first. The board may show "verified" until then. The seal cannot
  pass the edit.
- **Out of the key, for the reasons in the ADR:** baselines, local files, the toolchain, Tower's version and
  `loopback_open`.
- **A held-out read that fails.** For example, an invalid pattern fails the verification start or the accept with
  git's error, as copying them would.

## Migration

Migration 27 is appended at the end of `MIGRATIONS` in `crates/tower-store/src/schema.rs`. It adds
`goals.verified_inputs`, `criterion_results.inputs` and `projects.held_out_digest`, all nullable TEXT. If another WP
appends one too, renumber it; the comment says "27". The schema tests use `MIGRATIONS.len()`, plus `migrate_to(26)`
in the new test.

## For the integrator

- **Commits, in order:**
  - `730cb1f` fix (F-066 VER-05 and VER-06)
  - `bc99087` fix (F-091)
  - `383ac52` test (F-066 subpath flow)
  - `da9da3d` docs (this file, first part)
  - `2ac271d` fix (F-092)
  - this file's final commit
- **Generated bindings changed:** `apps/desktop/src/gen/EventKind.ts` has two optional `inputs?: string` fields,
  type-only. `pnpm --dir apps/desktop check` passes. No frontend source changed and no UI string was added, so the
  JS budget is untouched.
- **Existing strings changed (Rust side, both languages, same key):**
  - The `tests_not_run` detail in `crates/tower-supervisor/src/verify/bench/canary_step.rs` now says "at least one
    of those files began loading, yet none of its tests ran" (zh: “至少有一个文件开始加载了，它里面的这些测试却一个也没有运行”).
  - It used to say the command reported success and none ran, which is wrong for the per-file case.
  - No test asserted the old text. Check any doc that quotes it.
- **New dependency:** `sha2` (workspace) in `tower-store`. `Cargo.lock` gains one line.
- **Unchanged expectations in WP3's test file:** `crates/tower-store/tests/evidence_scope.rs` events now carry
  `"inputs"`. The assertions are unchanged.
- **Deferred, F-091 is partial:** two variants are proposed as a new finding, each with its probe output above:
  - Rust with two or more test binaries;
  - a `&&` chain whose cut-short file is in a later command.
- **Narrowed check (VER-05):** the ES module guard no longer flags a shadow copy of an assertion library loaded
  *beside* another copy. Such a copy is still held, by the source-only rerun (`passes_only_with_non_source_changes`)
  and by the must-fail canary. SECURITY.md row 52's wording should say "one request, one module", not "one package,
  one module".
- **Not run here:** pytest (not installed), e2e (no frontend change), and the full workspace build of
  `apps/desktop/src-tauri`. That crate does not construct the changed event variants or `GoalRecord`, as a grep
  confirms.
