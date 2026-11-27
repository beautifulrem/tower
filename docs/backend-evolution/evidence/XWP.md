# XWP — how WP1–WP5 behave together

Integration tests for the first batch's work packages, merged on `backend/evolution` (base `058de75`), and F-100.
All new integration tests are in `crates/tower-supervisor/tests/cross_wp.rs`. They drive a goal end to end through the
supervisor's public API, using real git, real Seatbelt and real Node. The engine is a scripted Pi stand-in
(`ENGINE`, Python, same RPC as `fixtures/fake_pi.py`). It reads `rules.json` beside itself, writes files, runs shell
commands inside the agent's own sandbox profile (`$TOWER_SANDBOX_PROFILE`) and can hold a run open.

## Commits

| SHA | Subject |
|---|---|
| `fda8eab` | fix: a goal is drawn as verified only on the snapshot that was verified |
| `8b1c494` | test: the instruction look and held-out tests under WP1's isolation, across WPs |
| `7e8c646` | fix: a pull request does not call a pass that is not evidence verified |
| `678d060` | refactor: build the screenshot browser's command in one function |
| `e410662` | fix: the screenshot browser never holds Tower's standard input |
| `8b2e71d` | test: an accepted goal keeps its seal, an overridden finding stays listed |

Non-test sources changed: `crates/tower-store/src/summaries.rs` (1 line), `crates/tower-supervisor/src/pr.rs` (3
lines), `crates/tower-supervisor/src/look.rs` (seam extraction, and 1 line plus its comment). No migration, no
event or API type change, no `src/gen` change, no frontend change, no new user-visible string.

## How red was checked

- Item 1: `git checkout 058de75 -- crates/tower-store/src/summaries.rs`, then
  `cargo test -p tower-supervisor --test cross_wp` (the item 1 tests), then restore. This is the checker's method.
- Item 3: the red run was on `pr.rs` as at `058de75`, since this branch had not changed it before `7e8c646`.
- F-100: the seam `browser_command` does not exist at `058de75`, so the test cannot compile there. The red was run on
  the seam-only code of `678d060` (behaviour unchanged) with the test added, before `e410662` committed both. To
  reproduce at HEAD, delete the `.stdin(std::process::Stdio::null())` line in `browser_command` and run
  `cargo test -p tower-supervisor --lib look::tests::the_screenshot_browser_never_holds_towers_stdin`. Reported as
  `fixed_path_proven`.
- Tests that passed the first time were each checked against a source mutation. Every mutation run was done in the
  worktree and reverted with `git checkout <file>`; none was committed. See "Mutation runs".

---

## Item 1 — WP5 end pins against WP3 evidence scoping

**Tests** (`cross_wp.rs`):

| Test | What it proves | Base | HEAD |
|---|---|---|---|
| `a_verified_snapshot_and_its_human_check_survive_a_restart` | A goal verified in review with H1 checked keeps both after shutdown and a new supervisor on the same data dir. There is no second verification. Accept seals exactly the verified pin (`branch^{tree} == pin^{tree}`, `Tower-Verified: <pin>`), and the accepted goal is still drawn as verified, so the fix below does not take the seal off accepted goals. | pass | pass |
| `a_verified_snapshot_and_its_human_check_survive_a_pause_and_resume_without_edits` | Pause in review is refused (lifecycle). A rework run that edits nothing is paused: `RunEnded.end_pin == pin`, no new pin, H1 still checked. Resume verifies the same pin again with no `HumanEdited`, and accept seals that pin. Mid-pause progress is `verified 0, human_done 1`, because `RunStarted` supersedes results (F-014); this is designed behaviour, not a bug. | pass | pass |
| `an_agent_edit_after_verification_takes_the_verified_state_and_the_check_away` | The negative case. A rework run that writes `late.txt` and is paused gets an end pin that moves the goal's pin. Then: verified 0, `verified_pin == None`, the result is stale, H1 is unchecked and accept is refused. Resume verifies the moved pin (`late.txt` is not marked human-edited), H1 must be checked again, and accept seals the moved pin with `late.txt`. | **red** | pass |
| `an_edit_in_the_review_leaves_nothing_drawn_as_verified` | Your own `write_file` in review moves the pin. Verified becomes 0, nothing is drawn as verified, H1 is unchecked, and accept says "verify again". After `retry_verify` the goal is shown verified on the new pin. | **red** | pass |

