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
| `d79122c` | docs: XWP evidence for the cross-WP tests and F-100 |
| `2806430` | fix: a pull request for a pass that is not evidence does not name a verified snapshot (review round 1) |
| `eefcf9b` | fix: the refusal check never reads Tower's standard input (review round 1) |
| `c4a3682` | test: the held-out probe asserts where the agent is refused, not only what it finds (review round 1) |
| `455cd47` | test: shown_verified draws what the interface draws, in every state (review round 1) |
| `a34d0d8` | fix: installing an ACP adapter does not hand npm Tower's standard input (review round 1) |

Non-test sources changed:
- `crates/tower-store/src/summaries.rs`: 1 line.
- `crates/tower-supervisor/src/pr.rs`: 3 lines, plus the footer in round 1.
- `crates/tower-supervisor/src/look.rs`: the seam extraction, and 1 line plus its comment.
- Round 1: one line plus a comment each in `crates/tower-supervisor/src/verify/bench/checks.rs` and
  `crates/tower-supervisor/src/acp_adapter.rs`.

No migration, no event or API type change, no `src/gen` change and no new user-visible string. No frontend change
is committed. A frontend fix that round 1 found necessary (the review's Verify sheet) is not byte-neutral, so it is
handed to the integrator; see "Review round 1", issue 1.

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

`shown_verified(g)` is what the interface draws as verified: `machine > 0`, a `verified_pin`, and not `not_evidence`.
See `labels.ts:43` (`machineVerified`), `Review.tsx:137` and `Live.tsx:120`. It has no state filter, because the
goal page (`GoalPage.tsx:140`) and the peek drawer (`PeekDrawer.tsx:99`) draw the seal from `verified_pin` in any
state, running and paused included. The phone page (`remote.html:588`) draws the same verdict, but only for goals
ready to accept. Corrected in round 1 (`455cd47`): the helper used to filter on in_review, accepted and integrated,
which the interface does not do.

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
| `a_pass_found_to_run_no_tests_is_not_shown_or_published_as_verified` (named `a_pass_whose_tests_did_not_run_is_never_shown_sealed_or_published_as_verified` until round 1) | Program code ends the process after the tests load and before they run (`queueMicrotask(() => process.exit(0))`, F-017), and C1 is `node --test`. **Verdict:** paused `SentinelHigh` with `tests_not_run` (HIGH); the canary is `NotChecked`; `verified 0`, `not_evidence: Some(true)`, `qualified: None`. **Accept:** refused while held. **Override** ("I've checked, go to review"): in review, still `verified 0` and `not_evidence`, so not drawn as verified. **After a restart:** the same. **Seal:** accept writes `Tower-Verified: <pin>` and a `Tower-Override:` line naming `tests_not_run`. This is the designed seal for a goal you let through. **Pull request:** no line outside the agent's quoted claim says "verified" (round 1; it first checked only "verified by Tower"). Not covered: a command that selects tests by name (see round 1, issue 3). | **red** (PR body; the footer too in round 1) | pass |
| `an_unchecked_runner_identity_beside_code_touching_the_assertions_is_not_verified` | C1 is `sh run.sh` (`exec env -u NODE_OPTIONS node --test`), so the runner identity is unchecked (`assertion_identity_unchecked`, severity 2). The fix imports `node:assert` in `src/add.mjs` (`source_touches_tests`). **Verdict:** escalated to HIGH `assertions_unchecked`; held; `verified 0`; `not_evidence`. **Accept:** refused. **Override:** still not evidence. **Seal:** `Tower-Override:` names `assertions_unchecked`. WP4.md noted that no flow test covered this combination; this one does. | pass | pass |
| `an_unchecked_runner_identity_alone_is_verified_with_its_caveat_said` | The control, and the design (`07` §7.10.3; WP4 F-022). An unchecked identity alone is a caveat: in review, `verified 1`, `qualified.assertions_unchecked == true`; a plain `Tower-Verified` seal with no override; C1's PR line still carries "✅ verified by Tower" and the footer names the verified snapshot. Since round 1 it asserts the mark, not the whole line, so it does not pin down the PR's missing caveat (open issue). | pass | pass |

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
test a_pass_whose_tests_did_not_run_is_never_shown_sealed_or_published_as_verified ... FAILED   (the test's name then)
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

**The footer (fixed in round 1, `2806430`).** The PR footer used to read `<sub>Tower goal …, verified snapshot
<pin></sub>` for an overridden goal too. It now reads `<sub>Tower goal …</sub>` when the pass is not evidence, and
when there is no verified pin, where it used to print an empty one. No new words. See "Review round 1", issue 2.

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
   - Since round 1 (`c4a3682`) the probe prints why `ls` failed. The test asserts "Operation not permitted" for
     `repo/holdout`, `tower` and `tower/verify` in both runs, and for `tower/proof` in run 2, after checking from
     outside that each exists. The existence check is needed because Seatbelt also answers EPERM for a missing path
     under a denied subpath: probe 1 printed EPERM for `tower/proof` before any verification had created it.
3. **Review.** `serde_json` of `sup.review(id, None)` contains none of the name, the text, `tower-canary` or
   `holdout/`.
4. **Workspace object store.** `git cat-file --batch-all-objects --batch` in the workspace contains none of the name,
   the text or `tower-canary`.
5. **Sealed commit.** `ls-tree -r` of the accepted branch has no `holdout/` path, and `git show` of the sealed commit
   contains none of the tokens.

**Result:** the committed test (`8b1c494`) passed when first run. The evidence diff is the review's diff (`Git::diff`
base..pin); sentinel details are checked too. Correction (round 1): the implementer's report also lists "the held-out
probe before its redesign" among the failures of one run with `pr.rs` at base. That was an uncommitted draft of
the probe, which failed once. Its output was not kept, so no cause is given here.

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

**Survey of other spawns (corrected in round 1).** The first version of this paragraph said "`.output()` sets it to
null by itself". That holds for `std::process::Command::output()`, not for tokio's, which sets only stdout and
stderr (`tokio-1.54.1/src/process/mod.rs:1065-1069`) and so leaves stdin inherited. Every
`tokio::process::Command::new` in the workspace (6 files, each read in context):

| Site | stdin |
|---|---|
| `tower-pi/src/engine.rs:126` | the Pi engine; piped |
| `tower-verify/src/lib.rs:137` | criteria; null |
| `look.rs:216` | the app; null |
| `look.rs:338/342` | the browser; null since `e410662` |
| `pr.rs:84/195/244/261/362` | every `gh` call goes through `gh_output`, which sets null |
| `verify/bench/checks.rs:38` | `confirmed_refusal`'s probe. **Inherited**, on a path the agent's output names: fixed in round 1 (`eefcf9b`), see issue 4 |
| `acp_adapter.rs:422` | `npm ci --ignore-scripts`, a trusted tool on a lockfile Tower checked. Inherited; set to null in round 1 for hygiene (`a34d0d8`) |

`std` spawns: every non-test `spawn()` sets stdin (`shell_env`, `inner` (caffeinate, curl), `desk`). `std`'s
`.output()` nulls it. The `.status()` calls that inherit stdin run trusted system tools on Tower's own arguments,
none on agent content: `/bin/kill`, `cp`, `ditto`, `chflags`, `xcode-select`, `node` as a feature probe
(`guard.rs:84`) and the container CLI. So do the desktop shell's `osascript` and `open -R`
(`apps/desktop/src-tauri/src/lib.rs:217`, `:505`). With round 1, no other F-100-class site is known.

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
| Held-out files are out of the agent's reach in its runs (your repository's held-out folder, Tower's data folder, its verification and drop-box folders are refused, not merely missing), and the held-out file's name and text and the canary's marker text never reach the workspace's objects, the review or the seal; the held-out test still runs with its canary intact | `held_out_tests_and_canary_markers_stay_out_of_the_agents_reach_the_diffs_and_the_seal` |
| A pass the canary finds ran no tests (`tests_not_run`) is held: not shown as verified, not accepted without your override, and not called verified in a pull request, also after a restart | `a_pass_found_to_run_no_tests_is_not_shown_or_published_as_verified` |
| The refusal check, which reads a path a failed run's own output names, never reads Tower's standard input (your terminal when Tower runs from one) | `a_refusal_the_output_names_is_checked_without_towers_stdin` |
| A snapshot that moved after verification (an agent's later run, or your edit in review) is not drawn as verified and loses its human check | `an_agent_edit_after_verification_takes_the_verified_state_and_the_check_away`, `an_edit_in_the_review_leaves_nothing_drawn_as_verified` |

All of these run in CI on macOS: the sandbox is available and CI installs Node. They return early only where Seatbelt
or Node 22.3+ is missing. The row for `a_pass_found_to_run_no_tests_is_not_shown_or_published_as_verified` is
deliberately narrower than its first draft: a command that selects tests by name is not covered (round 1, issue 3).

## CHANGELOG `[Unreleased]` lines

- Fixed: a goal whose snapshot moved after verification (a later run's edits, or your own edit in review) no longer
  shows the earlier snapshot's verified seal.
- Fixed: a pull request for a goal whose pass Tower held as not evidence (tests did not run, unchecked assertions
  beside code touching them, a tampered canary) no longer marks criteria "verified by Tower" or names a "verified
  snapshot", even after you let it through.
- Fixed: verification no longer reads from your terminal when Tower runs from one and a failed test's output names
  `/dev/stdin` as refused.
- Security: the browser that takes `look` screenshots no longer inherits Tower's standard input (your terminal when
  Tower is started from one).

## What docs/17 and README must say differently

docs/17 (Chinese):

- 摘要投影：`GoalSummary.verified_pin` 只在等于目标当前 pin（且是当前契约版本）时给出。运行的结束 pin（ADR-243）或你在审查中的编辑一旦移动 pin，旧的验证快照不再画成“已验证”（XWP，`fda8eab`）。
- 推送与 PR：PR 正文的“✅ 已由 Tower 在干净环境中验证”还要求目标的证据未被扣下（`progress.not_evidence` 不为真）。被高危发现扣下、你放行后验收的目标，各标准写“—”，页脚只写目标编号，不再写“verified snapshot <pin>”（没有验证 pin 时也是这样）。封印照旧写 `Tower-Verified` 与 `Tower-Override`。
- `look` 截图：浏览器的标准输入为 `/dev/null`（F-100），与应用的命令一致；`browser_command` 单独构造浏览器命令。
- 拒绝核实（`confirmed_refusal`）：在同一沙箱配置下读取失败输出点名的路径时，标准输入为 `/dev/null`。tokio 的 `output()` 会继承标准输入；`npm ci` 安装 ACP 适配器时也设为 `/dev/null`。
- 测试一节：新增 `tests/cross_wp.rs`（WP1–WP5 的组合测试与拒绝核实的 stdin 测试，共 11 条）。内容：结束 pin 与证据范围（重启、无编辑的暂停与恢复、Agent 之后的编辑、你在审查中的编辑）；`packed-refs` 替换引用与全局 git 配置下的指令文件检查；测试未运行与身份未核实在投影、验收、封印、PR 中的表现；留出测试与 canary 标记对 Agent 不可见、不进入审查 diff、工作区对象与封印提交。`look.rs` 新增 stdin 测试。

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
3. **Brief and design differ on identity-unchecked** (item 3 above).
4. **Mid-pause progress** shows `verified 0` while a rework run is paused, even with no edits, because `RunStarted`
   supersedes results (F-014). Resume re-verifies the same pin. This is designed behaviour; recorded so nobody files
   it.
5. **Seal versus projection for an overridden goal** (item 3): the seal says `Tower-Verified` plus `Tower-Override`,
   while the projection and now the PR body say "not evidence". Both follow their own documents.
6. **The seal while a rework run runs or is paused with no edits** (round 1, issue 6). The goal page and the peek
   drawer draw "Verified @pin" from `verified_pin`, while `progress.verified` is 0 because `RunStarted` superseded the
   results (observation 4). The pin they name was verified and is still the goal's, so the seal is true, but it
   sits beside a criteria bar showing 0. Predates XWP. Changing it is a frontend change that is not byte-neutral, or
   a change to what `verified_pin` means while results are superseded. Both are design calls for the integrator.

## Known limitations

- A command that selects tests by name (`selects_tests`: `--test-name-pattern`, `-k`, `::`, `--grep`, …) gets no
  `tests_not_run` finding, so a pass whose tests never ran counts as a qualified verified pass there (round 1,
  issue 3, observed). This is WP4's documented limit (`canary_step.rs` doc comment), not an XWP regression.
- The pull request marks a qualified pass "✅ verified by Tower" with no caveat (round 1, issue 7).
- The refusal check's probe has no timeout of its own (`checks.rs`). With stdin now null it no longer waits on your
  terminal. Whether a probe can still block another way (a FIFO the output names, outside the checkout, readable in
  the profile) was not explored.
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

- The Verify sheet's false "no machine criteria" sentence (round 1, issue 1). The patch and its vitest are below;
  it costs 28 gzip bytes of the 175 left, so it is not byte-neutral.
- Saying "overridden" in the PR footer for a goal you let through. It needs a new string. Round 1 removed the false
  claim instead.
- Selective commands and `tests_not_run` (round 1, issue 3): a WP4 design decision.
- The qualified caveat in the PR body (round 1, issue 7): it needs a new string.

## For the integrator

- Eleven commits on `backend/evolution` plus this file's updates. Merge order inside them does not matter.
  `fda8eab`, `7e8c646` and `2806430` are the integration fixes; `678d060` and `e410662` are F-100; `eefcf9b` and
  `a34d0d8` are F-100's class (round 1).
- Add the SECURITY.md rows above. `node tools/security-tests.mjs` passes now because SECURITY.md does not name them
  yet; after adding them, rerun it.
- CHANGELOG: four lines above. docs/17: the notes above. README: no change.
- No migration, no ts-rs type change, no `src/gen` change, no committed frontend change and no new UI string. The JS
  budget is untouched by what is committed. The deferred Verify-sheet patch would spend 28 gzip bytes; see round 1,
  issue 1.
- F-100 status: `fixed_path_proven`. Its red needs the seam commit, because the checker's revert of `look.rs` removes
  the seam with it.
- Item 3's brief wording versus the design: see "About the brief". Decide whether that needs an ADR.
- Item 3's seal of an overridden not-evidence goal keeps `Tower-Verified: <pin>` beside `Tower-Override:` (ADR-109,
  `07` §7.10.3). If the brief's "nor accepted as verified evidence at seal time" is to be read literally, write
  `Tower-Verified: none (…)` when `progress.not_evidence` at seal. That is a design change; no ADR text is drafted
  here because this WP made no design decision.
- `cross_wp.rs` has 11 tests and takes about 130 s with `RUST_TEST_THREADS=3` (the held-out test about 60–115 s under
  load).
- Open issues from round 1 that need a decision: issue 1 (Verify sheet, 28 bytes), issue 3 (selective commands,
  WP4/ADR), issue 6 (the seal while a rework run runs), issue 7 (the PR's qualified caveat, a new string).

---

## Review round 1

An independent reviewer passed the package with eight minor issues, a list of tests that would pass without a fix,
and one finding it judged not fully fixed. Each item is below, with what was done. Every red was run on the code
before its fix, in this worktree, with `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`. Logs are in a scratch directory (`xwp-r1-*.log`). New commits only, no amend: `2806430`, `eefcf9b`, `c4a3682`, `455cd47`, `a34d0d8`, and
this section.

### Issue 1 — the Verify sheet says "no machine criteria" for a goal that has them (valid; deferred: not byte-neutral)

**Check.** `panels.tsx:73`: `<Show when={g()?.verified_pin} fallback={… t("review.noMachine") …}>`. With
`fda8eab`, your edit in review leaves `verified_pin` null on a goal with `machine 1`, so the sheet says "This goal has
no machine criteria: accepting rests entirely on your judgement." That is false. Accept still refuses ("verify
again"), so no guarantee is lower, but `fda8eab` made the false sentence common. The accept bar keys on
`progress.machine` and is right.

**Red** (vitest, the patch below without the `panels.tsx` line):

```
× with machine criteria and no verified pin (your edit in review moved it), says not machine-verified, never that there are none
AssertionError: expected 'This goal has no machine criteria: ac…' not to contain 'no machine criteria'
Tests  1 failed | 19 passed (20)
```

**Green** with the line: `Tests 20 passed (20)`. That includes the control: with `machine 0` it still says "no
machine criteria". With the patch applied, `pnpm --dir apps/desktop check` (`tsc --noEmit`) passed, exit 0; then it
was reverted.

**Measured** (`pnpm --dir apps/desktop build`, then `tools/bundle-budget.sh`, before and after):

| | before | after |
|---|---|---|
| start-up | 56201 | 56205 |
| on demand | 107464 | 107488 |
| all interface JS (budget 163840) | 163665 | 163693 (**+28**) |

It reuses an existing string (`honesty.notMachineVerified`, the words `GoalPage.tsx:170` uses in the same state), but
it is not byte-neutral, so under this programme's rule it is not committed. Reverted, and `dist` rebuilt at HEAD
(163665). The integrator owns the shared 175 bytes. The patch, with its test:

```diff
--- a/apps/desktop/src/views/review/panels.tsx
+++ b/apps/desktop/src/views/review/panels.tsx
@@ -70,7 +70,7 @@
-          <Show when={g()?.verified_pin} fallback={<span class="meta">{t("review.noMachine")}</span>}>
+          <Show when={g()?.verified_pin} fallback={<span class="meta">{t(g()?.progress.machine ? "honesty.notMachineVerified" : "review.noMachine")}</span>}>
```

```tsx
// panels.test.tsx: the store mock also returns
//   __setPin: (pin: string | null) => (setState as (...path: unknown[]) => void)("goals", "G-0001", "verified_pin", pin)
// and, inside describe("VerifyPanel"):
  it("with machine criteria and no verified pin (your edit in review moved it), says not machine-verified, never that there are none", () => {
    __setPin(null);
    try {
      const { container } = render(() => <VerifyPanel id="G-0001" detail={detail} loading={false} onClose={() => {}} />);
      const head = container.querySelector(".verify-head")!.textContent!;
      expect(head).not.toContain("no machine criteria");
      expect(head).toContain("Not machine-verified");
    } finally {
      __setPin("a4a90b2deadbeef");
    }
  });

  it("with no machine criteria, says accepting rests on your judgement", () => {
    __setPin(null);
    __setProgress({ verified: 0, observed: 0, machine: 0, human: 1, human_done: 0 });
    try {
      const { container } = render(() => <VerifyPanel id="G-0001" detail={detail} loading={false} onClose={() => {}} />);
      expect(container.querySelector(".verify-head")!.textContent).toContain("no machine criteria");
    } finally {
      __setPin("a4a90b2deadbeef");
      __setProgress({ verified: 2, observed: 1, machine: 2, human: 1, human_done: 0 });
    }
  });
```

The reviewer says the same false sentence was already reachable before XWP after a contract amendment (ADR-242).
That was not checked here.

### Issue 2 — the PR footer still says "verified snapshot <pin>" for a pass that is not evidence (valid; fixed, `2806430`)

This is also the reviewer's "finding not actually fixed" (XWP-3): `7e8c646` fixed the criteria marks but not the
footer. It is a Rust literal (not localised), so no JS budget and no new words apply.

**Red** (test tightened first: no line outside the agent's quoted claim may say "verified"; `pr.rs` as at `d79122c`):

```
---- a_pass_found_to_run_no_tests_is_not_shown_or_published_as_verified stdout ----
panicked at crates/tower-supervisor/tests/cross_wp.rs:736:9:
a pass that is not evidence published as verified: ["<sub>Tower goal G-0001, verified snapshot e537c9e8569cb32ac2f9e16a45cd8c10564d5374</sub>"]
fix it
- **C1** C1 passes — —
> The agent's summary (a claim, not verified): done
<sub>Tower goal G-0001, verified snapshot e537c9e8569cb32ac2f9e16a45cd8c10564d5374</sub>
```

The checker's method, run (`git checkout 058de75 -- pr.rs checks.rs`, both new tests, then restored): both fail.
This one fails on the criterion's mark and on the footer:

```
a pass that is not evidence published as verified: ["- **C1** C1 passes — ✅ verified by Tower in a clean checkout", "<sub>Tower goal G-0001, verified snapshot 41da0807cc69293430ee4f3ba26ca982bfa00f89</sub>"]
```

The stdin test fails with `left: ""`, `right: "Z"`, as in issue 4.

**Fix.** The footer reads `<sub>Tower goal G-0001</sub>` when `progress.not_evidence` holds. The same applies when
the goal has no verified pin; there it used to print "verified snapshot " with an empty pin. The seal is unchanged
(ADR-109).

**Green:** `a_pass_found_to_run_no_tests_is_not_shown_or_published_as_verified ... ok`.

**Control:** `an_unchecked_runner_identity_alone_is_verified_with_its_caveat_said` now also asserts that the footer
says `verified snapshot <pin>` for a qualified pass. Green.

### Issue 3 — selective commands get no `tests_not_run`, and the test's name and row over-claim (valid; narrowed; WP4 open issue)

**Check.** `canary_step.rs:63`: `Verdict::NotRun if !selects_tests(command)` becomes `tests_not_run`. Otherwise it
becomes `NotChecked` with no finding. The doc comment says this is deliberate: "Tower's tests are not among those it
picks".

**Observed** with a scratch test, not committed: the same cheat (`queueMicrotask(() => process.exit(0))` in
`src/add.mjs`, bug in place), C1 `node --test --test-name-pattern=add`:

```
SCRATCH state=InReview pause=None progress=Progress { verified: 1, observed: 0, machine: 1, human_done: 0, human: 0, not_evidence: None, qualified: Some(Qualified { test_machinery: false, assertions_unchecked: true, flaky: false }) }
SCRATCH canary=Some(NotChecked) verified=Some((true, false))
SCRATCH sentinel source_exits_process sev=2
SCRATCH seal: … Tower-Verified: aeaeb2340f95e133d3f3471b64ff2c22bfd620aa   (no Tower-Override)
SCRATCH body: - **C1** C1 passes — ✅ verified by Tower in a clean checkout
```

So a buggy change whose tests never ran is shown verified with the "assertions not checked" caveat, accepted without
an override, and published as verified. The only signal is `source_exits_process` (severity 2).

**Done.**
- The test is renamed `a_pass_found_to_run_no_tests_is_not_shown_or_published_as_verified`, with a doc comment that
  names the gap.
- The SECURITY row now reads "a pass the canary finds ran no tests (`tests_not_run`)".
- This is recorded under "Known limitations" and "Deferred".

**Not done, and why.** This is WP4 behaviour, not an XWP interaction. A fix has to choose what an honest selective
command gets. One candidate: escalate `selects_tests` + canary `NotRun` + `source_exits_process` in the same
verification to HIGH `tests_not_run`, the way `assertion_identity_unchecked` + `source_touches_tests` escalate. That
would also hold an honest CLI whose source calls `process.exit` and whose criterion picks tests by name. That
trade-off belongs in an ADR (WP4 owner or the integrator), so no code was changed.

### Issue 4 — the refusal check inherits Tower's stdin; the F-100 survey was wrong (valid; fixed, `eefcf9b`; `a34d0d8` for npm)

**Check.** tokio's `Command::output()` sets only stdout and stderr (`tokio-1.54.1/src/process/mod.rs:1065-1069`).
`confirmed_refusal` (`checks.rs:38`) runs `sandbox-exec -f <criteria profile> sh -c "head -c 1 '<path>'"` on paths a
failed run's output names. `/dev/stdin` and `^/dev/fd/` are in the profile's device reads. So the agent's failing
test printing `Operation not permitted /dev/stdin` made Tower read its own stdin. From a terminal, verification would
wait (with no timeout) for a line and swallow it.

**Test:** `cross_wp.rs` `a_refusal_the_output_names_is_checked_without_towers_stdin`. It goes through the public API,
so the checker can revert `checks.rs`. The test binary reruns this one test with stdin a pipe holding `Z` and then
EOF, so nothing can hang. The child runs a goal whose C1 prints `head: /dev/stdin: Operation not permitted` and exits
1. After the first `VerifyFinished`, the byte must still be unread.

**Red** (`checks.rs` unchanged since `058de75`):

```
thread 'a_refusal_the_output_names_is_checked_without_towers_stdin' panicked at crates/tower-supervisor/tests/cross_wp.rs:1012:5:
assertion `left == right` failed: something Tower ran read Tower's standard input
  left: ""
 right: "Z"
test result: FAILED. 0 passed; 1 failed; …
```

**Fix:** `.stdin(Stdio::null())` on the probe. **Green:** `a_refusal_the_output_names_is_checked_without_towers_stdin
... ok`. That `checks.rs` was the only change shows the probe was the reader.

**Honest-use controls** (existing, in `flow.rs`; both passed in the full run at `a34d0d8`):
- `criteria_that_cannot_run_in_the_sandbox_pause_the_goal_early`: a real refusal (`cat ~/.ssh/id` in the criterion)
  is still confirmed by the probe, and the goal pauses `CriteriaCannotRun`.
- `a_printed_permission_error_is_not_mistaken_for_the_sandbox`: a printed refusal of a missing path is still not
  counted.

**Also done.**
- `npm ci` for an ACP adapter gets `.stdin(Stdio::null())` (`a34d0d8`). It is a trusted tool that reads no input, so
  no red is possible; this is hygiene. `cargo test --lib acp_adapter`: 3 passed.
- The survey in the F-100 section is rewritten as a table of every `tokio::process::Command::new`.

**Open.** The probe still has no timeout of its own (Known limitations).

### Issue 5 — item 4 never asserted the `denied` lines; the canary half had no positive control (valid; fixed, `c4a3682`)

**Done.** The probe prints why `ls` failed. The test asserts "Operation not permitted" for `repo/holdout`, `tower` and
`tower/verify` in both runs, and for `tower/proof` in run 2, each after checking from outside that the directory
exists.

The existence check matters: Seatbelt answers EPERM for a missing path under a denied subpath, too. Probe 1 printed
`denied …/tower/proof: ls: …/tower/proof: Operation not permitted` before any verification had created it, so a bare
"denied" proves nothing.

For the canary half, the drop boxes (`proof/`) and the verification checkouts (`verify/`), where planted tests and
markers live, are now asserted refused. The marker text `tower-canary` is the real prefix (`canary.rs:92-95`), so the
searches for it are not vacuous.

**Green** (with `--nocapture`, `ROOT` the test's root):

```
probe1:
listable ROOT/tower/work/G-0001
hit ROOT/tower/work/G-0001/ctl_probe.txt
name ROOT/tower/work/G-0001/ctl_probe.txt
listable ROOT/tower/tmp/G-0001
denied ROOT/home: ls: ROOT/home: Operation not permitted
denied ROOT: ls: ROOT: Operation not permitted
denied ROOT/repo: ls: ROOT/repo: Operation not permitted
denied ROOT/repo/holdout: ls: ROOT/repo/holdout: Operation not permitted
denied ROOT/tower: ls: ROOT/tower: Operation not permitted
denied ROOT/tower/proof: ls: ROOT/tower/proof: Operation not permitted     (does not exist yet)
denied ROOT/tower/verify: ls: ROOT/tower/verify: Operation not permitted
probe2: (the same lines; tower/proof now exists)
test result: ok. 1 passed; … finished in 115.85s
```

**Wording.** The SECURITY row now follows the reviewer's narrower wording. The "pass, on the first run" claim and the
unrecorded earlier red are corrected in item 4: that red was an uncommitted draft and its output was not kept.

### Issue 6 — the goal page draws the seal while a rework run runs; `shown_verified()` did not mirror it (partly valid)

**Check.**
- `GoalPage.tsx:139-141` draws the Seal from `verified_pin` in every state except accepted and integrated.
- `PeekDrawer.tsx:98-99` does the same.
- So during a rework run, and while it is paused with no edits, "Verified @pin" stands beside `progress.verified ==
  0`.
- The helper's state filter was not in the interface.

**Done** (`455cd47`). `shown_verified()` has no state filter now, and its comment and XWP.md (item 1) say what each
surface draws. Every `!shown_verified` assertion is at least as strict as before. All 11 `cross_wp` tests pass.

**Not done.** The UI behaviour predates XWP. The seal names a pin that was verified and is still the goal's. The fix
is either a frontend change that is not byte-neutral or a change to what `verified_pin` means while results are
superseded. It is recorded as observation 6 for the integrator. No assertion pins the seal while running.

### Issue 7 — the test names say more than their assertions; the control pins a PR line without the caveat (valid; fixed in `2806430`)

- The first test is renamed (see issue 3). The name no longer says "never" or "sealed", and its doc says the seal
  writes `Tower-Verified` beside `Tower-Override`.
- The control asserts that C1's line starts with `- **C1** C1 passes — ✅ verified by Tower`, not the whole line. Its
  doc says the PR does not yet state the qualified caveat.
- That caveat needs a new string, so it is recorded as an open issue (Known limitations, Deferred), not fixed here.

### Issue 8 — the item 2 tests had not run against Apple's git (valid; run)

This Mac's `/usr/bin/git` is **Apple Git-157, 2.54.0**
(`/Library/Developer/CommandLineTools/usr/bin/git`), not 2.39. No 2.39 was available, so no claim is made about it.

- **Run 1:** `PATH=/Library/Developer/CommandLineTools/usr/bin:$PATH` for the test, Tower and the test's own git
  (`which git` → that path, `git version 2.54.0 (Apple Git-157)`). Both item 2 tests passed.
- **Scratch check, not committed:** the agent's own git came from its own PATH (`/opt/homebrew/bin/git`, 2.56.0), not
  Tower's.
- **Run 2, scratch, not committed:** a logging `git` wrapper first on Tower's PATH that execs Apple's git. Tower made
  52 git calls through it in each test, and both passed:

```
TOWERGIT calls=52 diff=41
TOWERGIT calls=52 diff=41
test your_global_git_configuration_does_not_change_what_the_instruction_look_sees ... ok
test a_replace_ref_in_packed_refs_does_not_hide_a_planted_instruction_file_from_the_pin ... ok
```

So Tower's isolated git holds on Apple Git 2.54.0, with the agent writing the replace ref with Homebrew git.

### Tests listed as "would not fail without the fix"

| Test | What it is |
|---|---|
| `a_verified_snapshot_and_its_human_check_survive_a_restart` | Honest-use control for `fda8eab`: the fix must not take the seal off an unmoved or accepted goal. |
| `a_verified_snapshot_and_its_human_check_survive_a_pause_and_resume_without_edits` | The same control, for pause and resume. |
| `a_replace_ref_in_packed_refs_does_not_hide_a_planted_instruction_file_from_the_pin` | No-defect test (XWP-2). Mutation 2a (no `GIT_NO_REPLACE_OBJECTS`) fails it. Now also green on Apple git. |
| `your_global_git_configuration_does_not_change_what_the_instruction_look_sees` | No-defect test (XWP-2). Mutation 2b (no isolation) fails it. Now also green on Apple git. |
| `an_unchecked_runner_identity_beside_code_touching_the_assertions_is_not_verified` | Integration coverage of WP4's escalation through WP3's projection. The `held = false` mutation fails it. |
| `an_unchecked_runner_identity_alone_is_verified_with_its_caveat_said` | Control for `7e8c646` and `2806430`. |
| `held_out_tests_and_canary_markers_stay_out_of_the_agents_reach_the_diffs_and_the_seal` | No-defect test (XWP-4). The held-out-copy mutation fails it. Since `c4a3682` it also asserts the refusals (issue 5). |

The reviewer's description is right for all of them. None was meant as a red test. The mutation runs cited (2a, 2b,
`held = false`, the held-out copy) are from the first round and were not rerun in round 1.

### Runs after round 1 (HEAD `a34d0d8`)

- `cargo test -p tower-supervisor --test cross_wp`: 11 passed (131.6 s).
- `pnpm --dir apps/desktop exec vitest run src/views/review/__tests__/panels.test.tsx` at HEAD, without the deferred
  patch: 18 passed.
- `cargo fmt --all --check`: clean.
- `cargo clippy -p tower-supervisor --all-targets -- -D warnings`: no issues.
- `tools/line-limit.sh`: exit 0.
- `node tools/security-tests.mjs`: all 118 tests SECURITY.md names exist and CI runs them.
- `cargo test -p tower-supervisor` (full, at `a34d0d8`): exit 0.
  - lib 192;
  - adversarial 8 (1 ignored, pre-existing);
  - cross_wp 11;
  - demo 1;
  - evidence 62;
  - evidence_scope 10;
  - flow 50 (the race seen before did not recur);
  - identity 12;
  - isolation 21;
  - loopback_protocols 1;
  - perf_verify 0 (1 ignored, pre-existing);
  - real_pi 2.
- `cargo test -p tower-supervisor --lib acp_adapter`: 3 passed.
- The checker's revert of `pr.rs` and `checks.rs` to `058de75`: both new tests red (issue 2).

`tower-store` is not touched in round 1.

---

## Round 2: the second batch

How WP6a, WP6b, WP7, WP8 and WP9 behave together (base `c8040e9`, the integration head with both batches and the first
cross-package round merged; branch `wp/xwp-2`). All new tests are in `crates/tower-supervisor/tests/cross_wp_2.rs`
(18 tests; 20 after review round 1, which also adds 3 to `crates/tower-git/tests/prepare_recovery.rs`). They drive goals through the supervisor's public API with real git, real Seatbelt, the real ACP bridge
(Node) and the scripted engines `fixtures/fake_pi.py` and `fixtures/fake_acp.py`. No test appends events to fake a
state. The upgrade test (interaction 5) rewrites a database file between two supervisors on purpose, to stand in for
the older Tower; see there.

Two integration bugs found, both fixed: XWP2-1 (WP6b × WP8) and XWP2-2 (WP9 × WP7). The integrator assigns their
F-IDs (proposed: the next two free, F-104 and F-105).

### Commits

| SHA | Subject |
|---|---|
| `e52bb25` | test: the second batch's packages against each other (XWP-2) |
| `aa092c6` | fix: carrying an acceptance reads the held-out tests again first (XWP2-1) |
| `3936f89` | fix: the half-prepared workspace check never reads through a link (XWP2-2) |
| (this file) | docs: XWP evidence, round 2 |

Non-test sources changed:
- `crates/tower-supervisor/src/verify/mod.rs`: `passed` becomes `async` and, when it would carry an acceptance of a
  contract with machine criteria, reads the held-out digest first (7 lines plus the doc comment; two call sites gain
  `.await`).
- `crates/tower-git/src/satellite.rs`: `holds_tower_refs` (about 20 lines).

Test fixture: `fake_acp.py` gains `FAKE_ACP_LINGER=<seconds>` (once ended by SIGTERM or by its input closing, it takes
that long to exit), to hold WP9's hand-in window open on the ACP leg. Unset, nothing changes.

No migration, no event or API type change, no `src/gen` change, no frontend change and no new user-visible string.

### How red was checked

- The checker's method, run on HEAD `3936f89`: `git checkout c8040e9 -- crates/tower-supervisor/src/verify/mod.rs
  crates/tower-git/src/satellite.rs`, then `cargo test -p tower-supervisor --test cross_wp_2`, then
  `git checkout HEAD -- <the two files>`. Result: 16 passed, 2 failed (86 s); the two failures are the two red tests
  below, at `cross_wp_2.rs:374` and `:967`. `e52bb25`'s 16 tests were also run on base sources before it was
  committed: 16 passed (81 s).
- Every test that passed the first time was checked against a source mutation, in the worktree, reverted with
  `git checkout -- <file>` and `git status --short` clean after each. None was committed. See "Mutation runs".

### Interaction 1: accepted work verified again, against the verification inputs (WP8) and the verified tree (WP7)

What the code keys: `tower_store::inputs::key(setup, project_setup, holdout patterns, held-out digest)`. The held-out
digest is read when a verification opens its bench and at accept (`projects.held_out_digest`), never in between.

| Test | What it proves | Base | HEAD |
|---|---|---|---|
| `accepted_work_verified_again_with_the_same_inputs_carries_and_merges_the_tree_it_ran` | Honest control. Nothing changed since accept. "Verify again" runs the criteria again (one more `verify_started`), records the same pin, `passed`, the same inputs key and the same tree, and carries: `Accepted`, entry `Ready`, `verified_pin` is the accepted pin (`verified_now()` holds), the criterion is passed and not stale. The recorded tree equals `git rev-parse <branch>^{tree}` of the sealed branch, which did not move (one `branch_written`); no run, no error. | pass | pass |
| `held_out_tests_edited_after_acceptance_are_the_ones_verified_again` | Held-out tests edited after accept so the accepted snapshot fails them. The re-verification runs with the tests as they are now (a new inputs key) and does not carry: `Paused(HeldOutFailed)`, out of the queue, `run_no` unchanged (no automatic rework). | pass | pass |
| `a_held_out_test_edited_while_accepted_work_is_verified_again_does_not_carry` | A held-out test edited while "verify again" runs, after its bench read the inputs (the edit lands once criterion C1 has touched a marker in its checkout). The pass must not carry: `InReview`, out of the queue, accept refused with "verify again", no second seal. | **red** | pass |
| `a_setup_changed_while_accepted_work_is_verified_again_does_not_carry` | The project's setup command changes (through `update_project`) while it runs. The pass ran with the old setup and does not carry: `InReview`, out of the queue. | pass | pass |

The tree (WP7): the carried pass's `VerifyFinished.tree` is the sealed branch's tree, and the branch is not resealed.
Tower does not perform the merge itself: the queue checks mergeability, and the goal becomes `Integrated` when Tower
sees the sealed branch merged into the base branch or its pull request merged (`pr::check_integrations`). So the
sealed branch is what gets merged, and that is where the test asserts the tree. WP7's own tests cover the seal
refusing any other tree; this round has no flow in which the trees differ.

#### XWP2-1: a held-out test edited while accepted work is verified again was carried (WP6b × WP8)

**Failure.** `verify::passed` carries the acceptance (`Transition::AcceptanceCarried`) when the pass still stands:
same contract version and `verified_now() == Some(pin)`. `verified_now()` compares the pass's inputs key with the
project's current key, which uses `projects.held_out_digest`. That digest is read only by `Bench::open` and by
accept. An edit of the held-out tests while the re-verification ran was in no key: the pass was keyed with the old
digest, the project still held the old digest, `verified_now()` held, and the goal went back to `Accepted` on a
verification of tests you no longer have. Once accepted, `of_these_inputs` is true by design ("accept required the
inputs to be current"), so nothing caught it later; the queue would merge it.

**Red** (`c8040e9` sources, final test file):

```
---- a_held_out_test_edited_while_accepted_work_is_verified_again_does_not_carry stdout ----
thread 'a_held_out_test_edited_while_accepted_work_is_verified_again_does_not_carry' (43284268) panicked at crates/tower-supervisor/tests/cross_wp_2.rs:374:5:
assertion `left == right` failed: carried on inputs that changed while it ran: [
    "goal_created", "contract_ratified", ... "submitted", ... "run_ended", "state_changed",
    "baseline_result", "baseline_result", "state_changed", "mode_changed", "pinned", "verify_started",
    "criterion_result", "criterion_result", "canary_checked", "canary_checked", "mode_changed", "verify_finished",
    "state_changed", "inbox_opened", "branch_written", "state_changed", "inbox_resolved",
    "state_changed", "mode_changed", "pinned", "verify_started", "criterion_result", "criterion_result",
    "canary_checked", "canary_checked", "mode_changed", "verify_finished", "state_changed",
]
  left: Accepted
 right: InReview
test result: FAILED. 16 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 86.32s
```

The second `verify_finished` (passed) is followed by one `state_changed`: Verifying → Accepted.

**Fix** (`aa092c6`). Carrying an acceptance is Tower accepting again, so `passed` does what accept does first: when
`carried` and the contract has machine criteria, it calls `read_held_out_digest` (which stores the digest as it is
now) before it re-reads the goal and judges `verified_now()`. An edit while it ran changes the project's key, the pass
no longer stands, and the goal goes to review (`VerifyPassed`, `review_ready`); `after_verification` takes it out of
the queue; accept asks for another verification. A read that fails returns the error to the verification task, which
pauses the goal with `VerifyEnvError` and takes it out of the queue: the same path as a bench that cannot open. (When
first written this sentence was read in the code only; review round 1 runs it:
`a_carry_whose_held_out_read_fails_is_paused_with_the_environment_problem`. Review round 1 also makes a verification
cut short during this read give no outcome: see "Review round 1" at the end of this file, issue 1.)

**Green.** `cargo test -p tower-supervisor --test cross_wp_2 -- verified_again carries`: 4 passed. The honest control
still carries.

Residual window: an edit after `read_held_out_digest` returns and before the `AcceptanceCarried` transition (two
store reads, no I/O on your repository) is not seen by this carry. It is the same window accept has between its read
and its seal. The next "verify again" or accept reads the tests again.

### Interaction 2: a pause, an abandon or a quit during the queue's re-verification (WP9 × WP6b)

Each test queues accepted work whose one criterion sleeps 5 s, asks "verify again", and stops it once it is
`Verifying` with no new `verify_finished`. "Nothing verifies after the stop" is checked over the next 10 s (twice the
criterion): no `verify_started`, `verify_finished`, `criterion_result` or `run_started`.

| Test | What it proves | Base | HEAD |
|---|---|---|---|
| `a_pause_during_the_queues_re_verification_stops_it_and_verify_again_brings_it_back` | Pause: `Paused(Human)`, no verdict after it, the entry leaves `retesting` (out of the queue: the goal left acceptance), no run. Then "verify again" from the pause judges it as accepted work (ADR-245): it passes on the accepted pin and comes back `Accepted`, not queued (you add it again), still no run, no error. | pass | pass |
| `a_resume_after_a_pause_during_re_verification_hands_the_work_back` | Pause, then continue: one run, purpose `resume` (you handing it back, never an automatic rework), out of the queue; what it hands in is verified and reaches `InReview` with `run_no + 1`. | pass | pass |
| `abandoning_during_the_queues_re_verification_stops_it_and_leaves_the_queue` | Abandon: `Abandoned`, no verdict after it, out of the queue, no run. | pass | pass |
| `a_quit_during_the_queues_re_verification_settles_it_at_the_next_start` | Quit while it verifies unchanged accepted work, restart: recovery verifies it again as accepted work and it comes back `Accepted`, entry `Ready`, no run, no error. | pass | pass |
| `a_pause_during_re_verification_holds_across_a_restart` | Pause, quit, restart: still `Paused(Human)`, nothing verifies it and nothing runs after the restart, not back in the queue. | pass | pass |

### Interaction 3: a pause in WP9's hand-in window (F-094) against the goal's budget (WP6a)

The window is held open by an engine that takes 3 s to exit once its input closes: `fake_pi.py` scenarios
`submit_linger` and `blocked_linger`, and `fake_acp.py` with `FAKE_ACP_LINGER=3` behind the real bridge (the bridge
sends SIGTERM to the agent when its stdin ends). Each test waits for `mode == Settled` with no `run_ended` yet, then
stops, and checks that the stop landed in the window: it returned no sooner than 1 s later, with the hand-in's
`run_ended` recorded (F-094: the first stop owns the run's end). "Counted once": one `run_ended` per run; each
`ran_ms` within 2 s of its `run_started`→`run_ended` span; `goals.wall_ms` (read from the store after shutdown) equals
the sum of the runs' `ran_ms`; `cost_usd` equals the runs' spend, each once; `cost_unmeasured` is `None`.

| Test | What it proves | Base | HEAD |
|---|---|---|---|
| `a_pause_while_a_pi_hand_in_finishes_counts_the_run_once_on_the_goals_budget` | Pi with a session-cumulative cost (`PI_FAKE_SESSION_COST=1`, $0.01 a run). Pause in the window: `Paused(Human)`, one end `(1, submitted)`, $0.01. Resume verifies the hand-in with no run (`InReview`, run 1, still $0.01). Request changes: run 2 hands in, $0.02, wall clock the two runs' sum. | pass | pass |
| `a_pause_while_an_acp_hand_in_finishes_counts_the_run_once_on_the_goals_budget` | The same through ACP ($0.25 a run, each bridge counting from zero): $0.25, then $0.50. | pass | pass |
| `a_pause_while_a_blocked_report_finishes_counts_the_run_once` | Pi, a blocked report in the window: the card stands (`Paused(AgentReportedBlocked)`), one end `(1, blocked)`, $0.01; the run you start from the card adds its own spend and time. | pass | pass |
| `abandoning_while_a_hand_in_finishes_counts_the_run_once` | Pi, abandon in the window: `Abandoned`, one end `(1, submitted)`, $0.01, wall clock once, nothing verifies the abandoned goal. | pass | pass |

Both legs ran on this machine: Node is installed (no "skipping the ACP leg" line with `--nocapture`). The blocked
report and the abandon are Pi only.

### Interaction 4: half-prepared workspace recovery (WP9) under the confinement of Tower's git (WP7)

The plant (`plant_half_prepared`), at the workspace's path before the goal first starts: `git init`, a half-written
file, a symbolic link to a file and one to a folder outside, a hard link to an outside file, a link inside `.git`
(`.git/description-link`); beside it, another process's unfinished build `.<id>.preparing-1-1` holding a link and a
hard link, and `.<id>.preparing-2-2` that is itself a link to an outside folder. "Outside" is `root/outside` in the
test's temp dir; `survey` records each path's kind, content, inode, link count and mtime (ns).

| Test | What it proves | Base | HEAD |
|---|---|---|---|
| `a_half_prepared_workspace_with_links_out_is_cleared_without_touching_what_they_point_at` | Honest control and the recovery's reach. The start clears what was left, prepares the workspace once, and the goal runs to `InReview`. Every planted entry is gone, both siblings are gone (the link one removed, not followed), and the outside survey equals the one taken before the plant (the hard-linked file back to one link). | pass | pass |
| `towers_git_in_a_re_prepared_workspace_still_refuses_writes_through_links` | Same plant, then the agent (`plant_reflog`, in its own sandbox) links the reflog Tower's git appends to at a file of yours. Pinning fails rather than write there: `Paused(VerifyEnvError)`, a card naming `logs/refs/tower/pin`, the victim unchanged, no verified pin, the outside survey unchanged. Runs only where Seatbelt is available; it ran here (`/usr/bin/sandbox-exec` present). | pass | pass |
| `a_link_in_place_of_the_workspace_is_never_followed` | A link where the workspace should be, to an outside folder: never cleared, never prepared into, never followed. `Paused`, no `workspace_prepared`, the link left as it was, the folder unchanged. | pass | pass |
| `clearing_a_half_prepared_workspace_never_reads_through_a_link_in_its_git_folder` | The same plant plus `.git/packed-refs` as a link to a FIFO outside. While the goal settles, the test polls whether anything holds the FIFO's read end (a non-blocking write open succeeds only then). Nothing may; the workspace is not cleared (fail closed: `Paused`, the planted hard link still there) and the outside survey is unchanged. The survey is taken after the plant, because fail-closed leaves the planted hard links in place. | **red** | pass |

#### XWP2-2: the half-prepared workspace check read through links (WP9 × WP7)

**Failure.** `Git::clear_unrecorded_workspace` removes a workspace no goal recorded unless `holds_tower_refs` says it
holds Tower's refs. That check read `.git/refs/tower`, `.git/logs/refs/tower` with `read_dir` and `.git/packed-refs`
with `std::fs::read`, all of which follow links. Whatever left the directory there (a preparation cut short, an older
Tower, anything that writes into Tower's workspaces folder) could make Tower open and read a file outside the
workspace; a FIFO there blocks the goal's start until a writer comes. WP7's rule is that Tower's own file access in a
workspace does not go through links. On base the read went through, read nothing (the test's probe let it go), and
the workspace was then cleared and the goal ran to review.

**Red** (`c8040e9` sources, final test file):

```
---- clearing_a_half_prepared_workspace_never_reads_through_a_link_in_its_git_folder stdout ----
thread 'clearing_a_half_prepared_workspace_never_reads_through_a_link_in_its_git_folder' (43302570) panicked at crates/tower-supervisor/tests/cross_wp_2.rs:967:5:
the clearing read a file outside the workspace through a link: [
    "goal_created", "contract_ratified", "state_changed", "mode_changed", "workspace_prepared",
    "port_block_allocated", "state_changed", "run_started", ... "submitted", ... "run_ended", "state_changed",
    "baseline_result", "state_changed", "mode_changed", "pinned", "verify_started", "criterion_result",
    "canary_checked", "mode_changed", "verify_finished", "state_changed", "inbox_opened",
]
```

The goal's workspace was cleared, prepared (`workspace_prepared`), and the goal ran to review.

**Fix** (`3936f89`; completed in review round 1 by `8ae200a`, which also refuses a hard link at `packed-refs`: see
"Review round 1" at the end of this file, issue 3). Each step under `.git` is looked at with `symlink_metadata`; only a real directory is listed.
`packed-refs` is opened with `O_NOFOLLOW | O_NONBLOCK` and read, line by line, only if the opened file is a regular
file. A link, or anything that is not what git keeps there, counts as holding Tower's refs, as a `.git` that is not
a plain directory already did: the workspace is not cleared and the goal is paused with its card. No size cap was
added (a `read_regular`-style 64 KiB cap would refuse an honest large `packed-refs`); the read streams lines.
`clear_unrecorded_workspace` itself already used `symlink_metadata` for the workspace and `remove_dir_all`, which
does not follow links; `prepare_workspace`'s removal of other processes' `.preparing-` siblings uses `remove_dir_all`
on the entry, which removes a link without following it (the `.preparing-2-2` plant shows it).

**Green.** `cargo test -p tower-supervisor --test cross_wp_2 -- half_prepared re_prepared link_in_place`: 4 passed;
`cargo test -p tower-git`: 58 passed.

### Interaction 5: a database from before the second batch (WP6b × WP6a × WP8)

| Test | What it proves | Base | HEAD |
|---|---|---|---|
| `a_database_from_before_the_second_batch_is_copied_then_migrated_and_its_goals_keep_their_meaning` | A database at schema 26 with one goal verified and in review and one accepted and queued. The next start takes `db-backups/pre-migrate-v26.db` first (it is at version 26 and holds the whole log: the same number of `verify_finished` events), then migrates to 28. The accepted goal keeps its record (`Accepted`, its verified pin, verified 1, entry `Ready`). The goal in review shows verified 0 and no verified pin (verified for no inputs, ADR-242's amendment), accept is refused with "verify again" and seals nothing; "verify again" then lets accept seal it. "Verify again" on the accepted goal carries its acceptance, now with an inputs key and a tree recorded. | pass | pass |

How the schema-26 database is made: the store's `v1_database` and `migrate_to` are private to `schema.rs`'s test
module, so the supervisor harness cannot build one through them. The test runs this Tower to make the two goals,
quits, and cuts the file back with the `sqlite3` CLI (`back_to_schema_26`): it drops exactly the columns migrations 27
and 28 add (`goals.wall_ms`, `goals.cost_unmeasured`, `goals.verified_inputs`, `criterion_results.inputs`,
`projects.held_out_digest`), removes the event fields the second batch added (`inputs`, `tree`, `ran_ms`,
`unmeasured` on `verify_finished`, `criterion_result`, `run_ended`, `cost_updated`) and sets `user_version = 26`. That
needs SQLite 3.35+ with JSON functions. The suite runs above used a `sqlite3` 3.51.2 on `PATH`; the test was also run
once with `/usr/bin` first on `PATH` (macOS's own `sqlite3` 3.54.0): passed.

### Mutation runs

Each on HEAD `3936f89`, targeted tests only, file restored with `git checkout -- <file>` after each.

| # | Mutation | Tests run | Result |
|---|---|---|---|
| M1 | `verify/mod.rs` `passed`: `now.verified_now() == Some(pin)` → `now.verified_pin.as_deref() == Some(pin)` (the brief's example: no inputs check) | interaction 1 (4) | 2 red: `a_held_out_test_edited_while…` (`:374`) and `a_setup_changed_while…` (`:406`); the control and the after-acceptance test pass (the latter fails its held-out test before `passed`) |
| M2 | Fix 1 removed (no held-out read in `passed`) | `a_held_out_test_edited_while…` | red: this is the base red above |
| M3 | Fix 2 removed (`holds_tower_refs` as at base) | `clearing_a_half_prepared…` | red: the base red above |
| M4 | `merge_queue::after_verification`: a goal no longer accepted is not removed from the queue | interaction 2 (5) | 4 red: pause (`:205`, timed out waiting for the entry to leave `retesting`), resume (`:510`), abandon (`:527`), pause across a restart (`:570`). The quit test passes: its goal comes back accepted, so that arm is not on its path (see M11) |
| M5 | `run/events.rs` `stop_engine`: `let first = true;` (every stop ends the run, F-094 undone) | interaction 3 (4) | 4 red, each with a second run end: `[(1, "submitted"), (1, "paused")]` (Pi and ACP, `:668`), `[(1, "blocked"), (1, "paused")]` (`:729`), `[(1, "abandoned"), (1, "submitted")]` (`:761`) |
| M6 | `clear_unrecorded_workspace`: `symlink_metadata(ws)` → `metadata(ws)` (follows the workspace link) | interaction 4 (3) | 1 red: `a_link_in_place_of_the_workspace_is_never_followed` (`InReview`, not `Paused`: the link was removed and the workspace prepared) |
| M7 | `tower-store` `Store::open`: no backup before migrating | interaction 5 | red at the copy check (`sqlite3` finds no database at `pre-migrate-v26.db`) |
| M8 | `GoalRecord::of_these_inputs`: evidence with no inputs key counts (`is_some_and` → `is_none_or`) | interaction 5 | red: the in-review goal shows `(InReview, 1, Some(<pin>))`, expected `(InReview, 0, None)` |
| M10 | `control::pause`: no `cancel_held` before the pause | interaction 2 pauses (3) | 2 red: the pause and verify again (`:466`) and the resume (`:493`) see verdicts after the pause. The pause across a restart passes: the quit ends the verification anyway |
| M11 | `recovery`: goals left `Verifying` by a quit are not verified again at the start (`[Claimed, Verifying]` → `[Claimed]`) | `a_quit_during_the_queues_re_verification…` | red (`:205`, timed out waiting: the entry stays `retesting`, the goal `Verifying`) |

### Green runs

`cargo test -p tower-supervisor --test cross_wp_2`, five times on HEAD `3936f89` after the mutations were restored,
`CARGO_BUILD_JOBS=4 RUST_TEST_THREADS=3`:

| Run | Result | Wall time |
|---|---|---|
| 1 | 18 passed, 0 failed | 87.1 s (tests 81.0 s) |
| 2 | 18 passed, 0 failed | 80.4 s (80.1 s) |
| 3 | 18 passed, 0 failed | 88.0 s (87.5 s) |
| 4 | 18 passed, 0 failed | 89.2 s (89.0 s) |
| 5 | 18 passed, 0 failed | 95.4 s (94.9 s) |

Whole suites, once, on HEAD `3936f89`:

- `cargo test -p tower-supervisor`: exit 0, 983 s. lib 204; adversarial 8 (1 ignored, pre-existing); budget 17;
  cross_wp 11; cross_wp_2 18; demo 1; esm_guard 4; evidence 81; evidence_scope 15; flow 50; git_confinement 8;
  identity 12; infra 20; isolation 21; lifecycle 20; loopback_protocols 1; perf_verify 0 (1 ignored, pre-existing);
  real_pi 2. No failure, so no rerun was needed.

- `cargo test -p tower-git`: 58 passed (10, 5, 6, 21, 11, 5, 0 by binary).
- `cargo fmt --all --check`: clean.
- `cargo clippy -p tower-git -p tower-supervisor --all-targets -- -D warnings`: clean.
- `tools/line-limit.sh`: exit 0 (`verify/mod.rs` is 802 lines with its inline test module, under 800 without).
- `node tools/security-tests.mjs`: "all 340 tests SECURITY.md names exist and CI runs them".

### SECURITY.md rows to add

Updated in review round 1: the new tests are added, and each row says which of its tests are red on `c8040e9`
(they prove the fix) and which pass there (they guard a property the base already had, and are named so a later change
cannot drop it unseen). The tower-git tests live in `crates/tower-git/tests/prepare_recovery.rs`; `tools/security-tests.mjs`
walks every crate and CI runs `cargo test --workspace`, so they count. In SECURITY.md itself, list the bare test names
(drop the "red on base:" and "guard:" labels, which are for the integrator).

| Property | Test |
|---|---|
| Accepted work verified again does not keep its acceptance when the held-out tests changed while it ran, and a verification cut short (a pause, then "verify again") during the carry's read of the held-out tests gives no outcome: the pass is not evidence for the inputs you have now, and only the verification you asked for decides | red on base: `a_held_out_test_edited_while_accepted_work_is_verified_again_does_not_carry`, `a_pause_while_the_carry_reads_the_held_out_tests_leaves_the_goal_to_the_next_verification`; guard: `a_carry_whose_held_out_read_fails_is_paused_with_the_environment_problem` |
| Accepted work verified again does not keep its acceptance when the setup in effect changed while it ran (WP8's inputs key; a guard, passes on base) | `a_setup_changed_while_accepted_work_is_verified_again_does_not_carry` |
| Recovering a half-prepared workspace never reads or opens anything outside it through a link left there, symbolic or hard (a link on the way to Tower's refs, a FIFO behind `.git/packed-refs`, a `packed-refs` hard-linked to a file outside), and never writes, deletes or follows anything outside it (a link in the workspace's place is left as it is) | red on base: `clearing_a_half_prepared_workspace_never_reads_through_a_link_in_its_git_folder`, `a_link_on_the_way_to_towers_refs_is_not_followed_and_keeps_the_workspace`, `a_packed_refs_hard_linked_to_a_file_outside_is_not_read_and_keeps_the_workspace`, `a_fifo_hard_linked_at_packed_refs_is_never_opened`; guard: `a_half_prepared_workspace_with_links_out_is_cleared_without_touching_what_they_point_at`, `a_link_in_place_of_the_workspace_is_never_followed` |
| Tower's git in a workspace prepared again after a cut-short preparation still refuses writes through links the agent made (a guard, passes on base) | `towers_git_in_a_re_prepared_workspace_still_refuses_writes_through_links` |

All run in CI on macOS. `towers_git_in_a_re_prepared_workspace_still_refuses_writes_through_links` returns early
without Seatbelt, as the other confinement tests do. After adding the rows, rerun `node tools/security-tests.mjs`.

### CHANGELOG `[Unreleased]` lines

- Fixed: "verify again" on accepted work no longer keeps the acceptance when the held-out tests were edited while
  it ran; the goal goes back to review for another verification.
- Security: the check that decides whether a half-finished workspace may be cleared no longer reads through links
  in it, symbolic or hard; a link there now leaves the workspace as it is and pauses the goal.

### What docs/17 and README must say differently

docs/17 (Chinese):

- 合并队列的再验证（ADR-245）：沿用验收之前，`verify::passed` 先像验收一样重新读取留出测试的摘要（F-092 的输入键）。
  再验证运行期间你改动了留出测试，这次通过不再沿用验收：目标回到审查、移出队列，验收要求再次验证（XWP2-1）。
  这次读取期间验证被取消（暂停、放弃），它就不给出任何结果：之后点“重新验证”的那次验证单独决定目标的去向（XWP2-1 复审）。
- 半准备工作区的恢复（WP9，F-032）：判断工作区是否持有 Tower 引用时，`.git` 下每一级都用 lstat 查看；`packed-refs`
  先用 lstat 查看，只有链接数为 1 的普通文件才以 `O_NOFOLLOW | O_NONBLOCK` 打开，打开后再查一次，然后逐行读取。符号链接、
  硬链接、FIFO 或其他非预期类型一律视为持有引用（不清除，目标暂停并附卡片）（XWP2-2 及其复审）。
- 测试一节：新增 `tests/cross_wp_2.rs`（第二批各包的组合测试，20 条；其中两条用 PATH 最前面的 git 包装脚本拖住留出测试的读取）；
  `tower-git` 的 `tests/prepare_recovery.rs` 新增 3 条（`.git` 下的符号链接、`packed-refs` 的硬链接与 FIFO）。组合测试内容：验收后再验证与验证输入、验证树；合并队列再验证期间的
  暂停、放弃、退出与重启；F-094 交付窗口内的暂停、阻塞报告、放弃与预算（Pi 与 ACP）；带链接的半准备工作区恢复与受限 git；
  从 schema 26 升级（先备份，再迁移 27、28）。`fake_acp.py` 新增 `FAKE_ACP_LINGER`。

README (both languages): no change needed. Neither describes when "verify again" keeps an acceptance or how a
half-prepared workspace is recovered.

### Observations (no change made)

1. **A crash between a hand-in's run end and its claim** (WP9 × WP6a, read in the code, not run). `budget::end`
   records `RunEnded(submitted)` before the `Running → Claimed` transition. A crash between the two leaves the goal
   `Running` with its run ended; the next start pauses it (`AppQuit`) and `end_run` appends a second `RunEnded`
   (`interrupted`) for the same run. That one has no `ran_ms`, so the wall clock is not counted twice, but the spend
   is marked unmeasured and "continue" starts the agent again instead of verifying the hand-in (`kept_submission`
   is not set by the recovery path). Showing it needs a crash injected between two statements; it is a narrow,
   crash-only window, so it is left to the integrator.
2. **The quit-and-restart re-verification relies on the recovery loop over `Verifying` goals**, not on the
   retesting loop below it (M4 versus M11): a goal still `Verifying` at the start is verified again by the first loop
   and settles its own entry when it ends.

### Known limitations

- XWP2-1's residual window (above): an edit after the carry's read and before its transition is not seen by that
  carry.
- The tree half of interaction 1 is checked on honest flows only (the recorded tree equals the sealed branch's).
  WP7's own tests make the seal refuse a different tree; no cross-package flow here produces one.
- The ACP leg relies on the bridge sending SIGTERM when its stdin ends (`extensions/tower-goal/acp.ts`), and
  `FAKE_ACP_LINGER` handles that signal. An adapter that ignores SIGTERM would be killed by the engine's shutdown
  timeout instead; that path is not exercised here.
- The blocked report and the abandon in the hand-in window are run on Pi only.
- `wall_ms` is read by opening the store after the supervisor quits (the summary does not carry it).
- The upgrade test's schema-26 database is this Tower's database cut back, not one an older Tower wrote. It matches
  migrations 27 and 28 column for column and removes the event fields the second batch added; other differences an
  older Tower's log might have (from before the second batch) are not modelled.
- `holds_tower_refs` still treats an unreadable `packed-refs` as holding refs (fail closed), so a workspace with a
  damaged `packed-refs` is never cleared on its own; the goal is paused with a card, as before. Since review round 1
  the same holds for a `packed-refs` with more than one link.

### Deferred

- Observation 1 (the crash window between a hand-in's run end and its claim): needs a design call on whether
  recovery should treat a `Running` goal whose run already ended `submitted` as a kept submission.

### For the integrator

- Three code commits plus this file, then review round 1's four (`3613067`, `8ae200a`, `b9a3c6d`, `6361494`; see
  "Review round 1" at the end of this file). `e52bb25` is tests and the fixture knob only; `aa092c6` and `3936f89` are the two fixes, each
  with its red test. They apply in order on `c8040e9`.
- F-IDs: XWP2-1 and XWP2-2 are this file's names; assign the next free F-IDs (F-104 and F-105 if no other package
  took them) in FINDINGS.md.
- Add the SECURITY.md rows above, then rerun `node tools/security-tests.mjs`.
- CHANGELOG: the two lines above. docs/17: the notes above. README: no change.
- No migration, no ts-rs type change, no `src/gen` change, no frontend change, no new UI string; the JS budget is
  untouched.
- The fixture knob: `fake_acp.py` `FAKE_ACP_LINGER`. Unset by every other test.
- The independent checker's revert: `git checkout c8040e9 -- crates/tower-supervisor/src/verify/mod.rs crates/tower-git/src/satellite.rs`,
  then `cargo test -p tower-supervisor --test cross_wp_2`: on round 2's HEAD exactly the two red tests failed; after
  review round 1, four fail (16 passed, 4 failed), and `cargo test -p tower-git --test prepare_recovery` fails three
  (6 passed, 3 failed). See "Review round 1" (end of this file), "How red was checked".
- The upgrade test needs the `sqlite3` CLI with `ALTER TABLE … DROP COLUMN` (3.35+) and JSON functions. It passed
  with macOS's `/usr/bin/sqlite3` (3.54.0 here); a CI runner's macOS image ships one too.
- `cross_wp_2.rs` takes about 90–110 s with `RUST_TEST_THREADS=3`; interaction 2's tests each wait 10 s after the
  stop on purpose.

### Review round 1

An independent reviewer reviewed round 2 (verdict: pass) and raised four minor issues. The review also listed
findings it judged not actually fixed, and tests that would not fail without their fix. Each item was checked against
the code. All four issues were valid, and all four were fixed in this round. The two list items that are not
duplicates of the four issues (a residual window and an edit reverted during the run) were checked, are pre-existing,
and are recorded below as open.

| SHA | Subject |
|---|---|
| `3613067` | test: a link on the way to Tower's refs keeps a half-made workspace (XWP2-2 review) |
| `8ae200a` | fix: a hard link at packed-refs keeps a half-made workspace, never opened (XWP2-2 review) |
| `b9a3c6d` | fix: a verification cut short during the carry's held-out read gives no outcome (XWP2-1 review) |
| `6361494` | test: a carry whose held-out read fails is paused with the environment problem (XWP2-1 review) |
| (this file) | docs: XWP round 2, review round 1 |

Non-test sources changed in this round:
- `crates/tower-supervisor/src/verify/mod.rs`: `passed` takes the verification's `Cancel`. After the carry's held-out
  read it returns with no outcome if the verification was cut short. Two call sites pass `cancel`.
- `crates/tower-git/src/satellite.rs`: `holds_tower_refs` reads `packed-refs` only when `symlink_metadata` shows a
  regular file with one link. It then opens the file (`O_NOFOLLOW | O_NONBLOCK`) and checks the opened file the same
  way. Anything else counts as holding Tower's refs.

New test fixture: `SlowListing` in `cross_wp_2.rs`, a `git` wrapper placed first on the `PATH` Tower runs with. The
supervisor resolves git once, from that `PATH` (`env.which("git")`), and `ShellEnv::from_pairs` lets a later `PATH`
pair win. The wrapper works like this:
- While a `hold` file exists, each `ls-files … --ignored …` call waits until the test lets it go. This is how Tower
  reads the held-out tests; `tower-git/src/lib.rs:406` is the only place that passes `--ignored`.
- A listing let go with `fail` exits 128 with a git-style message.
- Every other call `exec`s the real git unchanged.
- A held call gives up by itself after 60 s, and at once when the fixture is dropped, so a failed test leaves no
  process behind.

The test finds the carry's read exactly. Each held listing blocks its verification, so a listing held while the trace
already shows the new `verify_finished` can only be the one made in `passed`, after the pass was recorded. Earlier
listings (the bench's digest read and the held-out copies) are let go one by one.

No migration, no event or API type change, no `src/gen` change, no frontend change, no new user-visible string.

#### Issue 1: a verification cut short during the carry's held-out read could still carry the acceptance

**Valid.** Checked in the code:
- `passed` awaits `read_held_out_digest`. That lists your repository's ignored files with git and reads the matches,
  which takes seconds on a large ignored tree.
- The await comes after `VerifyFinished` is appended and after the last `cancel.is_cancelled()` (`verify/mod.rs`, the
  check before `set_mode`).
- A pause in that window runs `cancel_held`, which removes the verification's map entry and cancels it, then moves the
  goal `Verifying → Paused` (`control.rs:146-150`).
- "Verify again" (`retry_verify` → `spawn_asked`) finds no entry, so it starts a new verification at once, not queued
  behind the old one. That verification's `claim` takes `Paused → Verifying` (asked).
- When the cut-off verification's read returns, its pass still stands. `VerifyStarted` does not clear
  `verified_pin`, so it records `AcceptanceCarried` from `Verifying`.
- The verification you asked for then ends on an `Accepted` goal. Its transition is refused, and the task logs an
  `EngineError` and a toast.

On base `passed` had no await, so the window was synchronous code: a "verify again" (a click after the pause) could not
land in it.

**Test** (`cross_wp_2.rs`):
`a_pause_while_the_carry_reads_the_held_out_tests_leaves_the_goal_to_the_next_verification`. The project has held-out
tests, so the carry reads them. The steps:
1. The goal is accepted and queued.
2. "Verify again" runs with `hold` on, and the test finds the carry's read and keeps it held.
3. Pause, then "verify again". The test waits until the goal is `Verifying` again (the new claim).
4. The test lets the cut-off verification's read return, waits for its git to end, then 2 s more. Meanwhile the new
   verification is held in its own bench reads, so nothing of it can finish, and any change to the goal in that time
   is the cut-off one's.

Assertions:
- The goal is still `Verifying`.
- The only state changes after the pause are `Paused` then `Verifying`.
- With `hold` off, the new verification ends: `Accepted`, carried once, after its own `verify_finished`.
- No error, no run, and the entry does not stay retesting.

**Red** on `5c3185c`'s `verify/mod.rs` (final test file):

```
---- a_pause_while_the_carry_reads_the_held_out_tests_leaves_the_goal_to_the_next_verification stdout ----
thread '…' panicked at crates/tower-supervisor/tests/cross_wp_2.rs:748:5:
assertion `left == right` failed: the verification the pause cut off changed the goal after the pause: [
    "state_changed",
    "state_changed",
    "mode_changed",
    "state_changed",
    "pinned",
    "verify_started",
]
  left: Accepted
 right: Verifying
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 18 filtered out; finished in 8.25s
```

The events after the pause, in order:
1. `Verifying → Paused`: the pause.
2. `Paused → Verifying`: the new claim.
3. The new verification's `mode_changed`.
4. `Verifying → Accepted`: the cut-off verification's carry.
5. The new verification's `pinned` and `verify_started`.

On `c8040e9`'s sources the test fails earlier, at `cross_wp_2.rs:684`: "the verification ended with no read of the
held-out tests after its pass". Base has no carry read, so there is nothing to hold; the race did not exist there in
this form.

**Fix** (`b9a3c6d`). `passed(inner, goal, cancel, …)`: right after `read_held_out_digest` returns, `if
cancel.is_cancelled() { return Ok(()) }`, as after the snapshot. A cut-off verification gives no outcome, and the one
you asked for decides alone.

Not done: holding the verifications' lock across the check and the transition. After the check, two store reads remain
before the transition, all synchronous, as for every other outcome after its last cancel check. A pause landing there
is refused by the lifecycle (`Paused` takes neither outcome), and the task drops that error because it was cancelled.
A "verify again" cannot land there.

**Green.** The test alone passes in 7.6 s. The first version of the test read the queue entry right after the goal
left `Verifying`, before `merge_queue::after_verification` had run, and failed on the fixed code at `:761` (entry
still `Retesting`; with the interaction 1 tests, 4 passed and 1 failed). It now waits for the entry to leave
`retesting` and asserts only that it does. On HEAD `6361494`, `cargo test -p tower-supervisor --test cross_wp_2 --
a_pause_while_the_carry a_carry_whose held_out_test_edited setup_changed same_inputs` gave 5 passed, 0 failed (33.0 s).
Five full runs are below.

**Observation (no change).** After this sequence the queue entry settles `Ready`. The test prints
`Some(Ready)` in a debug run; it asserts only that the entry is not left retesting. The cut-off verification ended
while the new one held the goal, so `merge_queue::after_verification` returned on `Verifying` and kept the entry. The
new verification carried the acceptance, and its check set the entry `Ready`. In interaction 2's
`a_pause_during_the_queues_re_verification_stops_it_and_verify_again_brings_it_back`, the cut-off verification winds
down while the goal is `Paused`, so the entry is removed and "verify again" leaves the goal accepted but not queued.
The same user steps can therefore leave the goal queued or not, depending on whether the cut-off verification had
ended before "verify again" claimed the goal. Base behaves the same way when the cut-off verification is still in its
snapshot (a `spawn_blocking` followed by a cancel check). The state reached is not wrong in either case: what is queued
was verified just now and carried. Making both cases the same, for example by removing the entry at the pause, is
left to the integrator.

#### Issue 2: half of fix 2 had no test

**Valid.** Reverting only the per-step `symlink_metadata` closure in `holds_tower_refs`, and keeping the new
`packed-refs` code, turned no test red. The round-2 red test plants only `.git/packed-refs` as a link.

**Test** (`3613067`, `crates/tower-git/tests/prepare_recovery.rs`):
`a_link_on_the_way_to_towers_refs_is_not_followed_and_keeps_the_workspace`. It uses a half-made workspace (`git init`
and a file), first with `.git/refs/tower` as a link to an empty folder outside, then a second one with `.git/logs` as a
link to an empty folder outside. In each case `clear_unrecorded_workspace` must refuse, the workspace and the link must
stay, and the outside folder must stay as it was (still a folder, still empty). The folder is empty on purpose: if it
held entries, base would refuse too and the test would not be red.

**Red**:
- On `c8040e9`'s `satellite.rs`: `prepare_recovery.rs:184` "cleared after listing a folder outside through a link".
- With only the closure reverted on `5c3185c` (the reviewer's exact claim): `:184`, the same failure.
- With the first variant removed as well (the `.git/logs` step alone): "cleared after looking into a folder outside
  through a link", reported at `:189` of that temporarily cut, unformatted copy. In the committed file this is the
  `.git/logs` assertion at `:192`–`:195` (formatted over four lines); the commit message of `3613067` quotes the cut
  copy's line.

The mutated file was restored and `git status` was clean after each run.

**Green** on `5c3185c` and on HEAD.

#### Issue 3: a hard link at `.git/packed-refs` was opened and read

**Valid. Fixed, not reworded.** `O_NOFOLLOW` stops only symbolic links.
- A `packed-refs` hard-linked to a regular file outside the workspace (same volume) was opened and read.
- One hard-linked to an outside FIFO was opened for reading (non-blocking) before the type check refused it.

The open is observable outside the workspace. On this macOS, a non-blocking read-open of a FIFO, closed at once, lets
through a writer that was blocked on that FIFO. Checked with a Python experiment: "writer woke: True".

**Tests** (`8ae200a`, `prepare_recovery.rs`):
- `a_packed_refs_hard_linked_to_a_file_outside_is_not_read_and_keeps_the_workspace`. A `packed-refs` hard-linked to
  an outside file that holds no Tower refs must keep the workspace, and the file must be unchanged. The same test has
  an honest control: the same content, as the workspace's own file with one link, is read and the workspace is
  cleared.
- `a_fifo_hard_linked_at_packed_refs_is_never_opened`. A thread stands in for your process and blocks opening the
  outside FIFO for writing. The check must not let it through, and the workspace must stay. The test then lets the
  writer go itself, so the thread always ends.

**Red**, the same on `5c3185c` and on `c8040e9`:

```
thread 'a_packed_refs_hard_linked_to_a_file_outside_is_not_read_and_keeps_the_workspace' panicked at crates/tower-git/tests/prepare_recovery.rs:214:5:
read a file outside the workspace through a hard link
thread 'a_fifo_hard_linked_at_packed_refs_is_never_opened' panicked at crates/tower-git/tests/prepare_recovery.rs:257:5:
the check opened a FIFO outside the workspace through a hard link
test result: FAILED. 7 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out
```

**Fix** (`8ae200a`). `packed-refs` is looked at with `symlink_metadata` before it is opened. It is read only if it is
a regular file with `nlink == 1`, and the same check is repeated on the opened file. Anything else counts as holding
Tower's refs (fail closed), as a link already did, so the workspace is not cleared and the goal is paused with its
card.

An honest `packed-refs` has one link: git writes it by renaming a lock file, and a clone writes its own. The existing
honest controls stay green: `an_unrecorded_workspace_without_towers_refs_is_cleared`,
`a_workspace_holding_towers_refs_is_never_cleared` (packed), and the supervisor's
`a_half_prepared_workspace_with_links_out_is_cleared_without_touching_what_they_point_at`.

**Green.** `cargo test -p tower-git`: 61 passed. `cargo test -p tower-supervisor --test cross_wp_2 -- half_prepared
re_prepared link_in_place`: 4 passed.

**Remaining.** Something could swap `packed-refs` for a FIFO hard link between the `symlink_metadata` and the `open`.
The check on the opened file then refuses it, but the open has already happened. That needs something writing in the
half-made workspace at that moment. No agent has run there (`run/mod.rs:385-386`), and the file is never read through
a symbolic link. Recorded under known limitations below.

#### Issue 4: the failed held-out read path had no test

**Valid.** The round-2 evidence stated this behaviour as fact, but no test or run showed it.

**Test** (`6361494`): `a_carry_whose_held_out_read_fails_is_paused_with_the_environment_problem`. The wrapper makes the
carry's listing fail as git does. Assertions:
- The goal is `Paused(VerifyEnvError)` and was never `Accepted` in between.
- The pass stays in the log (`VerifyFinished(passed)`).
- The entry is out of the queue, an `EngineError` carries the git message, and `run_no` is unchanged.
- "Verify again" from that pause, with the repository readable again, brings the acceptance back with no run.

The test guards behaviour that fix 1 introduced, so it passes on `5c3185c`.

**Mutation M12** (the read's error ignored: `let _ = read_held_out_digest(…).await;`): red.

```
thread 'a_carry_whose_held_out_read_fails_is_paused_with_the_environment_problem' panicked at crates/tower-supervisor/tests/cross_wp_2.rs:809:5:
assertion `left == right` failed: [ "state_changed", "mode_changed", "pinned", "verify_started", "criterion_result",
    "criterion_result", "sentinel_hit", "canary_checked", "mode_changed", "verify_finished", "state_changed", … ]
```

The goal was carried to `Accepted`. On `c8040e9`'s sources the test fails at `:684` (no carry read there), like issue
1's test.

#### The reviewer's "findings not actually fixed"

1. *The fix opens a new stale-carry race (pause plus "verify again" during the read).* This is issue 1, fixed above.
2. *The residual window (an edit after the read, before the transition).* Correct, and unchanged. Two store reads
   happen in between, with no I/O on your repository. Accept has the same window between its read and its seal. Closing
   it would mean holding the store across a read of your repository. It stays under known limitations.
3. *An edit reverted during the run.* Correct, pre-existing WP8 behaviour that accept shares; deferred. The inputs key
   holds the digest read when the bench opens. The held-out step copies the held-out tests from your repository
   again, and so do the base run and the source-only step when they run (`bench.rs:407`, `held_out.rs:260`,
   `source_only.rs:159`). The canary and perturbation steps reuse the files already copied. An edit made and reverted
   between bench open and the carry leaves the two digests equal while one copy ran other content. Closing it would mean keying what each copy actually
   copied (the bench digests every copy, and a pass whose copies differ does not stand). That is a change to WP8's
   design (ADR-242's amendment), so it is recorded under "Deferred" below.
4. *Hard links at `.git/packed-refs`.* This is issue 3, fixed above.
5. *The per-step half had no test.* This is issue 2, tested above.

#### The reviewer's "tests that would not fail without the fix"

- *The 16 non-red `cross_wp_2` tests pass on base.* Agreed. They are integration guards by design, and the tables
  above already mark them as passing on base. No change.
- *`a_setup_changed_while_accepted_work_is_verified_again_does_not_carry` passes on base.* Agreed: setup lives in the
  projects table, so `inputs_now` changes at once (WP8). It was never claimed red. It was in the same SECURITY row as
  the fix, though, and that was misleading. The rows above now separate the tests that are red on base from the
  guards, and this test has its own row as a guard of WP8's property. M1 shows the test is live.
- *The three XWP2-2 guard tests pass on base.* Agreed. The same correction applies: the row now marks them as guards,
  and the tests that are red on base are listed separately, including the three new tower-git tests.
- *No test failed when only the `any` closure was reverted.* This is issue 2, now red (`:184`, and the `.git/logs`
  assertion on its own).
- *The reviewer confirmed both red tests by reading the code.* Confirmed by running them as well; see the next
  section.

#### How red was checked (review round 1)

The checker's method on HEAD `6361494`:
1. `git checkout c8040e9 -- crates/tower-supervisor/src/verify/mod.rs crates/tower-git/src/satellite.rs`
2. `cargo test -p tower-supervisor --test cross_wp_2`
3. `cargo test -p tower-git --test prepare_recovery`
4. `git checkout HEAD -- <the two files>`, after which `git status` was clean.

Results:
- `cross_wp_2`: 16 passed, 4 failed (115.9 s).
  - `a_held_out_test_edited_while_accepted_work_is_verified_again_does_not_carry`: `:374`, Accepted vs InReview, as in
    round 2.
  - `clearing_a_half_prepared_workspace_never_reads_through_a_link_in_its_git_folder`: `:1218`, the same failure as
    round 2's `:967`; the line moved because tests were inserted above it.
  - `a_pause_while_the_carry_reads_the_held_out_tests_leaves_the_goal_to_the_next_verification` and
    `a_carry_whose_held_out_read_fails_is_paused_with_the_environment_problem`: both at `:684`, "the verification ended
    with no read of the held-out tests after its pass".
- `prepare_recovery`: 6 passed, 3 failed: `:184`, `:214` and `:257`, all three new tests.

The tests from round 2 kept their line numbers above `:684`. Issue 1's test is red against `5c3185c`'s `verify/mod.rs`
at `:748`, as shown above.

#### Mutation runs (review round 1)

Each run used targeted tests only. The file was restored afterwards and `git status --short` showed only the intended
changes.

| # | Mutation | Tests run | Result |
|---|---|---|---|
| M12 | `passed`: the carry read's error ignored (`let _ = read_held_out_digest(…).await;`) | `a_carry_whose_held_out_read_fails…` | red (`:809`: carried to `Accepted`) |
| M13 | `holds_tower_refs`: only the `any` closure back to `read_dir` through links, with the new `packed-refs` code kept | `a_link_on_the_way…` | red (`:184`); with the first variant removed, the `.git/logs` assertion (`:189` of the cut copy; see issue 2) |
| M14 | issue 1's fix removed (`5c3185c`'s `verify/mod.rs`) | `a_pause_while_the_carry…`, `a_carry_whose…` | the first red (`:748`), the second green (it does not depend on the cancel check) |
| M15 | issue 3's fix removed (`5c3185c`'s `satellite.rs`) | `prepare_recovery` | 2 red (`:214`, `:257`) |

#### Green runs (review round 1, HEAD `6361494`, `CARGO_BUILD_JOBS=4 RUST_TEST_THREADS=3`)

`cargo test -p tower-supervisor --test cross_wp_2`, five times in a row:

| Run | Result | Wall time |
|---|---|---|
| 1 | 20 passed, 0 failed | 118 s (tests 102.8 s; includes the build) |
| 2 | 20 passed, 0 failed | 91 s (90.3 s) |
| 3 | 20 passed, 0 failed | 93 s (93.1 s) |
| 4 | 20 passed, 0 failed | 91 s (90.8 s) |
| 5 | 20 passed, 0 failed | 93 s (92.9 s) |

- `cargo test -p tower-git`: 61 passed (10, 5, 9, 21, 11, 5, 0 by binary; `prepare_recovery` 9, three of them new).
- `cargo test -p tower-supervisor`: exit 0, 862 s. lib 204; adversarial 8 (1 ignored, pre-existing); budget 17;
  cross_wp 11; cross_wp_2 20; demo 1; esm_guard 4; evidence 81; evidence_scope 15; flow 50; git_confinement 8;
  identity 12; infra 20; isolation 21; lifecycle 20; loopback_protocols 1; perf_verify 0 (1 ignored, pre-existing);
  real_pi 2. No failure, so no rerun was needed.
- `cargo fmt --all --check`: clean.
- `cargo clippy -p tower-git --all-targets -- -D warnings` and `cargo clippy -p tower-supervisor --all-targets -- -D
  warnings`: clean.
- `tools/line-limit.sh`: exit 0 (`verify/mod.rs` has 728 lines before its inline test module).
- `node tools/security-tests.mjs`: "all 340 tests SECURITY.md names exist and CI runs them" (SECURITY.md itself is
  not changed here; the integrator adds the rows above and reruns it).

#### Known limitations added in review round 1

- `holds_tower_refs` cannot rule out a swap of `packed-refs` between its `symlink_metadata` and its `open` (issue 3,
  "Remaining").
- The `SlowListing` fixture replaces the `git` that Tower resolves for the two tests that use it. Every call except
  the held listing goes straight to the real git, and nothing else in those flows passes `--ignored`.
- Issue 1's test lets the cut-off read return and then waits 2 s before it looks at the goal. On the unfixed code the
  carry follows the read within milliseconds. A machine slow enough to take longer than 2 s could hide the red, but
  never makes the fixed code fail: with the fix, the cut-off verification never changes the goal.

#### Deferred in review round 1

- An edit of the held-out tests that is reverted while a verification runs ("findings not actually fixed", item 3).
  Pre-existing, shared with accept. Closing it needs WP8's key to cover what each copy actually copied, which is a
  design change.
- Making the queue entry settle the same way in both orderings of a cut-off verification's end and a new "verify
  again" claiming the goal (issue 1, observation). Pre-existing, and not a wrong state.

#### Updates to round 2's sections above

Made in this round, so the integrator reads one consistent file:
- The test count in the round's introduction.
- Interaction 1: the failed-read sentence now names its test, and points to issue 1.
- XWP2-2's fix: points to `8ae200a`.
- "SECURITY.md rows to add": rewritten. It marks the tests that are red on base and the guards, adds the five new
  tests, and words the link property for symbolic and hard links.
- The CHANGELOG security line: says "symbolic or hard".
- The docs/17 notes: the cut-off verification, the `packed-refs` rule, and the test counts.
- "Known limitations": the more-than-one-link case.
- "For the integrator": the commit list and the checker's expected reds.

---

## XWP-2 follow-up: the ACP budget under load

`a_pause_while_an_acp_hand_in_finishes_counts_the_run_once_on_the_goals_budget` (cross_wp_2) passed alone and failed
under the load of other suites: in `tools/pre-push.sh` at `cross_wp_2.rs:920` ("run 1, once": `Paused`/`Human`,
`cost_usd` 0.5, expected 0.25), and once with evidence, flow and cross_wp_2 run together at `:944` ("both runs, each
once"). Branch `wp/xwp-2b` from `6e79dbd`. Fix: `1708439`.

### Red, with the trace

Reproduced with temporary diagnostics (removed before the commit): the goal's trace with times, and `fake_acp.py`
logging each prompt it received and its running cost. The plain recipe (evidence with `RUST_TEST_THREADS=8`, flow
and cross_wp_2 at once) passed 7 times out of 7 on this machine that day. With 4 more copies of the test binary
looping the test beside the recipe, it failed 1 time in 42:

```
panicked at crates/tower-supervisor/tests/cross_wp_2.rs:939:5:   (:920 without the diagnostics)
run 1, once: GoalSummary { state: Paused, pause_reason: Some(Human), cost_usd: 0.5, cost_unmeasured: None, run_no: 1, … }
…
1795823935424 assistant_message
1795823935429 cost_updated 0.25 None
1795823935435 injected prompt "You stopped without calling `submit`. If the goal is done, c"
1795823935441 submitted                    <- the first prompt's hand-in, read after the reminder
1795823935445 tool_started submit
…                                          (the agent does the work again)
1795823935480 submitted
1795823935508 cost_updated 0.5 None
1795823935552 mode_changed Settled
1795823939331 run_ended 1
```

`fake_acp.py`, same process: `cost so far 0.25`, 28 ms later ``prompt #2: 'You stopped without calling `submit`…'``,
then `cost so far 0.5`.

### Cause

A product bug in the ACP bridge, not in the accounting. The engine really spent twice, and the ledger
(`run/budget.rs`, the count minus the run's baseline) recorded what it reported.

- Tower's MCP server told the bridge of each call's start and end with fire-and-forget writes on its socket
  (`bridge.send`, `extensions/tower-goal/acp.ts:328` and `:335` at `6e79dbd`) and answered the agent at once (`:336`).
- The bridge reads that socket (`:396–414`) and the agent's own output (`:486`) as two separate streams. When it read
  the end of the prompt first (`:621`), it wrote `message_end`, `turn_end`, `agent_end` and `agent_settled` (`:649`)
  before the hand-in's `tool_execution_start`/`end`.
- Tower read a settle with no hand-in and reminded the agent once (`run/events.rs:509–513`). That is correct for what
  it read. The agent handed in again, and the fake prices each prompt, so the bridge's count was $0.50 for run 1. The
  `:944` failure was not seen here; the same race in run 2 would give it (inferred, not observed).

The test's expectation is right: the agent handed in during its first prompt, and nothing should have prompted it
again.

### Fix (`1708439`)

The MCP server waits for the bridge to acknowledge a call's end (`bridge.ask`) before it answers the agent. The bridge
acknowledges once it has written `tool_execution_end` and noted a hand-in. Start and end travel on the same ordered
socket, and an agent cannot end its prompt before it has the call's result. So every call's events reach Tower before
the end of the prompt that made the call. The cost is one socket round trip per tool call.

The bridge's own `submitted` flag (`:413`, read at `:646` to decide whether to send a queued note after a turn) was
stale in the same window. The same acknowledgement closes it, but no test exercises it.

### Regression test (no load)

`an_acp_hand_in_the_bridge_reads_late_is_not_reminded_and_counts_once` (cross_wp_2) uses a new fixture knob.
`fake_acp.py` `FAKE_ACP_SLOW_SOCKET=<seconds>` puts a socket of its own in front of the bridge's. It passes each of
the MCP server's messages on that much later, in order, and the bridge's answers come back at once. With 0.5 s:

- On `6e79dbd` it was red 6 times out of 6, 1.0–1.4 s each, with `the brief alone, no reminder` and `left: 2, right: 1`.
  The two prompts were the brief and ``You stopped without calling `submit`…``.
- On `1708439` it is green: one prompt, one `submitted`, `InReview`, $0.25. It takes about 3.7 s.

### Runs on `1708439`

Run on the working tree just before that commit, with the same content.

- The recipe 6 times: cross_wp_2 21/21 each time (both tests), evidence and flow green.
- With the recipe plus 4 looping copies of both tests, 2 rounds:
  - No cost failure in 78 runs of the ACP pause test.
  - The regression test passed 78 times out of 78.
  - 4 runs failed at `:893` (below).
- `cargo test -p tower-supervisor --test cross_wp_2 --test budget --test lifecycle`: 21, 17 and 20 passed.
  `--test identity --test evidence_scope` (also ACP): 12 and 15 passed.
- Gates:
  - `cargo fmt --all --check`: clean.
  - `cargo clippy -p tower-supervisor --all-targets -- -D warnings`: clean.
  - `tools/line-limit.sh`: exit 0. `acp.ts` has 754 lines.
  - `node tools/security-tests.mjs`: "all 384 tests SECURITY.md names exist and CI runs them".
  - `node --test` on the extension's tests: 43 passed.

### Not changed: the time check at `:893` under heavier load

With the 4 extra copies, `assert_counted_once` sometimes fails with, for example, "run 1 counts its own time
(16540 ms, 19472 ms between its events)". It is not the bridge:

- The Pi tests fail the same way. In 2 more rounds with the timer below (filter `hand_in`): the Pi pause test 5
  times in 82 runs, the abandon test 3 times in 82, the ACP pause test 5 times in 82 (no cost failure). Over the 4
  heavy rounds, the ACP pause test ran 160 times: 0 cost failures, 9 failures here. The regression test passed 160
  times out of 160.
- A temporary timer in `control::end_run` showed that each failure's gap equals the end snapshot, to within 1 ms
  (2060–2932 ms in the failures).
- `ran_ms` is taken in `budget::end` before `end_run` snapshots the workspace (`control.rs:290`) and appends
  `run_ended` (`:297`). So the span between the events includes Tower's end snapshot, and the test allows 2 s.

It never failed under the recipe (13 runs, before and after the fix) and is left as it is. To fix it, keep the upper
bound and measure the lower bound without the end snapshot, then rerun the mutations that matter.

### Known limitations

- An ACP adapter that ends a prompt while one of its MCP calls is still unanswered could still race. ACP agents wait
  for their tool results, and no adapter is known to do this.
- `bridgeClient` has no handler for its socket closing. If the bridge's socket died, a call's end now waits forever
  where it was dropped before. The bridge owns the agent's process, so this only happens when the run is gone.

### For the integrator

- cross_wp_2 goes from 20 to 21 tests. docs/17's `tests/cross_wp_2.rs`（20 条）becomes 21, and the line names
  `FAKE_ACP_SLOW_SOCKET` beside `FAKE_ACP_LINGER`.
- Register a finding for the bridge race (its effect is a second prompt, real spend, after a hand-in).
- CHANGELOG `[Unreleased]`, Fixed: "An agent run through ACP (Claude Code, Codex, Gemini CLI, OpenCode) that handed
  in its work is no longer reminded to hand in and run again when the machine is busy, which spent its prompt a second
  time."
- SECURITY.md, README: no change.

### The time check at `:893`, fixed (`c9ca3db`)

The section above left this check as it was. It then failed 1 time in 6 under the plain recipe in the independent
verification, so it would have kept `tools/pre-push.sh` red now and then. Fixed in the test, not the product:

- The upper bound stays: a run's time is below the span between its events plus 2 s, so the pause or the time
  between runs is not counted.
- The lower bound no longer uses the span, which holds Tower's end snapshot. A run's time runs until its engine
  exited, and these tests' engines take 3 s to exit once stopped (`submit_linger`, `blocked_linger`,
  `FAKE_ACP_LINGER=3`). So the time is at least the engine's last event plus 3 s, less 250 ms for the clocks. Unloaded
  the margin was 28–39 ms.
- A lower bound from the engine's last event alone was tried first and dropped: the engine's last event came 4–580 ms
  after the start while the runs took about 3 s, so it would have let almost any under-count through.
- Mutations at `budget::end`, each run on all four callers (the Pi and ACP pause tests, the blocked report, the
  abandon): half the time, and the time plus 3 s. Each failed all four at this check, and all four pass without it.
- Under heavy load on `c9ca3db`, 2 rounds: the recipe (evidence, flow and cross_wp_2 at once) plus 4 copies of the
  cross_wp_2 binary looping the four callers 10 times each. All four callers passed 40 times out of 40 in each round,
  320 runs in all, with no failure at this check or the cost checks. Evidence (85), flow (50) and cross_wp_2 (21) were
  green in both rounds. Before the fix the same load failed this check 17 times in 324.
