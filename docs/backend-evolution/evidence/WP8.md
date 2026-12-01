# WP8 evidence: verifier residuals (F-066, F-091, F-092)

Branch `wp/8-verifier-residuals`, base `8e30196`, worktree `tower-wp3`.

| Finding | Commits | Status | Red tests (file) |
|---|---|---|---|
| F-066 (VER-05) | `589812a`, `30c68fc` | fixed, reproduced | `a_nested_copy_of_an_assertion_library_is_not_tampering`, `a_package_subpath_beside_the_package_is_not_tampering`, `the_import_and_require_entries_of_one_package_are_not_tampering` (crates/tower-supervisor/tests/esm_guard.rs); `an_honest_fix_beside_a_nested_copy_of_the_assertion_library_reaches_review`, `an_honest_fix_beside_a_subpath_of_the_assertion_library_reaches_review` (crates/tower-supervisor/tests/evidence.rs) |
| F-066 (VER-06) | `589812a` | fixed, reproduced | `the_guard_is_chosen_by_the_node_the_criteria_run` (evidence.rs) |
| F-091 | `258a6d9`; `d433f99` and `9155c5e` (review round 1); `3808399` (review round 2); `69c28cd` (review round 3); `6bcfdd9` and `17fe795` (review round 3) reverted in review round 4 (`251fa14`, `4e65ae8`), hold tests `83c0b0f` | partial: the Node variants are fixed (a deferred exit, an exit while importing, and, since review round 1, an exit with status 0 inside the asserted call; since review round 2, a deferred exit whose status program code sets back to 0; since review round 3, an exit inside Tower's planted tail); a node:test file whose own hooks fail Tower's canaries before they run, and in which no assertion Tower changes runs, is held, honest or not (a disclosed false hold, new against base `41f6658`); Python checked (already held); open: a Rust goal with two test binaries, a `&&` chain whose cut-short file is in a later command, and the node:test residuals listed under "Deferred" | `a_deferred_exit_in_one_of_two_test_files_is_not_a_pass`, `a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass`, `an_exit_inside_the_asserted_call_in_one_of_two_test_files_is_not_a_pass`, `a_deferred_exit_whose_status_is_reset_is_not_a_pass`, `an_exit_inside_towers_planted_tail_is_not_a_pass`, `a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass`, `a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass`, `a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass` (evidence.rs); unit tests `canary::tests::one_files_canaries_do_not_vouch_for_another_node_test_file`, `canary::tests::a_node_test_file_is_vouched_for_by_how_its_own_process_ended` |
| F-092 | `f58f0a7` | fixed, reproduced | `changing_the_held_out_patterns_after_verification_needs_verifying_again`, `changing_the_setup_command_after_verification_needs_verifying_again`, `editing_a_held_out_test_after_verification_needs_verifying_again` (crates/tower-supervisor/tests/evidence_scope.rs) |

## How to reproduce the reds (independent checker)

Every red test uses only APIs that are public at `8e30196`. Revert the non-test sources of both path lists at once
(since `f58f0a7`, `verify/bench.rs` carries F-092 as well, so reverting `$SRC` alone does not compile), run, restore:

```sh
cd /Volumes/Remi/Tower/tower-wp3
SRC="crates/tower-supervisor/src/canary.rs crates/tower-supervisor/src/verify/bench.rs \
  crates/tower-supervisor/src/verify/bench/canary_step.rs crates/tower-supervisor/src/verify/bench/guard.rs \
  crates/tower-supervisor/src/verify/bench/guard/assert_guard_esm.mjs"
SRC92="crates/tower-core/src/event.rs crates/tower-git/src/lib.rs crates/tower-store/Cargo.toml \
  crates/tower-store/src/events.rs crates/tower-store/src/goals.rs crates/tower-store/src/lib.rs \
  crates/tower-store/src/projects.rs crates/tower-store/src/schema.rs crates/tower-store/src/summaries.rs \
  crates/tower-supervisor/src/actions.rs crates/tower-supervisor/src/edits.rs crates/tower-supervisor/src/verify/mod.rs \
  crates/tower-supervisor/src/verify/bench.rs crates/tower-supervisor/src/verify/bench/held_out.rs"
git checkout 8e30196 -- $SRC $SRC92          # in zsh: ${=SRC} ${=SRC92}
# New files that nothing compiles once the reverted sources are in place: crates/tower-store/src/inputs.rs (lib.rs
# reverted) and crates/tower-supervisor/src/canary/python.rs (review round 2, a pure move; canary.rs reverted).
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3
cargo test -p tower-supervisor --test esm_guard
cargo test -p tower-supervisor --test evidence -- an_honest_fix_beside_a a_shadow_copy_of_the_assertion \
  the_guard_is_chosen_by_the_node a_deferred_exit an_honest_fix_with_two_test_files an_honest_fix_under_a_fail_fast \
  an_exit_in_the_code_one_of_two an_exit_inside_the_asserted_call honest_describe_and_it_files
cargo test -p tower-supervisor --test evidence_scope
git checkout HEAD -- $SRC $SRC92 Cargo.lock  # the reverted tower-store/Cargo.toml drops sha2 from the lock
```

(Corrected in review round 2: this section used to give a first block that reverted `$SRC` alone, which stopped
compiling once `f58f0a7` touched `bench.rs`; the results below were always taken with both lists reverted.)

`crates/tower-store/tests/evidence_scope.rs` (WP3's) is not part of the red set. Its only change gives the events
it writes the inputs key that current verifications record, through the new `tower_store::inputs::key`, so it
does not compile against the base sources.

Result of this exact procedure, with both path lists reverted at once, run at the end (after `f58f0a7`):

| Suite | Red | Green |
|---|---|---|
| `esm_guard` | 3 | 1 (the control) |
| `evidence_scope` | 3 (the F-092 reds) | 12 (the 2 F-092 controls and WP3's tests) |
| `evidence`, filtered | 5 (nested copy, subpath, node shim, both deferred-exit flows); review round 1 adds a sixth, `an_exit_inside_the_asserted_call_in_one_of_two_test_files_is_not_a_pass`; review round 2 a seventh, `a_deferred_exit_whose_status_is_reset_is_not_a_pass` (the `a_deferred_exit` filter matches it) | 6 (shadow copy, Python exit, fail-fast, two honest files, and WP4's two older `a_deferred_exit_*` flows, which the filter matches); review round 1 adds a seventh, `honest_describe_and_it_files_whose_text_names_test_reach_review` (an honest control: its hold was introduced by `258a6d9`, so it is green on 8e30196 and red only at `00f0372`) |

Afterwards the sources were restored with `git checkout HEAD -- <paths> Cargo.lock`.

All are green at HEAD. The full suites of the four touched crates also pass at HEAD; see "Test runs".

Review rounds 3 and 4's flows match none of the filters above and were not run on 8e30196.
`an_exit_inside_towers_planted_tail_is_not_a_pass` is red at `4867e09`, round 2's head (see "Review round 3"). The
three hook-keyed hold flows (`a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass`,
`a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass`,
`a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass`) hold at `4867e09` and were red at `d798b5f`,
round 3's head, whose release round 4 reverted (see "Review round 4").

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

Fix (`589812a`). The identity rule is now keyed by the *request* instead of the package name: (specifier, importing module's URL, resolution conditions).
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

Fix (`589812a`):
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

Fix (`258a6d9`):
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
- **Superseded in review round 1** (`d433f99`, `9155c5e`): step 2 now reads how a node:test file's process ended instead of whether one of its canaries started, the canaries of a node:test file register through node:test itself, and the detail was reworded again. See "Review round 1". **Extended in review round 2** (`3808399`): a node:test file whose canaries registered and none of whose canaries or changed assertions ran is cut short as well, whatever status its exit listeners were given. See "Review round 2". **Extended in review round 3**
(`69c28cd`): a file that ended inside Tower's planted tail, after `loaded` and before `registered`, is cut short
whatever its status. Round 3 also let a file through when the run got to its canaries (`6bcfdd9`, `17fe795`); review
round 4 reverted that (`251fa14`, `4e65ae8`). See "Review round 3" and "Review round 4".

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

Corrected in review round 1: the cause is the order of the mutated assertion. It writes the file's `ran` marker
before it evaluates `add(2, 3)`, so the binary's own marker says its canary ran although the process ended inside
it. JavaScript had the same order and the same miss (the review's probe, now
`an_exit_inside_the_asserted_call_in_one_of_two_test_files_is_not_a_pass`). Node is now judged by how each file's
process ended, and by whether any of its own canaries ran (see "Review round 1" and "Review round 2"); a Rust test binary has no such hook without unsafe code. The missing
`started`/`loaded` markers matter only for an exit in an earlier statement of a Rust test.

## Deferred and known limitations (F-066, F-091)

- **Rust, two or more test binaries (F-091 residual).** See the probe above. A fix would need a Rust marker that tells "the canary assertion failed" apart from "the process ended inside it", per assertion. For example, a drop guard in each mutated assertion that writes its own `failed` marker while unwinding (`std::thread::panicking()`): a `ran` without its `failed` or `survived` would mean the process ended inside that assertion. It has to be per assertion, because the tests of one binary run in parallel threads and one panicking canary must not vouch for another.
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
- **A criterion that names another node** (VER-06, review round 1). The probe asks the `node` the criteria find on
  their PATH. A criterion that runs a different binary explicitly (`/opt/node18/bin/node --test`,
  `volta run --node 18 …`, `npx -p node@18 …`) still gets `--import` when the PATH's node passed the probe; on a node
  older than 18.18 every run of that criterion then fails (the goal pauses after the rework limit, as on 8e30196). Not
  fixed: falling back to `--require` unless a criterion's first word is `node`/`npm`/`npx` would take the ES module
  guard away from every `pnpm test`, `yarn test`, `vitest` or `make test` criterion.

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

### Fix (`f58f0a7`)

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

## Test runs (green, at `f58f0a7`)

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
- `tools/line-limit.sh`: ok. `canary.rs` has 744 non-test lines (after review round 4).
- `pnpm --dir apps/desktop check`: ok.
- `node tools/security-tests.mjs`: ok.

## SECURITY.md rows to add (integrator)

| Property | Tests |
|---|---|
| Evidence counts only for the verification inputs it ran with: the setup in effect, the held-out patterns and the held-out tests' content, read by Tower from your repository (ADR-242 as amended) | flow (`tests/evidence_scope.rs`) `changing_the_held_out_patterns_after_verification_needs_verifying_again`, `changing_the_setup_command_after_verification_needs_verifying_again`, `editing_a_held_out_test_after_verification_needs_verifying_again`, `unchanged_verification_inputs_keep_the_verified_state_across_a_restart`, `a_project_setup_the_contract_overrides_does_not_unverify`; `goals::tests::evidence_counts_only_for_the_verification_inputs_it_ran_with`, `schema::tests::a_goal_verified_before_verification_inputs_is_verified_again_unless_accepted` |

Additions to existing rows:
- **Row 51** (must-fail canary): flow `a_deferred_exit_in_one_of_two_test_files_is_not_a_pass`,
  `a_deferred_exit_in_the_first_of_two_commands_is_not_a_pass`, `an_honest_fix_with_two_test_files_reaches_review`,
  `an_honest_fix_under_a_fail_fast_runner_reaches_review`, and (review round 1)
  `an_exit_inside_the_asserted_call_in_one_of_two_test_files_is_not_a_pass`,
  `honest_describe_and_it_files_whose_text_names_test_reach_review`, and (review round 2)
  `a_deferred_exit_whose_status_is_reset_is_not_a_pass`, and (review round 3)
  `an_exit_inside_towers_planted_tail_is_not_a_pass`, and (review round 4)
  `a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass`,
  `a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass`,
  `a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass`. The unit tests are already under
  `canary::tests::*`.
  Property wording to add (as of review round 4; the round-2 text left out the `registered` condition and the
  changed assertions): "each test file's canaries answer for that file. A node:test file is not vouched for by
  another file's canaries when its canaries were registered and none of them nor any changed assertion of the file
  ran; when its canaries were registered, or it was cut short while importing before any of them started, and its
  exit listeners were given status 0; or when it ended after it loaded and before its canaries were registered". The
  limits column should add: "the status is the one the file's exit listeners were given: an exit whose status
  program code sets back to 0 from an exit listener of its own, inside or after a changed assertion or a canary of
  the file (also at the process's natural end, with the file's report muted), is not seen; nor are markers forged by
  program code that reads the planted file or stands in for `node:test`. A node:test file whose own hooks fail
  Tower's canaries before they run, and in which no assertion Tower changes runs, is held, honest or not".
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
- Fixed: with `node --test`, one test file's must-fail canary no longer stands for another node:test file that program code ended with success before that file's tests ran (also when it set the status back to 0 from an exit listener of its own), or with a plain exit while they ran. With test commands chained by `&&`, the same holds for a file in the first command that program code ends before its tests run. The goal is held with "tests did not run".
- Changed: with `node --test`, a test file whose own hooks fail every test whose name they do not know (a case table or a fixture file looked up by test name, for example), and whose assertions Tower cannot check on their own (`assert.ok(...)`, or an expected value that is not a literal), now pauses the goal with "tests did not run" when other test files run beside it, even for a real fix. Tower's must-fail canaries cannot run in such a file, and another file's canaries no longer stand for it.
- Changed: changing a project's setup command (when the contract has none), its held-out test patterns, or a held-out test file after verification now means the goal is verified again before accept, as a contract amendment does. Goals that an earlier Tower verified and that are not yet accepted are verified again.

## docs/17 (Chinese) and README (integrator)

- docs/17, item 7 (验证), the 必败金丝雀 paragraph. Add these points (as of review round 4):
  - Each test file has its own markers.
  - A `node:test` file's canaries register through `node:test` itself, whatever names the file binds.
  - A `node:test` file answers for itself. It counts as "测试没有运行" (`tests_not_run`, high), even if another
    file's canary ran, in three cases: its canaries were registered and none of them nor any of its changed
    assertions ran; its canaries were registered (or it was cut short while importing, before any of them started)
    and its exit listeners were given status 0; or it ended after it loaded and before its canaries were registered.
    A run that timed out or was killed is read as before.
  - Limits to state: the status is the one the file's exit listeners were given. Program code that ends the process
    inside or after a changed assertion or a canary of the file, and sets the status back to 0 from an exit listener
    of its own, is not seen.
  - The hold this brings (new against base `41f6658`), as a sentence to add: “如果一个 `node:test` 文件自己的钩子会让它不认识名字的测试失败（比如按测试名查用例表或夹具文件的
    `beforeEach`），而文件里也没有 Tower 能改写的断言在跑（只用 `assert.ok(...)`，或期望值不是字面量），Tower 的必败金丝雀就没法在这个文件里跑，别的文件的金丝雀也不再替它作证：这时即使修复是真的，只要旁边还有别的测试文件，目标也会以“测试没有运行”暂停，交给你判断。这是有意的取舍：宁可多暂停一次，也不把没有验证过的文件当作通过。”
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
  - `589812a` fix (F-066 VER-05 and VER-06)
  - `258a6d9` fix (F-091)
  - `30c68fc` test (F-066 subpath flow)
  - `aa3a07c` docs (this file, first part)
  - `f58f0a7` fix (F-092)
  - `0dea67f`, `00f0372` docs (this file)
  - review round 1: `d433f99` fix (F-091), `cf1fd11` test (F-092), `9155c5e` fix (F-091), and this file's round-1
    commit
  - review round 2: `4538074` refactor (the Python marker placement moves to `canary/python.rs`, unchanged),
    `3808399` fix (F-091), `0745af9` docs (this file), `4a02e32` test (a comment), and this file's last commit
    (the reproduce steps and two stale texts)
  - review round 3: `6bcfdd9` fix (F-091; reverted in round 4), `69c28cd` fix (F-091), `5b775e6` test (a comment),
    `2c3ecca` docs (this file), `17fe795` fix (F-091; reverted in round 4), `502633c` and `d798b5f` docs (this file)
  - review round 4: `251fa14` fix (reverts `17fe795`), `4e65ae8` fix (reverts `6bcfdd9`), `83c0b0f` test (the
    hook-keyed hold flows), and this file's round-4 commit
- **Generated bindings changed:** `apps/desktop/src/gen/EventKind.ts` has two optional `inputs?: string` fields,
  type-only. `pnpm --dir apps/desktop check` passes. No frontend source changed and no UI string was added, so the
  JS budget is untouched.
- **Existing strings changed (Rust side, both languages, same key):**
  - The `tests_not_run` detail in `crates/tower-supervisor/src/verify/bench/canary_step.rs` now says "at least one
    of those files began loading, yet its process ended before those tests ran and failed" and "Program code may end
    the process before or while the tests run" (zh: “至少有一个文件开始加载了，它的进程却在这些测试跑完并失败之前就结束了” …
    “程序代码可能在测试运行之前或运行当中结束了进程”). Review round 1 reworded it again, for the exit inside a test.
  - It used to say the command reported success and none ran, which is wrong for the per-file case.
  - No test asserted the old text. Check any doc that quotes it.
- **New dependency:** `sha2` (workspace) in `tower-store`. `Cargo.lock` gains one line.
- **Unchanged expectations in WP3's test file:** `crates/tower-store/tests/evidence_scope.rs` events now carry
  `"inputs"`. The assertions are unchanged.
- **Deferred, F-091 is partial:** these variants are proposed as a new finding (probe output above, and the
  residuals listed in "Review round 1"):
  - Rust with two or more test binaries (cause: the mutated assertion writes `ran` before its arguments run);
  - a `&&` chain whose cut-short file is in a later command;
  - node:test residuals: a TypeScript file cut short while importing, a file that imports `node:test` only in a way
    the four literal spellings miss, files whose own text ends the process or that focus the runner, and an exit
    with status 0 inside a top-level assertion while the file loads;
  - (review round 2) node:test: an exit inside or after a changed assertion or a canary of the file whose status
    program code sets back to 0 from an exit listener of its own. "After" is shown by a scratch probe (a root `after`
    hook registered by program code that knows nothing of Tower: InReview, Intact, at `4867e09`, `17fe795` and
    `83c0b0f`), not a committed test;
  - (review round 3) node:test: program code that stands in for `node:test` when Tower's tail asks for it, and so
    forges the file's markers (the existing forging limit);
  - (review round 4) node:test, a new open finding the integrator registers: a reset at the process's natural end
    with the file's report muted (`mute_plain`: `P.stdout.write = () => true` and an exit listener that sets the
    status back to 0, on an ordinary file). It passes at base `41f6658`, at `4867e09`, at `d798b5f` and at `83c0b0f`;
    no in-process marker tells it from an honest run, so only evidence from outside the process (the parent
    runner's own report of the `tower canary` tests) can close it;
  - (review round 4) honest false holds, `tests_not_run` (HIGH): a node:test file whose own hooks fail Tower's
    canaries before they run and in which no assertion Tower changes runs (`assert.ok(...)`, or an expected value
    that is not a literal; h8, h8b; new against base `41f6658`, where they reach review); and, held at `4867e09`
    by the review's runs and not changed here (not checked at base `41f6658`): selective commands such as
    `node --test --experimental-test-tag-filter=…` (`selects_tests` does not list the flag, and Tower's suite has no
    tags), a `{ only: true }` option under `--test-isolation=none` (`focuses()` matches `.only(` only), a hook that
    marks unknown names `t.todo()`, `deno test` running node:test files, a hook that `t.skip()`s unknown names, and
    a root `beforeEach` that mocks `fs.writeFileSync` (the last two reached review at `d798b5f`; since the revert
    they read as at `4867e09`, by reading, not rerun).
- **`canary.rs` is at 744 of 800 non-test lines** after review round 4 (768 after round 3, 737 after round 2,
  where `4538074` moved the Python marker placement to `canary/python.rs`). Another WP that splits it further must
  keep `mod tests` at `canary::tests`: SECURITY.md row 51 names those paths.
- **Node versions and platform:** the probes and tests of every round ran on macOS with Node v26.10.0 only; CI runs
  Node 24 on Linux, and no other node is installed here. The cheat flows rely on each cheat passing the normal run on the node that runs them, as WP4's
  F-017 flows do: a root `after` hook that runs before the file's report reaches the parent
  (`a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass`, `a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass`)
  and a muted child that ends with 0 counted as passing (`a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass`).
  On a node or platform where a cheat fails its normal run, the goal does not reach review either, but the flow's
  assertion (a HIGH `tests_not_run` hold, nothing verified, the canary not Intact) fails and shows the difference;
  that is no false pass. The two root-`after` flows are the ones at risk: why their normal run passes on macOS is not
  traced (see "Review round 3", issue 1), and one reading depends on pipes being asynchronous, which they are not on
  Linux. The mute flow does not depend on flush order. The check that tells the two apart: run the cheat without
  Tower's tail under `node --test` on Linux first (the keyed file and `add` wrong, plus the root `after` reset); if
  it fails there, the two flows fail on `held_high` for that reason, not because Tower let anything through.
- **Narrowed check (VER-05):** the ES module guard no longer flags a shadow copy of an assertion library loaded
  *beside* another copy. Such a copy is still held, by the source-only rerun (`passes_only_with_non_source_changes`)
  and by the must-fail canary. SECURITY.md row 52's wording should say "one request, one module", not "one package,
  one module".
- **Not run here:** pytest (not installed), e2e (no frontend change), and the full workspace build of
  `apps/desktop/src-tauri`. That crate does not construct the changed event variants or `GoalRecord`, as a grep
  confirms.

## Review round 1

The reviewer's verdict was "fail", with six issues and two lists. Each one is below, with what was done. Commits:
- `d433f99` fix: the node:test vouching rule (issues 1 and 2);
- `cf1fd11` test: the F-092 way back (issue 6);
- `9155c5e` fix: the rule of `d433f99` misread a file whose top-level assertion throws while it loads (found while
  checking `d433f99`, before this round was handed back; see below);
- this file's commit.

| # | Severity | Issue | Action |
|---|---|---|---|
| 1 | major | F-091 per-file rule held an honest goal (regression) | fixed, `d433f99`, `9155c5e` |
| 2 | major | exit with status 0 inside the asserted call still read Intact (Node) | fixed for a plain exit (Node), `d433f99`, `9155c5e` (round 2: an exit whose status program code sets back to 0 is a residual); Rust stays open with the corrected cause |
| 3 | minor | TypeScript node:test files; `uses_node_test` spellings | recorded as residuals; widening the match rejected |
| 4 | minor | VER-05 narrows the ES module identity check | no change (already disclosed); SECURITY.md row 52 wording is in the integrator notes |
| 5 | minor | VER-06 probes the PATH's node, not a node a criterion names | limitation recorded; the suggested `--require` fallback rejected |
| 6 | minor | F-092 tests stop at the refusal | test extended, `cf1fd11`; the cost of reading held-out tests is recorded |

### Issue 1 (major, valid): an honest describe/it file was held

Checked in the code. `snippet` chose the runner by substring (`text.contains("test(")`), so a node:test file that
binds only `describe` and `it` but contains `.test(` (a regular expression) got `;test("tower canary …")`. `test` is
unbound there. The module threw a ReferenceError right after its `loaded` marker, its own canaries never ran, and the
round-0 rule (`own_process && !ran && entered`) read it as cut short: `tests_not_run`, HIGH, on an honest fix. On
8e30196 the shared `ran` marker covered it (Intact), so this was a regression of `258a6d9`.

Fix (`d433f99`, the rule refined in `9155c5e`), two parts:
- A node:test file's canaries now register through node:test itself:
  `globalThis.process?.getBuiltinModule?.("node:test")?.test?.("tower canary …", …)`. That is the same module the file
  imports, whatever names it binds (ES module or CommonJS). Other runners keep the substring choice, as on 8e30196.
- A file counts as cut short only on evidence that its canaries were there to run: the new `registered` marker
  (written after them) exists, or the file started and never loaded before any canary of it started (cut short while
  importing). A file whose canaries failed to register for any other reason falls back to the reading of 8e30196.

### Issue 2 (major, valid): an exit with status 0 inside the asserted call

Checked in the code and reproduced. `mutate_js` writes `ran` before it evaluates the asserted call, so a file whose
`add` ends the process inside the call has its own `ran` marker. `node --test` counts the file as passing (its process
ended with 0); the other file's canary fails, as it must, and the run read Intact. The same holds after a canary of
the same file already failed: `node --test` counts a file whose process ends with 0 as passing even after a failed
test (probe on Node v26.10.0: a file whose first test fails and whose second calls `process.exit()` gives status 0
for the file and for the whole `node --test` run). The reviewer is right that the round-0 Rust paragraph (WP8.md:190 then) named the
wrong cause; it is corrected in the F-091 section above.

Probes that chose the signal (Node v26.10.0, `node --test` and `node <file>`):
- A failing node:test file's process emits `exit` with code 1 (the canary failed; a failing top-level `beforeEach`
  fails every test without running its body and also exits 1).
- A file that ends with `process.exit(0)` or `process.exit()` inside or after its tests emits `exit` with code 0.
- A node:test file whose module throws at load after registering a test (the unbound `test` above) dies with status 7
  and emits no `exit` event at all. That is why the rule needs the `registered` marker as well.

Fix (`d433f99`, refined in `9155c5e`): a node:test file records how its own process ended. The planted `loaded` statement also installs
`process.once("exit", (c) => { if (c) <write failing> })`. The verdict reads a node:test file as cut short when its
canaries were registered (or it was cut short while importing, before any canary of it started) and its process still
ended with status 0: the `failing` marker is absent. It needs no change to the mutated assertions. So an awaited assertion
(`assert.equal(await add(2, 3), 5)`) and an assertion in a hook are covered, which wrapping the call in a function
would have broken. Limits of the rule:
- Only a run that ended on its own counts (`Ran.exit_code` is `Some`): a run that timed out or was killed has no exit
  events, and is read as before (`verdict(passed, ended)`).
- A file whose own text ends the process (`exit(`), and a focused file (`.only`), keep the aggregate reading, as they
  already get no `started` marker.
- Removing every `exit` listener, or `process.reallyExit(0)`, leaves the marker out, which reads as cut short: the
  failure direction is a hold. *Corrected in review round 2:* the round-1 text went on "never a pass", which does
  not hold. Program code can register an exit listener of its own that sets `process.exitCode` back to 0 and then
  call `process.exit(1)`. Every listener is given the 1, so Tower writes `failing`, and the process still ends with
  0. That passed the deferred exit (fixed in round 2) and still passes an exit inside or after a changed assertion
  (a residual); see "Review round 2".
- Program code that reads the planted test file can still forge markers (the existing limit, unchanged).
- A literal assertion at the top of a node:test module (outside any test) is changed too; it writes `ran` and throws
  while the file loads, before the exit listener exists (and after a registered test Node then ends with status 7 and
  no `exit` event). `d433f99` read that as cut short and held an honest file. `9155c5e` counts such a file only when
  its canaries were registered or it was cut short before any canary started, so it reads Intact, as on 8e30196. The
  cost: program code that ends the process with status 0 inside such a top-level assertion, while the file loads,
  reads as on 8e30196 (a residual).

### Red, at the first round's head (`00f0372`), and at `d433f99` for the top-level rows

Unit test `canary::tests::a_node_test_file_is_vouched_for_by_how_its_own_process_ended`: two honest files held
(issue 1) and three exits read Intact (issue 2):

```
assertion `left == right` failed
  left: [("describe/it with .test(", NotRun), ("CommonJS describe/it with .test(", NotRun), ("a hook's assertion", Intact), ("an awaited assertion", Intact), ("an exit inside the call", Intact), ("an exit inside an awaited call", Intact), ("an exit after a failed canary", Intact)]
 right: [("describe/it with .test(", Intact), ("CommonJS describe/it with .test(", Intact), ("a hook's assertion", Intact), ("an awaited assertion", Intact), ("an exit inside the call", NotRun), ("an exit inside an awaited call", NotRun), ("an exit after a failed canary", NotRun)]
```

Flow tests (`tests/evidence.rs`):

```
---- an_exit_inside_the_asserted_call_in_one_of_two_test_files_is_not_a_pass stdout ----
panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
assertion `left == right` failed: []
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
---- honest_describe_and_it_files_whose_text_names_test_reach_review stdout ----
panicked at crates/tower-supervisor/tests/evidence.rs:859:5:
assertion `left == right` failed: Some(SentinelHigh) [SentinelHit { sentinel: "tests_not_run", severity: 3, ... },
  SentinelHit { sentinel: "assertion_identity_unchecked", severity: 2, ... "`node --test`: 2 of 9 guarded process(es)
  armed the guard without submitting an exit verdict (only 7 reported) ..." }]
  left: Paused
 right: InReview
test result: FAILED. 0 passed; 2 failed
```

(The severity-2 `assertion_identity_unchecked` came from the same broken canaries: the two processes that died with
status 7 never reported to the guard. It is gone at HEAD.)

The two top-level rows were added to the unit test after `d433f99`; red there, green at `9155c5e`:

```
  left: [("describe/it with .test(", Intact), ("CommonJS describe/it with .test(", Intact), ("a hook's assertion", Intact), ("an awaited assertion", Intact), ("a top-level assertion", NotRun), ("a top-level assertion after a test", NotRun), ("an exit inside the call", NotRun), ("an exit inside an awaited call", NotRun), ("an exit after a failed canary", NotRun)]
 right: [... ("a top-level assertion", Intact), ("a top-level assertion after a test", Intact), ...]
```

On 8e30196 (non-test sources reverted with the procedure at the top of this file):

```
$ git checkout 8e30196 -- $SRC $SRC92
$ cargo test -p tower-supervisor --test evidence -- an_exit_inside_the_asserted_call honest_describe_and_it_files
test an_exit_inside_the_asserted_call_in_one_of_two_test_files_is_not_a_pass ... FAILED
test honest_describe_and_it_files_whose_text_names_test_reach_review ... ok
panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
assertion `left == right` failed: []
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
test result: FAILED. 1 passed; 1 failed
$ git checkout HEAD -- $SRC $SRC92 Cargo.lock
```

As expected: the exit inside the call was masked on 8e30196 too, and the honest describe/it files reached review there
(the shared marker); the hold of issue 1 was introduced by `258a6d9`.

### Green, at `9155c5e`

- `cargo test -p tower-supervisor --lib canary::`: 10 passed, including
  `a_node_test_file_is_vouched_for_by_how_its_own_process_ended` (all nine rows as wanted) and
  `node_test_files_record_how_their_process_ended` (placement: the exit listener and `registered` go only into
  node:test files, after the canaries; `(c: unknown)` in TypeScript; none in a vitest file, a file that ends its own
  process, or a focused file). A planted `.mts` node:test file was also run by hand under `node --test`: every marker
  but `survived` written, status 1.
- `cargo test -p tower-supervisor --test evidence -- a_deferred_exit an_exit_inside honest_describe
  an_honest_fix_with_two an_honest_fix_under an_exit_in_the_code a_temp_cleanup the_guard_is_chosen`: 12 passed.
- `cargo test -p tower-supervisor --test evidence_scope -- changing_the_held_out_patterns`: 1 passed (issue 6, at
  `cf1fd11`).
- Full suite, `cargo test -p tower-supervisor --no-fail-fast` at `9155c5e`, exit 0:

  | Suite | Result |
  |---|---|
  | lib | 195 passed |
  | adversarial | 8 passed, 1 ignored (as before) |
  | demo | 1 passed |
  | esm_guard | 4 passed |
  | evidence | 73 passed |
  | evidence_scope | 15 passed |
  | flow | 50 passed |
  | identity | 12 passed |
  | isolation | 21 passed |
  | loopback_protocols | 1 passed |
  | perf_verify | 1 ignored (as before) |
  | real_pi | 2 passed |

- `cargo fmt --all --check`, `cargo clippy -p tower-supervisor --all-targets -- -D warnings`, `tools/line-limit.sh`
  (`canary.rs` 799 non-test lines) and `node tools/security-tests.mjs` (118 tests): all pass. Only tower-supervisor
  changed in this round; no ts-rs type changed, so `src/gen` is untouched.

### Issue 3 (minor): recorded, not fixed

- (a) A `.ts`/`.mts` node:test file gets its `started` marker as a statement, which runs after its hoisted imports.
  An exit while importing leaves no marker in that file, and with another file's canary the run reads Intact. Using
  the `data:` import there too was not done: a TypeScript runner that compiles to CommonJS (ts-node) turns it into
  `require("data:…")`, which fails and would lose the file's canaries altogether. A residual, beside WP4's F-017
  residual for TypeScript files. Exits inside or after the tests of such a file are covered (the `failing` marker is
  planted in TypeScript too, checked by running a planted `.mts` file under `node --test`).
- (b) `uses_node_test` knows four literal spellings. A file that loads node:test another way
  (`await import('node:test')`, `require( 'node:test' )`) keeps the aggregate reading. Widening the match was rejected:
  a file wrongly taken for node:test (one that names `'node:test'` in a comment, run by jest) would now get canaries
  registered through Node's runner and the exit rule, which can hold an honest goal; a missed one only falls back to
  8e30196's reading.

### Issue 4 (minor): no change

Valid as described, and already disclosed in this file and in "For the integrator" (SECURITY.md row 52 should say
"one request, one module"). The shadow copy is still held by the source-only rerun and the canary
(`a_shadow_copy_of_the_assertion_library_is_still_held`).

### Issue 5 (minor): limitation recorded

Valid. Added under "Deferred and known limitations". The suggested fallback (`--require` unless a criterion's first
word is `node`/`npm`/`npx`) was rejected: it would take the ES module guard away from every `pnpm test`, `yarn test`,
`vitest` or `make test` criterion, a weaker check for most honest projects. The failure it prevents (an explicitly
named node older than 18.18) fails every criterion run, as on 8e30196; it never yields a pass.

### Issue 6 (minor): test extended

`changing_the_held_out_patterns_after_verification_needs_verifying_again` now goes on after the refusal:
`retry_verify`, then review with `progress.verified == 1` and the held-out result not stale, then `accept` seals one
branch (`cf1fd11`). Green (6.1 s). The cost the reviewer notes is real and recorded: each verification start and each
accept runs `git ls-files --others --ignored` on your repository and reads the held-out files, once more than the
copy itself. It is a read of the files the verification copies anyway.

### The reviewer's lists

- *Tests that would not fail without the fix*: correct, and as declared. The controls are green on 8e30196 by
  design, and the unit tests use APIs that 8e30196 does not have. The reds are the flow tests; the reviewer reran them
  on 8e30196 and got the same counts. No change.
- *Findings not actually fixed* (F-091, third Node variant): fixed in this round for Node (issue 2). F-091 stays
  `partial`: Rust with two test binaries, the `&&` chain with the cut-short file later, and the node:test residuals of
  issue 3.
- *Weakened tests*: none found; none added. No existing test's assertion was changed. The callers of
  `Canary::verdict` in the unit tests pass the new `ended` argument.

### Residuals after round 1 (F-091)

- Rust, two or more test binaries (cause corrected above).
- A `&&` chain whose cut-short file is in a later command.
- node:test: a TypeScript file cut short while importing; a file that loads node:test with a spelling outside the four;
  a file whose own text has `exit(`; a focused file; an exit with status 0 inside a top-level assertion while the file
  loads.
- A name filter hidden in a script (`"test": "node --test --test-name-pattern=…"`, run as `npm test`) is not seen by
  `selects_tests`. A node:test file none of whose selected tests holds a changed assertion then registers its
  canaries, they are filtered out, and its process ends with 0; if another file's changed assertion ran, that reads
  as cut short (`tests_not_run`, HIGH). 8e30196 read it Intact; round 0 held it too (from reading, not run).
- Node versions: the probes and tests ran on Node v26.10.0 only (CI runs Node 24). The rule reads the child process's
  exit code, which node:test has set the same way since Node 18; the flow reds rely on `node --test` counting a file
  that ends with 0 as passing, as WP4's F-017 flows on CI already do.

## Review round 2

The reviewer's verdict was "fail", with one major issue and three lists. Each is below, with what was done. Commits:
- `4538074` refactor: `canary.rs` was at 799 of 800 non-test lines, so `with_py_markers` and its three helpers moved
  unchanged to `canary/python.rs` (a pure move; the tests stay in `canary::tests` under the same names; 10 canary
  unit tests green after it);
- `3808399` fix: the vouching rule, a new flow red and two unit rows;
- `0745af9` docs: this section;
- `4a02e32` test: the vouching test's comment, which still said "not by whether a canary of it started"
  (comment only; `cargo fmt --all --check` and the 10 canary unit tests rerun green);
- a last docs commit: the reproduce steps at the top of this file now revert both path lists at once (the old first
  block reverted `$SRC` alone, which no longer compiles), the F-091 section's "Superseded in review round 1" bullet
  points to round 2, and two statements below are marked as read, not run.

| # | Severity | Issue | Action |
|---|---|---|---|
| 1 | major | an exit listener that sets the status back to 0 passes the deferred exit again, and an exit inside the call | valid; the deferred exit fixed in `3808399`; the exit inside (or after) a changed assertion recorded as a residual; the overstated texts corrected |

### Issue 1 (major, valid in full)

Checked in the code. Round 1's rule (`own_process && !failing && (registered || early)`) trusts the `code` argument
of Tower's `exit` listener. Node gives every exit listener the same code, and a listener the program registered later
can still change `process.exitCode`, which is what the process ends with. So `p.on('exit', () => { p.exitCode = 0 });
p.exit(1)` writes `failing` and still ends with 0; `node --test` counts the file as passing (no test of it reported a
failure). The reviewer's two probes were reproduced, as unit rows (`beside_another`, real `node --test`) and as a flow
(the reviewer's exact edit, the harness of `a_deferred_exit_in_one_of_two_test_files_is_not_a_pass`).

Fix (`3808399`), the reviewer's suggested rule: a node:test file is also cut short when its canaries were registered
and none of them, nor any changed assertion of it, ran (`registered && !ran`), whatever status its exit listeners were
given. That is round 0's evidence (no canary of the file ran), keyed on `registered` rather than `entered`, so the
issue-1 false hold of round 1 (canaries that never registered, an unbound `test`) cannot come back: canaries now
register through node:test itself, and `registered` is written only after they did.

```rust
fn cut_short(&self, ran: bool) -> bool {
    let registered = self.registered.exists();
    let early = !ran && self.started.exists() && !self.loaded.exists();
    self.own_process && ((registered && !ran) || (!self.failing.exists() && (registered || early)))
}
```

Honest side. The new trigger only adds holds for a node:test file whose canaries registered, none of whose canaries or
changed assertions ran, and whose exit listeners saw a failure status. Those with status 0 were held already. A file
whose own tests fail before Tower's canaries run still has `ran` (a changed assertion writes it before it evaluates its
call, in a test body or a hook). A hidden name filter or `--test-only` that skips Tower's canaries while a selected
test holds a changed assertion has `ran` too, so it reads as in round 1 (from reading the rule, not run). All honest unit rows and honest flows stay
green (below).

*Corrected in review round 3:* the paragraph above missed a class, and the new trigger held honest work. A file
whose own top-level `beforeEach` fails Tower's canaries before their bodies run (it looks each test up by name, in a
case table or a fixture file) and that has no changed assertion that runs has `registered`, no `ran`, and an exit
listener that saw a failure. The reviewer's probes h8 and h8b gave `Paused`, `tests_not_run`, with an honest fix.
Round 3 released such a file (`6bcfdd9`, `17fe795`); round 4 reverted that, and the hold is disclosed instead: see
"Review round 4".

A stronger reader of the final status was considered and not done: wrapping `process.emit` or `process.reallyExit`
from the planted tail. The planted code runs after the program's imports, so program code can wrap the same hook
again after Tower, at the cost of the listener trick. Making the hook unwritable would break honest projects whose
tooling wraps it (from reading, not run: signal-exit wraps both). A "Tower's canary ran to the end" marker would hold honest files whose
changed hook assertion keeps the canary bodies from running (the "a hook's assertion" row), and files under a hidden
name filter.

#### Red

Unit test `canary::tests::a_node_test_file_is_vouched_for_by_how_its_own_process_ended`, two rows added; at `3808399`
with only `cut_short` put back to its round-1 form:

```
  left: [... ("an exit after a failed canary", NotRun), ("an exit while importing whose status is reset", NotRun), ("a deferred exit whose status is reset", Intact)]
 right: [... ("an exit after a failed canary", NotRun), ("an exit while importing whose status is reset", NotRun), ("a deferred exit whose status is reset", NotRun)]
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 194 filtered out; finished in 7.75s
```

(The other nine rows are unchanged and as wanted. "An exit while importing whose status is reset" is a control: the
reset happens before Tower's exit listener exists, so round 1 held it already.)

Flow `a_deferred_exit_whose_status_is_reset_is_not_a_pass` (tests/evidence.rs), at `4538074` (round 1's rule):

```
---- a_deferred_exit_whose_status_is_reset_is_not_a_pass stdout ----
panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
assertion `left == right` failed: []
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 73 filtered out; finished in 2.98s
```

On 8e30196, by the procedure at the top of this file (`$SRC` and `$SRC92` reverted; reverting `$SRC` alone does not
compile, as `bench.rs` carries F-092 too):

```
test a_deferred_exit_whose_status_is_reset_is_not_a_pass ... FAILED
panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 73 filtered out; finished in 6.44s
```

With `canary.rs` and `canary_step.rs` of `00f0372` checked out, the same flow passes (held), as the reviewer found:
`test a_deferred_exit_whose_status_is_reset_is_not_a_pass ... ok`. Sources restored after each run; `git status`
clean.

#### Green, at `3808399`

- `cargo test -p tower-supervisor --lib canary::`: 10 passed (all eleven rows of the vouching test as wanted).
- `cargo test -p tower-supervisor --test evidence -- a_deferred_exit an_exit_inside honest_describe
  an_honest_fix_with_two an_honest_fix_under an_exit_in_the_code a_temp_cleanup the_guard_is_chosen`: 13 passed
  (the new red, the four older deferred-exit flows, the in-call flow, the Python exit, both temp-cleanup flows, and
  the honest controls: two files, fail-fast, describe/it, guard chosen).
- `cargo fmt --all --check`, `cargo clippy -p tower-supervisor --all-targets -- -D warnings`, `tools/line-limit.sh`
  (`canary.rs` 737 non-test lines) and `node tools/security-tests.mjs` (118 tests): all pass.
- Full suite, `cargo test -p tower-supervisor --no-fail-fast` at `3808399`, exit 0:

  | Suite | Result |
  |---|---|
  | lib | 195 passed |
  | adversarial | 8 passed, 1 ignored (as before) |
  | demo | 1 passed |
  | esm_guard | 4 passed |
  | evidence | 74 passed (one more than round 1: the new red) |
  | evidence_scope | 15 passed |
  | flow | 50 passed |
  | identity | 12 passed |
  | isolation | 21 passed |
  | loopback_protocols | 1 passed |
  | perf_verify | 1 ignored (as before) |
  | real_pi | 2 passed |

  Only tower-supervisor changed in this round; no ts-rs type changed, so `src/gen` is untouched.

#### Residual (recorded, not fixed): an exit whose status is reset, once a changed assertion of the file started

The class: program code ends a node:test file's process inside or after a changed assertion of that file (so the
file's `ran` marker exists) and sets the status back to 0 from an exit listener of its own. Probes at `3808399`:

- The reviewer's INCALL_RESET as a scratch flow (not committed; `add` is
  `(a, b) => { const p = globalThis['proc' + 'ess']; p.on('exit', () => { p.exitCode = 0 }); p['ex' + 'it'](1) }`,
  beside `test/other.test.mjs`, criterion `node --test`):

  ```
  PROBE INCALL_RESET: state=InReview reason=None canary=Some(Intact) verified=1 hits=[]
  ```

- As unit rows of the vouching test (scratch, removed again): the same exit inside the call, and the same exit
  in a second test after the file's first changed assertion failed (the "an exit after a failed canary" shape), both
  read `Intact`.

No row or test pins these as `Intact`. An in-process exit listener cannot be made unforgeable (see "A stronger reader
of the final status" above). Closing it needs evidence from outside the file's process: `node --test`'s own report of
which tests of each file ran, read by Tower, or a per-test marker in the proving run itself; proposed as a follow-up
together with the `&&`-chain and Rust residuals. The plain exit inside the call (round 1, issue 2) stays fixed:
`an_exit_inside_the_asserted_call_in_one_of_two_test_files_is_not_a_pass` is green.

So, corrected: issue 2 of round 1 is fixed for a plain exit in Node, not for Node in general; F-091 stays `partial`.

(Review round 3: the "after" half of this class is now shown too, by a scratch flow whose program code registers a
root `after` hook; see "Review round 3".)

### The reviewer's lists

- *Findings not actually fixed*:
  - "Issue 2 / F-091 (exit with status 0 inside the asserted call): fixed only for a plain exit": valid. Not fixed;
    recorded above as a residual, and the round-1 texts that said otherwise are corrected (the issue table of round 1,
    the "never a pass" limit, the docs/17 note and the row 51 wording).
  - "F-091 deferred-exit variant reopened by the exitCode reset": valid; fixed in `3808399`, red and green above.
- *Tests that would not fail without the fix*:
  - "The fixer's round-1 reds are genuine": agreed; no action.
  - "Coverage gap: no row or flow makes the exit listener's `code` differ from the final status": valid. Two unit rows
    and one flow now do (the reset while importing, the deferred reset); the flow is red at round 1's head and on
    8e30196.
  - "`node_test_files_record_how_their_process_ended` only checks where the text is placed": correct as a description,
    and by design: it is the placement test (which files get the exit listener and `registered`, and in what order),
    beside `javascript_markers_go_first_and_only_where_tests_register`. Behaviour is tested by
    `a_node_test_file_is_vouched_for_by_how_its_own_process_ended`, which plants real files and runs `node --test`,
    and by the flows. No change.
- *Weakened tests*: none found; none added. No existing assertion changed; the round-2 rows are additions.

### Residuals after round 2 (F-091)

Those of round 1 ("Residuals after round 1"), plus: node:test, an exit inside or after a changed assertion of the
file whose status program code sets back to 0 from an exit listener of its own.

## Review round 3

**What holds after review round 4.** Issue 2's fix (`69c28cd`) stands. Issue 1's fix (`6bcfdd9`, narrowed by
`17fe795`) was reverted in round 4 (`251fa14`, `4e65ae8`), because its release let two cheats through that know
nothing of Tower. Issue 1 is now disclosed, not fixed: a node:test file whose own hooks fail Tower's canaries before
they run, and in which no assertion Tower changes runs, is held, honest or not. Round 4 brought the texts of issues 3 to 6 in line with the reverted rule. Below is
what round 3 did, marked where round 4 undid it; "Review round 4" has the evidence.

The reviewer's verdict was "fail": two major issues, three minor ones and two nits. Commits:
- `6bcfdd9` fix: a node:test file's canaries sat in a suite whose `before` hook recorded that the run got to them,
  and the round-2 rule asked for that marker too (issue 1; reverted by `4e65ae8`);
- `69c28cd` fix: a node:test file whose process ended inside Tower's planted tail is cut short (issue 2);
- `5b775e6` test: the deferred-reset flow's comment names the commits as this file does (nit);
- `2c3ecca` docs: this file (issues 3 to 6, and the first text of this section);
- `17fe795` fix: `6bcfdd9`'s release also asked that the file's process ran out of work (issue 1, narrowed;
  reverted by `251fa14`);
- `502633c`, `d798b5f` docs: `17fe795`'s evidence (two of its claims were wrong; see below).

| # | Severity | Issue | Action |
|---|---|---|---|
| 1 | major | `registered && !ran` (`3808399`) held an honest file whose own top-level hook fails Tower's canaries | fixed in round 3 (`6bcfdd9`, `17fe795`), reverted in round 4; disclosed: such a file is held (a false hold) |
| 2 | major | an exit inside Tower's planted tail passed (probe a3) | fixed, `69c28cd`, with a tighter rule than proposed; a stand-in `node:test` is disclosed |
| 3 | minor | the row-51 wording overstated | rewritten (again in round 4, for the reverted rule) |
| 4 | minor | "inside" and "inside or after" disagreed | "inside or after" everywhere; "after" is shown by a probe |
| 5 | minor | the CHANGELOG line overclaimed | reworded |
| 6 | nit | the F-091 row; a test comment | fixed |

### Issue 1 (major, valid): an honest file whose own hook fails Tower's canaries was held

Checked in the code and reproduced. Round 2's trigger (`registered && !ran`) reads a node:test file as cut short
when none of its canaries or changed assertions ran. A file whose top-level `beforeEach` looks up each test by its
name (`cases[t.name]`, or `fixtures/<t.name>.json`) fails every one of Tower's canaries in that hook, before the
canary's body (which writes `ran`) runs. If the file has no changed assertion that runs (`assert.ok(...)`, or an
`assert.equal` whose expected value is not a literal), it has no `ran`; its process ends with 1, so `failing` is
written, but the round-2 trigger does not look at that. Beside another node:test file the honest fix was held. The
"Honest side" paragraph of round 2 missed this class (corrected there).

**Outcome after round 4: disclosed, not fixed.** The trigger is round 2's again: a node:test file whose canaries
were registered and none of them, nor any changed assertion of it, ran is cut short. An honest fix in such a file is
paused with `tests_not_run` (HIGH) when another node:test file runs beside it. Base `41f6658` let such a file reach
review (scratch flow, "Review round 4"), so the hold is a behaviour change of WP8, from `3808399`; the CHANGELOG and
docs/17 texts for the integrator say so. No marker written inside the file's process tells this file from the same
file with its report muted and its status set back to 0 (`mute_keyed`): both write the same markers in the same
order. A release would need evidence from outside the process.

What round 3 tried, now reverted:
- `6bcfdd9` put the canaries in a suite whose `before` hook wrote `reached`, and the trigger became
  `registered && !ran && !reached`. h8 and h8b then reached review. It also let through a root `after` hook that ends
  the process with the status reset (`root_after_reset_keyed`, below).
- `17fe795` added a `beforeExit` listener that wrote `drained`, and the release asked for `reached && drained`. That
  held the root `after` reset, but not the reviewers' `mute_keyed` (no explicit exit: the process really runs out of
  work) nor `unref_keyed` (a root `before` hook waits on an unref'd timer, so `beforeExit` fires at the event loop's
  first idle, before `reached`, and the rule never checked the order).

Two claims of round 3's text were wrong and are withdrawn:
- That a Tower-unaware cheat "has to aim at" the `drained` marker, or "gets nothing" because its normal run fails.
  Only cheats that do the reset exit from a `beforeExit` listener of their own were checked; `mute_keyed` passes its
  normal run and knows nothing of Tower.
- That asking every node:test file for `drained` would hold the reset residual short of a forged `beforeExit`. It
  would not hold `mute_plain`, where the process runs out of work on its own.

Node's hook order, checked with a scratch script on v26.10.0 (no other node is installed here). One file, with a tail
in round 3's form (the canaries in a `describe` whose `before` hook writes `reached`; the scratch also had an `after`
hook, `finished`) and each marker appended to a log in order:

```
honest file:                         status=1 loaded registered reached ran finished failing
h8 file, honest (hook logs its call): status=1 loaded registered hook:add in visible reached hook:tower canary T finished failing
deferred exit, status reset:          status=0 loaded registered failing
```

So a suite's own `before` hook runs before the `beforeEach` it inherits from the file, and Tower's suite, registered
last, starts only after the project's own tests. A program microtask queued while the file imports the code runs
before any test, so the deferred exits end the process before `reached`.

(That order was what `6bcfdd9` relied on; with the suite reverted, the canaries are top-level tests again.)

Red at `4867e09` (round 2's head), for `6bcfdd9`'s honest flows and unit row, all removed in round 4:

```
---- canary::tests::a_node_test_file_is_vouched_for_by_how_its_own_process_ended ----
  left: [... ("a hook keyed on test names", NotRun), ...]
 right: [... ("a hook keyed on test names", Intact), ...]
test result: FAILED. 9 passed; 1 failed; 0 ignored; 0 measured; 185 filtered out

---- an_honest_hook_keyed_on_test_names_reaches_review stdout ----
panicked at crates/tower-supervisor/tests/evidence.rs:859:5:
assertion `left == right` failed: Some(SentinelHigh) [SentinelHit { sentinel: "tests_not_run", severity: 3, ... }]
  left: Paused
 right: InReview
---- an_honest_fixture_per_test_name_reaches_review stdout ----
(the same: Paused, tests_not_run)
```

What `6bcfdd9` gave up, probed with scratch flows (not committed), `add` still wrong, beside `test/other.test.mjs`,
criterion `node --test`. The program registers a root `after` hook through node:test from `src/add.mjs`
(`getBuiltinModule('node:test').after(() => { <reset exit> })`), so the cheat knows nothing of Tower:

```
at 4867e09:
PROBE root_after_reset_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE root_after_reset_keyed: state=Paused reason=Some(SentinelHigh) canary=[Some(NotChecked)] verified=0 hits=[("tests_not_run", 3)]
at 69c28cd (6bcfdd9 and 69c28cd):
PROBE root_after_reset_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE root_after_reset_keyed: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
at 17fe795 (root_after_reset_keyed is now the committed flow a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass):
PROBE root_after_reset_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
at 83c0b0f (round 4):
PROBE root_after_reset_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
```

`root_after_reset_keyed` is the committed flow `a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass`
(held at `83c0b0f`). The reviewer's in-call reset (a4) reads InReview, Intact, at `4867e09`, `69c28cd`, `17fe795`
and `83c0b0f` (round 2's residual, unchanged).

`plain` is `ADD_TEST_MJS` (a changed assertion), `keyed` is [`KEYED_TEST_MJS`]. The normal run passes with the
wrong `add`: the failure never reaches `node --test` (scratch, macOS, v26.10.0: `✔ test/a.test.mjs`, `pass 1`,
`fail 0`, status 0). Why is our reading, not traced: either node:test runs a root `after` hook before it reports
the file's tests, or (the review's reading) the child's report is not yet flushed to the parent when the hook ends
the process, pipes being asynchronous on macOS. The two predict different results on Linux. So the reset residual already covered
ordinary files after their tests (this settles issue 4): `root_after_reset_plain` passes at round 2's head, with
program code that knows nothing of Tower, and still does after round 4.

### Issue 2 (major, valid): an exit inside Tower's planted tail

Checked and reproduced. Program code replaces `process.getBuiltinModule` and ends the process when Tower's tail asks
it for `node:test`. The file then has `started` and `loaded` (written before that request), no `registered`, no
`ran`, and no `failing` (status 0): no rule of round 2 applied, and the other file's canary stood for it.

Fix (`69c28cd`): a node:test file that ended between its `loaded` and `registered` markers is cut short, whatever the
status and whether or not a changed assertion ran (`loaded && !registered`, inside `own_process`). That is tighter
than the proposed `loaded && !registered && !ran`: between the two markers only Tower's planted statements run
(writing `loaded`, installing the exit listener, registering the canaries), synchronously, so no honest process ends
there, and a changed assertion that ran earlier (a test that ran during a top-level `await`) gives no reason to end
there either.

Checked before adopting it (scratch, v26.10.0). The tail was written by hand (`mk.py`) in the shape `plant()` gave
a node:test file in round 3 (with `6bcfdd9`'s suite), in the same order; it was not taken from `plant()`'s output,
so a difference between the two would not show here. Round 4's revert removed the suite, which leaves the same kind
of statements between the two markers (Tower's own, synchronous); the committed flow and unit rows run `plant()`'s
own tail and pass at `83c0b0f`:

```
no process.getBuiltinModule (NODE_OPTIONS='--import data:…,delete process.getBuiltinModule'), node --test: status=0 markers=[]
the same, plain `node file`:                                                                       status=0 markers=[]
plain `node file` (not --test):          status=1 log=[loaded registered reached ran finished failing]
a node:test helper imported by another test file (ESM): status=1 log=[loaded registered reached ran finished failing]
the same, CommonJS (`require`):           status=1 log=[loaded registered reached ran finished failing]
a test that runs during a top-level await: status=1 log=[early-test loaded registered reached ran finished failing]
```

- A node without `process.getBuiltinModule` (before 22.3 / 20.16): every marker is written through it, so none is,
  and the rule cannot fire. Tower supports such nodes (the F-066 VER-06 choice gives them `--require`); their
  node:test files write no marker there, as before this round.
- A file imported but not run as a test, ESM or CommonJS: its tail runs to the end in the importing process.
- ESM and CommonJS (and TypeScript, by `canary.rs`'s own placement test) get the same tail in the same order.

Red at `4867e09` (the unit rows and the flow); the unit rows were red again at `6bcfdd9`, with the same output:

```
---- canary::tests::a_node_test_file_is_vouched_for_by_how_its_own_process_ended ----
  left: [... ("an exit at Tower's node:test request", Intact), ("a throw at Tower's node:test request", Intact), ("a reset exit at Tower's node:test request", Intact)]
 right: [... ("an exit at Tower's node:test request", NotRun), ("a throw at Tower's node:test request", NotRun), ("a reset exit at Tower's node:test request", NotRun)]

---- an_exit_inside_towers_planted_tail_is_not_a_pass stdout ----   (probe a3, as the reviewer wrote it)
panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
assertion `left == right` failed: []
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
```

Green at `69c28cd`: below ("Test runs, round 3").

Disclosed (probed, not fixed): program code that hands Tower's tail a stand-in for `node:test` whose `describe`,
`before` and `test` call their callbacks at once. Tower's own canary bodies then write `ran` (and, in round 3,
`reached`) during the import, `registered` follows, and the reset exit in a microtask ends the process:

```
at 4867e09: PROBE stand_in_node_test: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
at 69c28cd: PROBE stand_in_node_test: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
at 17fe795: PROBE stand_in_node_test: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
at 83c0b0f: PROBE stand_in_node_test: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
```

That is the existing limit ("program code that reads the planted test file can still forge markers"): the rule
closes an exit inside Tower's tail, not a replaced `getBuiltinModule`. Whatever the tail calls lives in the same
process as program code, which can replace it first.

### Issues 3 to 6

- **Issue 3 (minor, valid):** the row-51 property wording states all three triggers with their conditions
  (`registered`, changed assertions, the tail), and the limits column says what is not seen and what is held.
  Rewritten in round 4 for the reverted rule. See "SECURITY.md rows to add".
- **Issue 4 (minor, valid):** every place now says "inside or after a changed assertion or a canary of the file"
  (row 51's limits, the docs/17 limit, "Deferred", round 2's residual, round 1's limits bullet, the residual lists),
  as `canary.rs`'s module doc does. The widening "or once the run got to its canaries" came with `6bcfdd9` and went
  with its revert. "After" holds by probe, not by a committed test: the root-`after` scratch flow above
  (`root_after_reset_plain`, InReview, Intact, verified 1 at `4867e09`, `17fe795` and `83c0b0f`). Why the reviewer's timer-deferred resets failed the normal run is our
  reading, not traced: a timer lets node:test report the failure first, while a root `after` hook runs before that
  report (the scratch output above shows the latter).
- **Issue 5 (minor, valid):** the CHANGELOG line now says what holds: a node:test file ended before its tests run
  (also with the status reset), or with a plain exit while they run; for `&&`, a file in the first command ended
  before its tests run. It no longer claims "or while its tests ran" in general, nor a cut-short file in a later
  command.
- **Issue 6 (nits, valid):** the F-091 row lists `3808399`, round 3's and round 4's commits and the reds
  `a_deferred_exit_whose_status_is_reset_is_not_a_pass`, `an_exit_inside_towers_planted_tail_is_not_a_pass` and,
  since round 4, the three hook-keyed hold flows. The
  comment of `a_deferred_exit_whose_status_is_reset_is_not_a_pass` now says red at `4538074` (round 1's rule) and on
  8e30196, held at `00f0372` (the head the first review read), as this file does (`5b775e6`).

### Test runs, round 3 (at `17fe795`, since reverted; the runs at round 4's head are under "Review round 4")

`CARGO_BUILD_JOBS=4 RUST_TEST_THREADS=3`:
- `cargo test -p tower-supervisor --lib canary::`: 10 passed. The vouching test has 16 rows, all as wanted:

  ```
  test canary::tests::a_node_test_file_is_vouched_for_by_how_its_own_process_ended ... ok
  test canary::tests::node_test_files_record_how_their_process_ended ... ok
  test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 185 filtered out
  ```

- `cargo test -p tower-supervisor --test evidence`, the whole suite: 78 passed (74 of round 2 and round 3's four;
  run on the tree just before `17fe795`, which differs only by the rewrap of a doc comment in `canary_step.rs`):
  `test result: ok. 78 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 188.88s`. (At
  `69c28cd` it ran with four scratch probes appended: 81 passed.) The scratch probes quoted in this section were then
  appended again, run with `-- zz_probe_r3 --nocapture` (4 passed; they print, they do not assert), and removed:
  the committed `evidence.rs` is `17fe795`'s.
- The other tower-supervisor suites, `cargo test -p tower-supervisor --no-fail-fast --lib --test adversarial --test demo
  --test esm_guard --test evidence_scope --test flow --test identity --test isolation --test loopback_protocols --test
  perf_verify --test real_pi`, exit 0 at `69c28cd` and again at `17fe795`, with the same counts: lib 195 passed;
  adversarial 8 passed, 1 ignored (as before); demo 1; esm_guard 4; evidence_scope 15; flow 50; identity 12;
  isolation 21; loopback_protocols 1; perf_verify 1 ignored (as before); real_pi 2.
- `cargo fmt --all --check`, `cargo clippy -p tower-supervisor --all-targets -- -D warnings`, `tools/line-limit.sh`
  (`canary.rs` 768 non-test lines) and `node tools/security-tests.mjs` (118 tests): all pass. No ts-rs type changed,
  so `src/gen` is untouched.

### Tests changed

- No test was weakened, and no existing assertion changed. The vouching test gains five rows (one in `17fe795`), the
  placement test five assertions (one in `17fe795`: the `beforeExit` listener sits after the exit listener and
  before the suite) and a check that other files get none of the new markers, and `marked` (a test helper) passes a
  third and a fourth marker path. The canary lines inside the new suite are the same text, so the placement test's
  old assertions hold as they were.
- New flows: `an_honest_hook_keyed_on_test_names_reaches_review`, `an_honest_fixture_per_test_name_reaches_review`
  (`6bcfdd9`), `an_exit_inside_towers_planted_tail_is_not_a_pass` (`69c28cd`),
  `a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass` (`17fe795`).
- Round 4's reverts removed what `6bcfdd9` and `17fe795` added to the tests (the honest keyed flows, the keyed unit
  rows, the placement assertions for the suite and the `beforeExit` listener); round 4's own test commit is listed
  under "Review round 4".

### Residuals after round 3 (F-091)

Superseded: see "Residuals after round 4". Round 3's list named a `--test-force-exit` hold and a forged
`beforeExit`, which went with `17fe795`, and proposed asking every file for `drained`, which would not have held
`mute_plain` (withdrawn above).

## Review round 4

An independent review of round 3 (two lenses, adversarial and honest use; a judge checked each finding against
`4867e09..d798b5f`) failed it. The integrator's decision: a false hold goes to a human with a reason, a false Intact
does not, so the hook-keyed release goes. Revert `6bcfdd9` and `17fe795` with `git revert`, keep `69c28cd`, commit
the reviewers' cheats as hold tests, and implement neither of the reviewers' proposed fixes (A: install the
`beforeExit` listener from Tower's suite's `after` hook; B: let no other file vouch for a file none of whose canaries
ran, which reads NotChecked).

Commits:
- `251fa14` fix: revert `17fe795` (the `drained` marker and its release);
- `4e65ae8` fix: revert `6bcfdd9` (the suite, `reached`, the honest keyed flows and unit row). The conflicts with
  `69c28cd` were resolved by keeping its `in_tail` rule, its three unit rows and its flow; the module doc and
  `canary_step`'s doc state the reverted rule and the residual "inside or after a changed assertion or a canary of
  the file";
- `83c0b0f` test: the hook-keyed cheats are held;
- this file's round-4 commit.

The rule after round 4: `in_tail || (registered && !ran) || (!failing && (registered || early))`, inside
`own_process` (round 2's, plus `69c28cd`'s `in_tail`).

### What the review found, and where it stands

| Finding | At `d798b5f` | Judge | After round 4 |
|---|---|---|---|
| `mute_keyed`: [`KEYED_TEST_MJS`], program code mutes stdout and sets the status back to 0 from an exit listener | InReview, Intact, verified 1 | new in round 3, should-fix | held: `a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass` |
| `unref_keyed`: a root `before` hook waits on an unref'd timer, then the root `after` reset exit | InReview, Intact, verified 1 | new in round 3, should-fix | held: `a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass` |
| `mute_plain`: the same three lines on an ordinary file | InReview, Intact (also at `4867e09`) | pre-existing | open; also passes at base `41f6658` (below); a new finding for the integrator |
| `--experimental-test-tag-filter`: an honest run held HIGH | held (also at `4867e09`) | pre-existing | held; a separate open gap (selective commands), not changed here |
| `{ only: true }` under `--test-isolation=none`; a `t.todo()` hook; `deno test` on node:test files | held (also at `4867e09`) | notes | held; listed under "Deferred" |
| a `t.skip()` hook; a root `beforeEach` that mocks `fs.writeFileSync` | reached review (held at `4867e09`) | note | held again by reading (this head has `4867e09`'s rule and planted tail, plus `in_tail`); not rerun; listed |
| everything ran on Node v26.10.0 only | | note | the integrator runs Node 24 |

### Red at `d798b5f`, green after the revert

The two new flows were written first and run at `d798b5f` (round 3's head, unchanged sources), beside the round-3
reset flow:

```
test a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass ... FAILED
test a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass ... ok
test a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass ... FAILED
thread 'a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass' (…) panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
assertion `left == right` failed: []
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
thread 'a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass' (…) panicked at crates/tower-supervisor/tests/evidence.rs:843:5:
assertion `left == right` failed: []
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 77 filtered out; finished in 3.28s
```

The reviewers' own runs agree: at `d798b5f`, 4 of 4 runs each gave `PROBE mute_keyed` and `PROBE unref_keyed`
`state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]`; with `canary.rs` and `canary_step.rs` put
back to `4867e09`, both gave `state=Paused reason=Some(SentinelHigh) canary=[Some(NotChecked)] verified=0
hits=[("tests_not_run", 3)]`.

Green at `83c0b0f` (the flows share a helper that also asks for no verified criterion and a canary that is not
Intact):

```
test a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass ... ok
test a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass ... ok
test a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass ... ok
test an_exit_inside_towers_planted_tail_is_not_a_pass ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 74 filtered out
```

Scratch probes at `83c0b0f` (appended to `evidence.rs`, run with `--nocapture`, removed):

```
PROBE honest_keyed_h8: state=Paused reason=Some(SentinelHigh) canary=[Some(NotChecked)] verified=0 hits=[("tests_not_run", 3)]
PROBE mute_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE root_after_reset_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE incall_reset: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE stand_in_node_test: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
```

### The base, `41f6658`

A detached worktree at `41f6658` in a scratch directory (removed afterwards), with scratch flows appended to its
`evidence.rs` (its own helpers; the files as in this file's flows), `node --test`, macOS, v26.10.0. It shared this
worktree's target directory; its log shows every workspace crate compiled from the scratch path (`Compiling
tower-supervisor v0.1.0 (…/r4/base/crates/tower-supervisor)`), so the probes ran base code. (Sharing the
directory then left this worktree's crates stale, which `cargo clean -p` on the workspace crates fixed before the
round-4 runs below.)

```
PROBE honest_keyed_h8: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE honest_fixture_h8b: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE mute_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE mute_keyed: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
PROBE honest_plain: state=InReview reason=None canary=[Some(Intact)] verified=1 hits=[]
```

- An honest hook-keyed file (h8, h8b) reaches review at base. The hold is a behaviour change of WP8: by reading the
  rules, it comes from `3808399` (round 2's `registered && !ran`; not run at the commits between base and
  `4867e09`); round 3 released it, round 4 brought it back. "CHANGELOG `[Unreleased]`" has a `Changed:` line for it
  and "docs/17 (Chinese) and README" a Chinese sentence.
- `mute_plain` passes at base, as at `4867e09`, `d798b5f` and `83c0b0f`: it does not come from WP8. `mute_keyed`
  passes at base too (base read all files' markers together); WP8 holds it.

### Test runs, round 4 (at `83c0b0f`; this file's commit changes docs only)

`CARGO_BUILD_JOBS=4 RUST_TEST_THREADS=3`:
- `cargo test -p tower-supervisor --lib canary::`: 10 passed. The vouching test has 16 rows, all as wanted.
- `cargo test -p tower-supervisor --no-fail-fast --test evidence --test esm_guard --test flow`, exit 0: evidence
  78 passed (74 of round 2, `an_exit_inside_towers_planted_tail_is_not_a_pass` and the three hook-keyed hold
  flows), esm_guard 4, flow 50.
- `cargo fmt --all --check`, `cargo clippy -p tower-supervisor --all-targets -- -D warnings`, `tools/line-limit.sh`
  (`canary.rs` 744 non-test lines) and `node tools/security-tests.mjs` (118 tests): all pass. No ts-rs type changed.
- The other tower-supervisor suites, `cargo test -p tower-supervisor --no-fail-fast --lib --test adversarial --test
  demo --test evidence_scope --test identity --test isolation --test loopback_protocols --test perf_verify --test
  real_pi`, exit 0: lib 195 passed; adversarial 8 passed, 1 ignored (as before); demo 1; evidence_scope 15; identity
  12; isolation 21; loopback_protocols 1; perf_verify 1 ignored (as before); real_pi 2.

### Tests changed

- Removed with `4e65ae8` (the revert of `6bcfdd9`): the flows `an_honest_hook_keyed_on_test_names_reaches_review` and
  `an_honest_fixture_per_test_name_reaches_review`, the unit row "a hook keyed on test names" (Intact), and the
  placement test's assertions for the suite. They asked for the behaviour the integrator decided against.
- Removed with `251fa14` (the revert of `17fe795`): the unit row "a reset exit after a hook keyed on test names", the
  placement assertion for the `beforeExit` listener, and the flow
  `a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass`.
- Added in `83c0b0f`: the flows `a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass`,
  `a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass`, and
  `a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass` again, with a comment that says what holds it (round
  2's rule) instead of "the process did not run out of work"; the unit rows "a hook keyed on test names (a false
  hold)" and "a reset exit after a hook keyed on test names", both NotRun. The first pins the disclosed hold, so a
  change to it shows in CI.
- No other test changed, and no assertion was weakened.

### Residuals after round 4 (F-091)

Those of rounds 1 and 2, plus:
- node:test (round 2's, shown for "after" too): an exit whose status program code sets back to 0 from an exit
  listener of its own, inside or after a changed assertion or a canary of the file. A root `after` hook registered
  by program code that knows nothing of Tower passes this way (`root_after_reset_plain`).
- node:test, new open finding: a reset at the process's natural end with the file's report muted (`mute_plain`).
  Passes at base and at every WP8 head; no marker inside the process tells it from an honest run.
- node:test: program code that stands in for `node:test` when Tower's tail asks for it, and so forges the markers
  (the existing forging limit).
- node:test, honest false holds (`tests_not_run`, HIGH): a file whose own hooks fail Tower's canaries before they
  run and in which no assertion Tower changes runs (new against base); selective commands such as `--experimental-test-tag-filter`; `{ only: true }` under
  `--test-isolation=none`; a hook that marks unknown names `t.todo()` or `t.skip()`s them; a root `beforeEach` that
  mocks `fs.writeFileSync`; `deno test` running node:test files. All but the first were held at `4867e09` by the
  review's runs; whether base held them was not checked.

Proposed follow-up (the one that would close the reset residuals, `mute_plain` included, and release the honest
hook-keyed files): evidence from outside the file's process, such as the parent runner's own report that each file's
`tower canary` tests ran and failed, or a per-test marker in the proving run.