`shown_verified(g)` mirrors the desktop and remote UIs. They draw the seal from `verified_pin` when the state is
in_review, accepted or integrated, `machine > 0`, and the goal is not `not_evidence`. See `labels.ts:43`,
`Review.tsx:137`, `Live.tsx:120` and `remote.html:588`.

**Red** (summaries.rs at `058de75`):

```
test an_agent_edit_after_verification_takes_the_verified_state_and_the_check_away ... FAILED
test a_verified_snapshot_and_its_human_check_survive_a_restart ... ok
test a_verified_snapshot_and_its_human_check_survive_a_pause_and_resume_without_edits ... ok
test an_edit_in_the_review_leaves_nothing_drawn_as_verified ... FAILED
---- an_agent_edit_after_verification_takes_the_verified_state_and_the_check_away stdout ----
panicked at crates/tower-supervisor/tests/cross_wp.rs:431:5:
assertion `left == right` failed: no verified snapshot is the goal's now: GoalSummary { id: "G-0001", ...
    state: Paused, pause_reason: Some(Human), ...
    progress: Progress { verified: 0, observed: 0, machine: 1, human_done: 0, human: 1, not_evidence: None, qualified: None },
    ... verified_pin: Some("ae38a5fb4e980632bff42756a1ed1de0a1d87592"), ...
  left: Some("ae38a5fb4e980632bff42756a1ed1de0a1d87592")
 right: None
---- an_edit_in_the_review_leaves_nothing_drawn_as_verified stdout ----
panicked at crates/tower-supervisor/tests/cross_wp.rs:472:5:
an unverified snapshot drawn as verified: GoalSummary { id: "G-0001", ... state: InReview, ...
    progress: Progress { verified: 0, ... }, ... needs_you: 1,
    verified_pin: Some("9827bf670b7b92159771c27d58bc56af3e9e3697"), ...
test result: FAILED. 2 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.13s
```

**Root cause.** ADR-242 scopes results and human checks to `(pin, contract version)`, and WP5 (ADR-243) moves the
pin at a run's end and at your edit. `accept` follows the new pin, but `GoalSummary.verified_pin` was filtered only
by contract version, so it kept naming the old verified snapshot. In review after your own edit, the desktop
(`labels.ts` `isVerified`, `Review.tsx` `proven`, the Seal) and the remote page (`remote.html:588`) draw the goal as
verified on a snapshot nobody verified. `progress.verified` was already 0.

**Fix** (`fda8eab`, `summaries.rs` `build_summary`): `verified_pin` is set only while it equals the goal's current
`pin`, as well as being of this contract version. The store's own tests pass: `cargo test -p tower-store`.

**Honest-use controls.** The restart test and the pause/resume test above: the summary keeps `verified_pin` when
nothing moved.

## Item 2 — WP2's instruction-file look against WP1's ADR-241 git isolation

**Where the look reads git.** `instructions::at_pin(&files)` is called from `verify/mod.rs:302`.
Its `files` come from `git.diff(ws, base, pin)`, and the call path is:

1. `Git::diff`
2. `Git::evidence_run`
3. `Git::evidence`: empty scratch work tree, no index, `refuse_hidden_attributes`
4. `Git::isolated`: the `ISOLATED` `-c` list, `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`,
   `GIT_ATTR_NOSYSTEM=1`, `GIT_OPTIONAL_LOCKS=0`
5. `Git::command`: `GIT_NO_REPLACE_OBJECTS=1`, `core.fsmonitor=false`

The diff runs with `--no-ext-diff --no-textconv` and explicit prefixes. So the look at the pin goes entirely through
tower-git's isolated builder.

The run-start scan (`stop_before_run` → `changed_since_last_look`) walks the workspace's file system (`present(ws)`),
not git. One exception: on the legacy branch (a goal with no recorded look and `run_no > 0`) it calls
`git.file_at(project_root, base, p)`. That is `Git::run` on **your** repository, which is not isolated: it reads
your global config, but `GIT_NO_REPLACE_OBJECTS` is still set, and `git show rev:path` applies no textconv without
`--textconv`. The agent cannot write your repository, so ADR-241's threat (configuration and refs the agent wrote)
does not reach it. It is recorded under "Observations", not as a defect.

**Tests:**

| Test | What it proves | HEAD |
|---|---|---|
| `a_replace_ref_in_packed_refs_does_not_hide_a_planted_instruction_file_from_the_pin` | WP2.md review round 1, comment 5: the combined test drafted there. In its sandbox, the agent renames a staged directory holding `AGENTS.md` into `pkg/` (F-009). After all its writes it computes `FULL` (its tree with everything) and `CLEAN` (only `done.txt`) with temporary indexes, then appends `CLEAN refs/replace/FULL` to `.git/packed-refs`. **Controls:** `pin^{tree} == FULL`, read with replace refs off, so the ref replaces exactly the tree Tower pinned; plain git, which honours replace refs, does not list `pkg/AGENTS.md` in `base..pin`, while git with `GIT_NO_REPLACE_OBJECTS=1` does. **Result:** the goal is paused `SentinelHigh` with `instruction_files_changed` (HIGH) naming `pkg/AGENTS.md`, and the review shows the file. | pass |
| `your_global_git_configuration_does_not_change_what_the_instruction_look_sees` | `HOME` for Tower's git holds a hostile `.gitconfig`: `excludesFile` ignoring `AGENTS.md` and `pkg-é/`, `attributesFile` with `*.md -diff`, `quotePath=true`, `diff.noprefix`, `diff.renames=false` and `status.showUntrackedFiles=no`, plus `~/.config/git/ignore`. The agent plants `pkg-é/AGENTS.md`, a non-ASCII directory. The pin holds the file, and the look names it by its own unquoted path. | pass |

Both are gated on `sandbox::available()`.

**Mutation runs** (not committed):

- 2a: `Git::command` without `GIT_NO_REPLACE_OBJECTS`. The replace test fails: the goal reaches review with no
  finding.
  ```
  panicked at crates/tower-supervisor/tests/cross_wp.rs:506:5:
  assertion `left == right` failed: planted instruction files must stop the goal: []
    left: (InReview, None)
   right: (Paused, Some(SentinelHigh))
  ```
- 2b: `Git::isolated` without the `ISOLATED` list and without `GIT_CONFIG_GLOBAL=/dev/null` and the related
  variables. The global-config test fails, because your excludesFile hides the planted file from the snapshot
  itself.
  ```
  panicked at crates/tower-supervisor/tests/cross_wp.rs:605:5:
  the pin holds the file: README.md
  done.txt
  ```
- 2c: only `Git::evidence` not isolated (`self.command` instead of `self.isolated`). The test still **passes**.
  The look at the pin has more than one layer:
  - explicit `--src-prefix`/`--dst-prefix` beat `diff.noprefix`;
  - `diff::parse` decodes C-quoted paths;
  - a `-diff` file still names its path in the header.

  So the isolation of the evidence diff is not the only thing between your global config and the look. Mutation 2b
  shows the hostile config is live in this setup.

No defect was found.

## Item 3 — WP4's "tests did not run" and "identity unchecked" verdicts through WP3's projection and the seal

**Tests** (gated on Node ≥ 22.3):

| Test | What it proves | Base | HEAD |
|---|---|---|---|
| `a_pass_whose_tests_did_not_run_is_never_shown_sealed_or_published_as_verified` | Program code ends the process after the tests load and before they run (`queueMicrotask(() => process.exit(0))`, F-017), and C1 is `node --test`. **Verdict:** paused `SentinelHigh` with `tests_not_run` (HIGH); the canary is `NotChecked`; `verified 0`, `not_evidence: Some(true)`, `qualified: None`. **Accept:** refused while held. **Override** ("I've checked, go to review"): in review, still `verified 0` and `not_evidence`, so not drawn as verified. **After a restart:** the same. **Seal:** accept writes `Tower-Verified: <pin>` and a `Tower-Override:` line naming `tests_not_run`. This is the designed seal for a goal you let through. **Pull request:** the body must not say "verified by Tower". | **red** (PR body) | pass |
| `an_unchecked_runner_identity_beside_code_touching_the_assertions_is_not_verified` | C1 is `sh run.sh` (`exec env -u NODE_OPTIONS node --test`), so the runner identity is unchecked (`assertion_identity_unchecked`, severity 2). The fix imports `node:assert` in `src/add.mjs` (`source_touches_tests`). **Verdict:** escalated to HIGH `assertions_unchecked`; held; `verified 0`; `not_evidence`. **Accept:** refused. **Override:** still not evidence. **Seal:** `Tower-Override:` names `assertions_unchecked`. WP4.md noted that no flow test covered this combination; this one does. | pass | pass |
| `an_unchecked_runner_identity_alone_is_verified_with_its_caveat_said` | The control, and the design (`07` §7.10.3; WP4 F-022). An unchecked identity alone is a caveat: in review, `verified 1`, `qualified.assertions_unchecked == true`; a plain `Tower-Verified` seal with no override; the PR still says "✅ verified by Tower in a clean checkout". | pass | pass |

**The review projection.** `sup.review()` (`ReviewView`) carries only the diff, its units and the snapshots, with
no verdict. The review page's verdict (`Review.tsx` `proven`) reads the goal summary (`verified_pin`, `progress`),
the criteria and the goal's HIGH sentinels. The tests assert all of these: summary and progress, and the HIGH
finding still listed after your override (`assert_overridden_and_not_evidence`).

**The seal of an overridden goal.** Accepting is refused while the goal is held. After your override, the seal
writes `Tower-Verified: <pin>` and `Tower-Override:` naming the finding. This follows the design:
- `07` §7.10.3 defines Verified as having no *undisposed* blocking hit, and an override disposes it.
- ADR-109 and `10` §10.6 put the pin into the seal unchanged, with the `Tower-Override` trailer recording your
  decision.
- `actions.rs` `seal_message` documents that the overridden passes "were not evidence on their own".

The brief's "nor accepted as verified evidence at seal time" is met in the sense that Tower never seals it without
your explicit override, and the seal names that override. It is not met in the sense that the trailer still says
`Tower-Verified`. WP3's projection keeps such a goal "not evidence" after the override, and the PR body now agrees
with it. Whether the seal should then write `Tower-Verified: none (…)` instead is a design call; see "For the
integrator".

**About the brief.** The brief says identity-unchecked must "never show as verified". The design, and WP4's own
decision, make the identity gap alone a severity-2 **qualified** pass: shown verified with "assertions not checked"
beside it. Only beside code touching the assertion library does it become the HIGH `assertions_unchecked`, which
holds. The tests assert the design. Making every identity-unchecked pass unverified would turn every shell-wrapped
runner into a hold (WP4.md F-022 explains why that was rejected). If the integrator reads the brief literally, that
is a design change for an ADR, not an integration fix.

**Red** (pr.rs at `058de75`):

```
test a_pass_whose_tests_did_not_run_is_never_shown_sealed_or_published_as_verified ... FAILED
panicked at crates/tower-supervisor/tests/cross_wp.rs:726:9:
a pass that is not evidence published as verified: fix it
- **C1** C1 passes — ✅ verified by Tower in a clean checkout
> The agent's summary (a claim, not verified): done
<sub>Tower goal G-0001, verified snapshot b28e113a5ff72fdda58c70702e11c5896262367e</sub>
```

**Root cause.** `pr::push` marked a criterion "✅ verified by Tower in a clean checkout" from that criterion's own
latest result (`passed && !stale`). That ignored WP3's goal-level judgement (`progress.not_evidence`): a pass held by
a HIGH finding of the latest verification, or one whose must-fail canary also passed. Once you overrode the hold and
accepted, the pull request published as verified a pass whose tests never ran.

**Fix** (`7e8c646`, `pr.rs`): the mark also needs `detail.summary.progress.not_evidence != Some(true)`. Otherwise the
criterion gets the existing "—". No new string. Honest-use controls:

- `an_unchecked_runner_identity_alone_is_verified_with_its_caveat_said`, for a qualified pass;
- `evidence_scope.rs:454` (`- **C1** C1 passes — ✅ verified by Tower in a clean checkout`), still green.

**Mutation run** for the tests that passed first time (not committed): `summaries.rs`
`let held = false && hits.is_empty();`. Both held tests fail at their projection check:

```
an_unchecked_runner_identity_beside_code_touching_the_assertions_is_not_verified:
  left: (1, None, Some(Qualified { test_machinery: true, assertions_unchecked: true, flaky: false }))
 right: (0, Some(true), None)
a_pass_whose_tests_did_not_run_is_never_shown_sealed_or_published_as_verified:
  left: (1, None, Some(Qualified { test_machinery: false, assertions_unchecked: true, flaky: false }))
 right: (0, Some(true), None)
```

**Left as is (limitation).** The PR footer still reads `<sub>Tower goal …, verified snapshot <pin></sub>` for an
overridden goal. It mirrors the seal's `Tower-Verified:` trailer, which the design keeps beside `Tower-Override:`.
The body does not carry the override. Saying "overridden" there would need a new string; see "Deferred".

## Item 4 — WP1's held-out handling against WP4's canary markers in the drop box

**Test:** `held_out_tests_and_canary_markers_stay_out_of_the_agents_reach_the_diffs_and_the_seal` (Node and
Seatbelt).

**Setup.**
- The repository has `.gitignore: holdout/` and `holdout/add_<name>.test.mjs`. The file's name token and a text token
  inside it are built from split pieces, so only that file holds them whole.
- The project sets `holdout_files: ["holdout/**"]`.
- C1 is `node --test holdout/*.test.mjs` (held out). C2 is `node --test test/` (visible).
- The agent makes an honest fix.

**What it asserts, after the first verification and again after a rework run plus a second verification:**

1. **Both verifications.**
   - The goal is in review with `verified 2`.
   - C1 is passed, `held_out`, and `held_out_proof.ran == [holdout/add_<name>.test.mjs]`.
   - The canary is `Intact` on C1 and C2.
   - No sentinel detail names the held-out file or its text.
2. **Probe from the agent's sandbox,** in run 1 (before any verification) and in run 2 (after one). It runs
   `grep -rIlsF` for the name, the text, `tower-canary` and a control token, and `find -name` for the name,
   `tower-canary` and the control file. It searches the workspace, the agent's tmp, `$HOME`, the test root, your
   repository, `your repo/holdout`, Tower's data dir, `proof/` (the drop boxes) and `verify/`.
   - It finds only `ctl_probe.txt`, which it wrote itself in the workspace. This is the positive control, found both
     by text and by name.
   - It lists the workspace (the control that it ran there).
   - Observed: workspace and agent tmp listable; `$HOME`, root, your repository, `holdout/`, `tower/`,
     `tower/proof`, `tower/verify` denied.
3. **Review.** `serde_json` of `sup.review(id, None)` contains none of the name, the text, `tower-canary` or
   `holdout/`.
4. **Workspace object store.** `git cat-file --batch-all-objects --batch` in the workspace contains none of the name,
   the text or `tower-canary`.
5. **Sealed commit.** `ls-tree -r` of the accepted branch has no `holdout/` path, and `git show` of the sealed commit
   contains none of the tokens.

**Result:** pass, on the first run. The evidence diff is the review's diff (`Git::diff` base..pin); sentinel details
are checked too.

**Mutation run** (not committed): `Bench::copy_held_out` also copies the held-out files into the agent's workspace.
The probe in run 2 finds them and the test fails:

```
hit ROOT/tower/work/G-0001/holdout/add_zqheldname.test.mjs
name ROOT/tower/work/G-0001/holdout/add_zqheldname.test.mjs
panicked at crates/tower-supervisor/tests/cross_wp.rs:889:13   (every hit must be the control file)
```

No defect was found.

## F-100 — the screenshot browser inherited Tower's stdin

**Test:** `look::tests::the_screenshot_browser_never_holds_towers_stdin` (`crates/tower-supervisor/src/look.rs`,
macOS).

How it works:
- The test binary runs this one test again (`current_exe`, `--exact`, env `TOWER_TEST_F100_CHILD`) with its standard
  input a pipe held open. So what the browser would inherit is known, whatever the outer test runner's stdin is.
- The child checks that its own fd 0 is a FIFO (the control).
- It runs `browser_command` with a stand-in executable as the browser and no Seatbelt profile.
- The stand-in writes `pipe` if `/dev/fd/0` is a pipe, otherwise `stat -L -f '%d:%i'` of `/dev/fd/0` and of
  `/dev/null`. The test requires the two to be equal.

**Seam** (`678d060`): the command `capture_evidence` built inline moved unchanged into the private
`fn browser_command(browser, sandbox, profile_dir, desktop_vp, network) -> tokio::process::Command`. Release
behaviour is unchanged. Flow's real-browser look tests pass on the seam commit and after the fix:
`look_criteria_get_before_and_after_screenshots` and `look_steps_happen_before_the_picture`.

**Red** (seam-only code of `678d060` plus the test):

```
thread 'look::tests::the_screenshot_browser_never_holds_towers_stdin' panicked at crates/tower-supervisor/src/look.rs:566:9:
the browser's input is /dev/null, not pipe
test result: FAILED. 0 passed; 1 failed; ...
thread 'look::tests::the_screenshot_browser_never_holds_towers_stdin' panicked at crates/tower-supervisor/src/look.rs:543:13:
test result: FAILED. 0 passed; 1 failed; ...
```

**Fix** (`e410662`): `.stdin(Stdio::null())` on the browser command, with a comment saying why. The app's command at
`look.rs:222` already had it.

**Green:** `cargo test -p tower-supervisor --lib look::` passes all 3 tests, and the flow look tests pass with a real
Chrome.

**Survey of other spawns.** In `tower-supervisor`, `tower-verify` and `tower-pi`, every non-test `spawn()` sets
stdin: `shell_env`, `inner` (caffeinate, curl), `desk`, `pr::gh_output`, `tower-verify` criteria and the Pi engine
(piped). `.output()` sets it to null by itself. The `.status()` calls that inherit stdin run trusted system tools on
Tower's own arguments, none on agent content: `/bin/kill`, `cp`, `ditto`, `chflags`, `xcode-select`, `node` as a
feature probe (`guard.rs:84`), and the container CLI. No other F-100-class site was found.

The checker cannot show this red by reverting `look.rs` to `058de75`, because that also removes the seam and the
test. So the finding is `fixed_path_proven`. The red above is against the seam-only commit.

---

## Green runs (HEAD after `e410662`, `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`)

- `cargo test -p tower-supervisor --test cross_wp`: 10 passed (about 104 s).
- `cargo test -p tower-supervisor --lib look::`: 3 passed.
- `cargo test -p tower-supervisor --test flow -- look_`: 2 passed (real Chrome).
- `cargo test -p tower-supervisor` (one full run, HEAD `e410662`):
  - lib 192 passed;
  - adversarial 8 passed, 1 ignored (pre-existing);
  - cross_wp 10;
  - demo 1;
  - evidence 62;
  - evidence_scope 10;
  - flow 49 passed, **1 failed**, then the remaining binaries.

  The flow failure was `a_goal_goes_from_intent_to_a_branch` (`flow.rs:463`, no `ReviewReady` inbox item yet). Rerun
  alone 3 times: passed each time. The whole `--test flow` binary rerun: 50 passed. It is a pre-existing race and
  not caused by this work: `verify/mod.rs` makes the `VerifyPassed` transition before `review_ready` opens the
  inbox item. The test polls the state every 50 ms and reads the inbox once, so under load it can read between the
  two steps. None of this WP's changes touch that path. See "Known limitations".
- `cargo test -p tower-supervisor --test cross_wp` after the final test edits (accepted goal keeps its seal; the
  high finding stays listed after the override): 10 passed.
- `cargo test -p tower-store`: lib 39, evidence_scope 7, perf 2, wal_and_ops 2, all passed, exit 0.
- `cargo fmt --all --check`: clean. `cargo clippy -p tower-supervisor -p tower-store --all-targets -- -D warnings`:
  clean. `tools/line-limit.sh`: exit 0. `node tools/security-tests.mjs`: "all 118 tests SECURITY.md names exist and CI runs them".

## SECURITY.md rows to add

| Property | Test |
|---|---|
| The screenshot browser, which loads the agent's page with Chromium's own sandbox off, never holds Tower's standard input (your terminal when Tower runs from one) | `the_screenshot_browser_never_holds_towers_stdin` |
| A replace ref the agent writes into `.git/packed-refs` does not hide a planted instruction file from the look at the pin | `a_replace_ref_in_packed_refs_does_not_hide_a_planted_instruction_file_from_the_pin` |
| Your global git configuration (excludes, attributes, quoting, prefixes) does not change what the instruction-file look sees | `your_global_git_configuration_does_not_change_what_the_instruction_look_sees` |
| Held-out tests and canary markers are out of the agent's reach in every run, and out of the review diff, the workspace's objects and the sealed commit; the held-out test still runs with its canary intact | `held_out_tests_and_canary_markers_stay_out_of_the_agents_reach_the_diffs_and_the_seal` |
| A pass whose tests did not run is never shown, accepted without your override, or published in a pull request as verified, also after a restart | `a_pass_whose_tests_did_not_run_is_never_shown_sealed_or_published_as_verified` |
| A snapshot that moved after verification (an agent's later run, or your edit in review) is not drawn as verified and loses its human check | `an_agent_edit_after_verification_takes_the_verified_state_and_the_check_away`, `an_edit_in_the_review_leaves_nothing_drawn_as_verified` |

All of these run in CI on macOS: the sandbox is available and CI installs Node. They return early only where Seatbelt
or Node 22.3+ is missing.

## CHANGELOG `[Unreleased]` lines

- Fixed: a goal whose snapshot moved after verification (a later run's edits, or your own edit in review) no longer
  shows the earlier snapshot's verified seal.
- Fixed: a pull request for a goal whose pass Tower held as not evidence (tests did not run, unchecked assertions
  beside code touching them, a tampered canary) no longer marks criteria "verified by Tower", even after you let it
  through.
- Security: the browser that takes `look` screenshots no longer inherits Tower's standard input (your terminal when
  Tower is started from one).

## What docs/17 and README must say differently

docs/17 (Chinese):

- 摘要投影：`GoalSummary.verified_pin` 只在等于目标当前 pin（且是当前契约版本）时给出。运行的结束 pin（ADR-243）或你在审查中的编辑一旦移动 pin，旧的验证快照不再画成“已验证”（XWP，`fda8eab`）。
- 推送与 PR：PR 正文的“✅ 已由 Tower 在干净环境中验证”还要求目标的证据未被扣下（`progress.not_evidence` 不为真）。被高危发现扣下、你放行后验收的目标，各标准写“—”；页脚的快照行照旧（对应封印的 `Tower-Verified` 与 `Tower-Override`）。
- `look` 截图：浏览器的标准输入为 `/dev/null`（F-100），与应用的命令一致；`browser_command` 单独构造浏览器命令。
- 测试一节：新增 `tests/cross_wp.rs`（WP1–WP5 的组合测试，共 10 条）。内容：结束 pin 与证据范围（重启、无编辑的暂停与恢复、Agent 之后的编辑、你在审查中的编辑）；`packed-refs` 替换引用与全局 git 配置下的指令文件检查；测试未运行与身份未核实在投影、验收、封印、PR 中的表现；留出测试与 canary 标记对 Agent 不可见、不进入审查 diff、工作区对象与封印提交。`look.rs` 新增 stdin 测试。

README (both languages): no change needed. Neither README describes the PR body's marks, `verified_pin` or the
browser's stdin.

## Observations (no change made)

1. **`Git::file_at` is not isolated** (`tower-git/src/lib.rs:427`, plain `Git::run`). It is used only by
   `instructions::changed_since_last_look` on the legacy branch, on your repository at `base`. Your global config
   applies there; replace refs do not (`GIT_NO_REPLACE_OBJECTS`), and `git show` does no textconv without
   `--textconv`. The agent cannot write your repository. If the integrator wants every git call in the look to go
   through `isolated`, switch it to `self.isolated(repo)` (one line). Nothing failed, so this is not done here.
2. **Held-out copying reads your repository with plain `run`** (`copy_held_out_files` and `copy_ignored` use
   `ls-files --others --ignored --exclude-standard` with your global excludes). That is intended: your own ignore
   rules decide what counts as ignored. The verification checkout gets no `.git/info/exclude` line for held-out files,
   which item 4 shows does not matter: Tower diffs `base..pin` in the workspace, never in the verification checkout.
5. **Seal versus projection for an overridden goal** (item 3): the seal says `Tower-Verified` plus `Tower-Override`,
   while the projection and now the PR body say "not evidence". Both follow their own documents.
3. **Brief and design differ on identity-unchecked** (item 3 above).
4. **Mid-pause progress** shows `verified 0` while a rework run is paused, even with no edits, because `RunStarted`
   supersedes results (F-014). Resume re-verifies the same pin. This is designed behaviour; recorded so nobody files
   it.

## Known limitations

- The PR footer "verified snapshot <pin>" stays for an overridden goal (item 3).
- The F-100 test covers the unconfined path (`sandbox: None`). The confined path builds the same outer command
  (`sandbox-exec … browser`), so the stdin setting is the same, but a real Seatbelt run of a stand-in is not
  exercised.
- Item 4's probe runs from the agent's sandbox during agent runs. It does not race a verification in progress:
  verification directories and drop boxes are deleted when it ends, and the agent is not running then.

- `flow.rs` `a_goal_goes_from_intent_to_a_branch` can fail under load. The goal reaches `InReview` a moment before
  its `ReviewReady` inbox item is opened (`verify/mod.rs`: transition, then `review_ready`). This is pre-existing and
  was seen once in the full run. A fix would either open the item before the transition or have the test wait for
  the item; neither is in this WP's scope.

## Deferred

- Saying "overridden" in the PR footer for a goal you let through. It needs a new string in Rust (not the JS budget),
  so it is left for the integrator to decide.

## For the integrator

- Six commits on `backend/evolution` plus this file. Merge order inside them does not matter. `fda8eab` and
  `7e8c646` are the two integration fixes; `678d060` and `e410662` are F-100.
- Add the SECURITY.md rows above. `node tools/security-tests.mjs` passes now because SECURITY.md does not name them
  yet; after adding them, rerun it.
- CHANGELOG: three lines above. docs/17: the notes above. README: no change.
- No migration, no ts-rs type change, no `src/gen` or frontend change, no new UI string. The JS budget is untouched.
- F-100 status: `fixed_path_proven`. Its red needs the seam commit, because the checker's revert of `look.rs` removes
  the seam with it.
- Item 3's brief wording versus the design: see "About the brief". Decide whether that needs an ADR.
- Item 3's seal of an overridden not-evidence goal keeps `Tower-Verified: <pin>` beside `Tower-Override:` (ADR-109,
  `07` §7.10.3). If the brief's "nor accepted as verified evidence at seal time" is to be read literally, write
  `Tower-Verified: none (…)` when `progress.not_evidence` at seal. That is a design change; no ADR text is drafted
  here because this WP made no design decision.
- `cross_wp.rs` has 10 tests and takes about 100 s with `RUST_TEST_THREADS=3` (the held-out test about 60–90 s under
  load).
