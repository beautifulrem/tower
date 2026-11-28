# WP9 — Run lifecycle: half-prepared workspaces, unknown engines, resume/verify race, preflight race, a pause while a hand-in finishes

Branch `wp/9-run-lifecycle`, base `058de75`. Findings F-032, F-034, F-055, F-093, F-094, plus one found while
implementing F-094 (here called WP9-impl-1: a verification's cancel was dropped when no command was running).

## Commits

| Commit | Subject |
|---|---|
| `769538a` | test: red tests for the run lifecycle under interruption and races (WP9) |
| `ad53936` | fix: an engine that is unknown or not installed never runs Claude Code's adapter (F-034) |
| `713db46` | fix: an interrupted workspace preparation never stops the goal for ever (F-032) |
| `dd9dca8` | fix: a preflight cut short by a pause records nothing about your code (F-093) |
| `5efbd55` | fix: a verification's cancel holds even when no command is running (WP9-impl-1) |
| `8c52a25` | fix: an engine named otherwise than its profile runs no adapter (F-034, the trust tier) |
| `65db42c` | fix: a pause, a resume and "verify again" end consistent around a hand-in (F-094, F-055) |
| `39e084d` | test: the second order of F-055, an engine named as no profile, any error |

F-055 and F-094 share one commit because they share one mechanism: a verification now takes the goal into
`verifying` first thing, in one store step with its checks (`verify::claim`). Without it neither fix holds.

## How red was checked

Every new test uses only public APIs (`Supervisor`, `tower_git::Git`, `tower_verify::Cancel`) and the test fixtures,
so it compiles against the base sources. The exception is `crates/tower-git/tests/prepare_recovery.rs`, which calls the
new `Git::clear_unrecorded_workspace` (see F-032). Procedure, run in the worktree with everything committed:

```sh
cd tower-wp5
git checkout 058de75 -- crates/tower-supervisor/src crates/tower-git/src crates/tower-verify/src
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3
cargo test -p tower-supervisor --test lifecycle
cargo test -p tower-verify --test cancel
git checkout HEAD -- crates/tower-supervisor/src crates/tower-git/src crates/tower-verify/src
git status --short   # clean
```

The fixture changes (`fake_pi.py`: scenarios `submit_linger` and `blocked_linger`) stay in place. They only add
scenarios; no existing scenario changes.

Result on base (final tests, HEAD `39e084d`): `lifecycle` 2 passed, 10 failed. The two that pass are the
controls (`a_recorded_workspace_keeps_the_agents_work_across_a_pause`, `an_installed_engine_still_runs_on_its_own_adapter`).
`tower-verify --test cancel`: 0 passed, 1 failed. `git status --short` afterwards showed only this file (then uncommitted).
Full output was saved outside the repository; the excerpts below are trimmed (traces cut, temp paths shortened).

## F-032 — an interrupted workspace preparation stops the goal for ever

**Red tests** (`crates/tower-supervisor/tests/lifecycle.rs`):

- `a_workspace_preparation_cut_short_does_not_stop_the_goal_for_ever`: a draft goal; `work/<id>` holds what a
  preparation Tower did not finish left (`git init` and a half-written file); ratify.
- `a_workspace_prepared_but_never_recorded_is_prepared_again`: `work/<id>` is a whole clone whose
  `WorkspacePrepared` was never recorded (Tower quit in between); ratify.
- Control, green on base and on the fix: `a_recorded_workspace_keeps_the_agents_work_across_a_pause`. A recorded
  workspace keeps the agent's file across pause and resume, and is prepared once.

Interruption seam: none was needed in shipped code. A preparation cut short leaves exactly a directory at
`work/<id>` and no `WorkspacePrepared` event, which the test builds by hand before the goal's first start.

Red on base:

```
---- a_workspace_preparation_cut_short_does_not_stop_the_goal_for_ever stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:168:5:
            message: "Could not prepare the workspace: workspace already exists: …/T/.tmpDgg6vv/tower/work/G-0001",
  left: Paused
 right: InReview

---- a_workspace_prepared_but_never_recorded_is_prepared_again stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:184:5:
            message: "Could not prepare the workspace: workspace already exists: …/T/.tmp54hqkh/tower/work/G-0001",
  left: Paused
 right: InReview
```

**Fix** (`713db46`):

- `Git::prepare_workspace` builds the satellite in a sibling `work/.<id>.preparing-<pid>-<nanos>` (made with
  `create_dir`, so the umask applies as before), then renames it into place. `core.hooksPath` names the final path.
  So `work/<id>` either does not exist or is a finished satellite. A failure removes the sibling; `work/<id>` is never
  touched. Each preparation first removes the `.<id>.preparing-*` siblings that another process left (a Tower that
  was killed). It leaves its own process's alone, in case one is still under way.
- New `Git::clear_unrecorded_workspace(ws)`. `start_run_inner` calls it before preparing when the goal has no
  recorded workspace. No event recorded the workspace, so no agent of this goal ever ran there. It removes a plain
  directory there, unless it holds Tower's refs: `.git/refs/tower/*`, `.git/logs/refs/tower/*`, or a
  `refs/tower/` line in `packed-refs`, read from the files and not through git. Every run keeps `refs/tower/runs/<n>`
  at its start and every snapshot writes `refs/tower/pin`, so those refs mark an agent's work. It never removes:
  - a directory that holds Tower's refs;
  - a symlink;
  - anything that is not a directory;
  - a directory whose `.git` is not a plain directory;
  - a directory whose refs cannot be read.

  In those cases the start fails as before ("workspace already exists") and the goal pauses with its card.
- `project_check.rs` also uses `prepare_workspace`, for `checks/<project>/repo`. It removes `checks/<project>` first
  and gets the same atomic preparation. `tests/demo.rs`, which runs a project check, passes.

Supporting tests (`crates/tower-git/tests/prepare_recovery.rs`; new API, so they do not compile on base). They are
not red tests: they guard the new build-beside-and-move mechanism and the clearing rules. The first two would pass
against base's behaviour too (base built in place and removed the workspace on failure); the red tests for F-032 are
the two `lifecycle.rs` tests above.

- `a_prepared_workspace_names_its_own_path_and_leaves_nothing_beside_it`: hooksPath, branch, a clean status after
  the move, and a snapshot that works.
- `a_failed_preparation_leaves_neither_the_workspace_nor_its_build`.
- `what_an_unfinished_preparation_left_is_cleared_by_the_next`: another goal's leftover stays.
- `an_unrecorded_workspace_without_towers_refs_is_cleared`.
- `a_workspace_holding_towers_refs_is_never_cleared`: a loose ref, then a packed one.
- `only_a_plain_directory_is_ever_cleared`: a symlink, and a `gitdir:` file.

## F-034 — an unknown or unavailable ACP engine falls back to Claude Code's adapter

**Red tests** (`lifecycle.rs`). Each sets `claude_acp_command` to a command that leaves a marker, then runs Tower's
scripted ACP agent; node is required, and without it the test prints a skip:

- `an_unknown_engine_never_starts_claude_codes_adapter`: engine `no-such-engine`.
- `a_known_engine_that_is_not_installed_never_starts_claude_codes_adapter`: engine `codex`, with every PATH
  directory that has a `codex-acp` filtered out of the PATH Tower reads.
- `an_engine_named_otherwise_than_its_profile_runs_no_adapter` (added in `39e084d`): engine `Codex`, with a
  `codex-acp` on the PATH that leaves its own marker. The desk looks the tier up by the exact id
  (`labels.ts` `engineTrustTier`) and shows `experimental`; base matched the profile without case and ran Codex's
  adapter at Codex's tier (`restricted_s2`).
- Control, green on base and on the fix: `an_installed_engine_still_runs_on_its_own_adapter`. A `codex-acp` on the
  PATH that is the scripted agent; the goal reaches review and Claude Code's adapter never runs.

Red on base:

```
---- an_unknown_engine_never_starts_claude_codes_adapter stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:232:5:
Claude Code's adapter ran for engine `no-such-engine`: [ …trace… ]

---- a_known_engine_that_is_not_installed_never_starts_claude_codes_adapter stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:256:5:
Claude Code's adapter ran for engine `codex`: [ …trace… ]

---- an_engine_named_otherwise_than_its_profile_runs_no_adapter stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:309:5:
Codex's adapter ran for engine `Codex`: [ …trace… ]
```

**Fix** (`ad53936`, `8c52a25`, `run/config.rs` `engine_config`):

- A goal that runs behind the ACP bridge (`is_acp` and not a demo project) gets `TOWER_ACP_AGENT` only from its own
  engine, via `resolve_acp_command`. The Claude Code fallback is gone.
- The id must be exactly a profile's id, and exactly what the goal's contract names (when it names one). Otherwise
  the start fails like an unknown engine.
- Failure goes through the existing `fail_to_start`: an `EngineError` and `Paused(PrepareFailed)` with its card,
  worded with the existing string "启动引擎失败：{e}" / "Could not start the engine: {e}". `{e}` is the engine id plus the
  adapter binaries Tower looked for, e.g. "Could not start the engine: codex (codex-acp)". It names no path and
  needs no new UI string.
- Pi and demo goals no longer get `TOWER_ACP_AGENT` at all (they never read it).

**Ideal string for the integrator** (not added: no new UI strings in this WP):
"这台 Mac 上没有安装 {label} 引擎（找过 {binaries}）。安装后点“重试”，或在设置里换一个引擎。" / "The {label} engine is not installed
on this Mac (looked for {binaries}). Install it and retry, or choose another engine in Settings." For an id no
profile knows: "Tower 不认识引擎“{id}”" / "Tower does not know the engine “{id}”".

Finding while writing the control: `resolve_acp_command`'s `TOWER_ACP_COMMAND_<ID>` override can never fire.
`ShellEnv::from_pairs` keeps only the variables `passes()` allows, and these are not among them. The override is dead
code (see Known limitations). Before this fix, the override was the only way an unknown id could get an adapter.

## F-093 — a preflight cut short by a pause leaks into the next run's preflight

**Red test** (`lifecycle.rs`): `a_preflight_cut_short_by_a_pause_records_nothing_about_your_code`. Setup:

- C1 is `test -f done.txt || { if test -f .hold; then touch started; sleep 30; fi; exit 1; }`.
- `.hold` is a project local file (ignored by git), so the base phase of the first run's preflight blocks.

Steps and assertions:

1. Pause while that command runs, and wait until the checkout is gone.
2. Assert that no `BaselineResult` was recorded.
3. Remove `.hold`, resume, and assert the next preflight records C1 red on base with no error.

Red on base:

```
---- a_preflight_cut_short_by_a_pause_records_nothing_about_your_code stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:376:5:
assertion `left == right` failed: a stopped command is no fact about your code
  left: [(false, Some("\u{1d}could_not_run -\n"))]
 right: []
```

The base recorded the killed command as C1's baseline: `could_not_run`, no exit code, empty tail. A criterion with a
baseline is never run on the base again, so the next run's preflight skipped it, and the goal carried a verdict about
the cut rather than about your code. This is the WP5 flake (evidence/WP5.md, "A flake found while running").

**Fix** (`dd9dca8`, `verify/bench.rs`, `bench/loopback.rs`, `bench/looks.rs`):

- In the base phase, a criterion's command that returns after a cancel records nothing. The base phase ends as a
  cancelled verification (`Bench::cancelled()`).
- So does the loopback reopening: no `LoopbackOpened`, and the project's loopback setting is unchanged.
- So does a look's capture: no `LookCaptured` (a cancel can kill the browser mid-shot).

## WP9-impl-1 (new) — a verification's cancel was dropped while no command ran

Found implementing F-094. `tower_verify::Cancel::cancel` used `watch::Sender::send`. That returns an error and keeps
the old value when no receiver exists, and only a command in progress subscribes. A pause or abandon between two
criteria, or before the first, was therefore lost. The verification went on to judge, and transition, a goal the
pause had taken out of its hands: on the F-094 path the trace showed "Verification could not finish: transition
VerifyPassed is not allowed from Paused".

**Red test** (`crates/tower-verify/tests/cancel.rs`): `a_cancel_while_no_command_runs_still_holds`.

```
---- a_cancel_while_no_command_runs_still_holds stdout ----
panicked at crates/tower-verify/tests/cancel.rs:14:5:
the cancel was dropped: no command was running to hear it
test result: FAILED. 0 passed; 1 failed
```

**Fix** (`5efbd55`): `send_replace(true)`. It always stores the value, so every later `is_cancelled()` sees it. The
only callers of `cancel()` are pause, abandon, Tower's shutdown, `stop_verification` (terminal goals) and one unit
test. Nothing cancels a `Cancel` and expects to reuse it.

## F-094 — a pause while a hand-in finishes

**Red tests** (`lifecycle.rs`). Two fake-engine scenarios hand in, then take 3 s to exit, so a pause always lands
while Tower shuts the engine down:

- `submit_linger`: writes `done.txt` and submits.
- `blocked_linger`: reports blocked.

The tests:

- `a_pause_while_a_hand_in_finishes_keeps_the_submission_and_resume_verifies_it`. Wait for mode `Settled`, then
  pause. Assert:
  - no error of any kind in the trace;
  - exactly one `RunEnded` (`submitted`);
  - `Paused(Human)`.

  Then resume and assert the goal reaches review with `run_no == 1` and no error.
- `a_pause_while_a_blocked_report_finishes_keeps_its_card`: the same pause. Assert one `RunEnded` (`blocked`), no
  error, `Paused(AgentReportedBlocked)`, and the Paused card.

Red on base:

```
---- a_pause_while_a_hand_in_finishes_keeps_the_submission_and_resume_verifies_it stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:444:5:
            message: "Tower internal error: transition Submitted is not allowed from Paused",
  left: ["Tower internal error: transition Submitted is not allowed from Paused"]
 right: []

---- a_pause_while_a_blocked_report_finishes_keeps_its_card stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:472:5:
  left: [(1, "blocked"), (1, "paused")]
 right: [(1, "blocked")]
```

**Fix** (`65db42c`):

- **The first stop owns a run's end** (`run/events.rs`). `stop_engine` marks `stopping` under the mode lock only if
  no stop is under way. A later stop waits until the first has recorded the run's end, and records none of its own.
  The later stop is a pause while a hand-in finishes, a pause beside another pause, an abandon, or a quit. The wait
  is on a `watch` (`Flags.ended`), set by an `EndOwner` guard when dropped, so every path sets it, a failing or
  panicking one included. `settle_on` likewise returns whether it took the stop. `on_settled` starts the hand-in's
  finishing only if it did.
- **A hand-in's run stays the goal's until its end is recorded.** `finish_submitted` and `finish_blocked`:
  1. stop the agent's leftovers before the end snapshot, as before;
  2. record `RunEnded`;
  3. change the goal's state: Running→Claimed only if still Running, in one store step, or the blocked pause with
     its card;
  4. only then take the run out of `runs` (`forget_run`);
  5. for a hand-in, then spawn its verification.

  So a pause either finds the run and waits for that end, or finds the goal already claimed or paused. On failure the
  wrapper (`ended`) lets the run go and marks the end before reporting, because the report's pause would wait on it.
- **Pause and abandon cancel the verification and transition under the verifications' lock** (`control.rs`). Without
  this, a verification queued behind a preflight could start between the cancel and the transition and judge the
  paused goal. A preflight that was cancelled no longer starts the verification queued behind it. `pause()` also
  stops a run it finds on a goal that is already paused, instead of returning early.
- **A verification takes the goal first** (`verify::claim`), in one store step:
  - It bails quietly if it was cancelled, a run or a start holds the goal, the goal is terminal, or the goal is paused
    and nobody asked for this verification.
  - Otherwise it transitions to `verifying` (unless already there) and sets the mode with it.

  Snapshotting, `Pinned` and `VerifyStarted` follow. The base transitioned after the snapshot, so a pause in between
  was undone (Paused→Verifying).
- **Resume verifies a kept submission** (`control::resume`, `kept_submission`). Kept means the last `RunEnded` is
  `submitted` and no `VerifyFinished` came after it (since review round 1, also no note to the agent and no edit of
  yours after it; otherwise the agent continues with them): the pause landed while the hand-in finished, or during the
  first verification of that hand-in. A pause during a later verification of the same hand-in ("verify again" from
  review, a re-verify from a card) is not covered: a verdict already exists, so resume starts the agent as on base
  (Known limitations). In the covered case resume records what you changed meanwhile (`HumanEdited`, as for any resume) and
  verifies, instead of starting the agent again. This is docs/03 §3.2.1: a pause from `claimed`/`verifying` has the
  continuation `verify{pin}`, and `resume` "若暂停于验证：继续目标 verify 以同一 pin 重新验证". See Known limitations on "the
  same pin".

This also covers F-058 (DEFERRED in FINDINGS: a pause or abandon within the submit grace period gives two
`RunEnded` and a lost submission). The integrator may mark it fixed by WP9, with these two tests as its evidence.

## F-055 — "verify again" races a resume

**Red test** (`lifecycle.rs`): `verify_again_during_a_resume_never_leaves_a_paused_goal_with_a_live_agent`.

1. A `hold` goal asks a question, and you pause it.
2. A held `refs/tower/pin.lock` makes every workspace snapshot wait 10 s, so the steps land in one order every run.
   The resume's two snapshots fail after 10 s each; both are best effort.
3. At 14 s, while the resume is starting the run and the goal is still paused, call `retry_verify`.

Asserts:

- never paused with a live agent; the probe is `human_check`, refused while a run exists;
- the resume succeeded;
- "verify again" was refused;
- the goal is running run 2.

Red on base:

```
---- verify_again_during_a_resume_never_leaves_a_paused_goal_with_a_live_agent stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:514:5:
paused with the agent still running (resume: Ok(()), verify again: Ok(())): [ …
        event: RunStarted { run_no: 2, … }
            message: "Verification could not finish: git -c core.filesRefLockTimeout=10000 update-ref refs/tower/pin 7709b0e… failed: fatal: update_ref failed for ref 'refs/tower/pin': cannot lock ref …",
        event: StateChanged { from: Running, to: Paused, reason: Some(VerifyEnvError), … }
```

On base, the verification's snapshot failed on the lock after the run began. Its error path paused the running goal
(Running→Paused) with the agent still alive: pause, the watchdog and the budget caps did nothing from then on.

Second order (added in `39e084d`): `verify_again_before_a_resume_starts_wins_and_no_agent_starts`.

1. You make the criterion pass while paused.
2. "Verify again" lands at 2 s, before the resume claims its start, while the resume's `human_edits` snapshot waits.
3. The lock goes at 4 s.

Asserts: both calls succeed, the goal reaches review with `run_no == 1`, and no error is recorded.

Red on base:

```
---- verify_again_before_a_resume_starts_wins_and_no_agent_starts stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:560:5:
Err(Store(Conflict("transition RunStarted is not allowed from Verifying")))
```

The resume's start read `verifying` (the verification had taken the goal), spawned an engine anyway, and failed in
`begin`.

**Fix** (`65db42c`, the same mechanism as F-094):

- `retry_verify` is refused while a start of the goal is under way, with the existing "这个目标正在启动" / "This goal is
  already starting".
- `verify::claim` never takes a goal that has a run or a start, nor a paused goal nobody asked it to verify. It
  checks under the store lock, and `begin` takes the store lock too.
- `start_run_inner` returns before any engine work when the goal is no longer Ready, Paused or Running. Before, a
  start that read `verifying` spawned an engine, and `begin` then failed on `RunStarted`; the `?` dropped the engine
  without shutting it down.

## Green runs

HEAD `39e084d`, `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3` (another worktree's tests ran on the machine at the same time):

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --test lifecycle` | 12 passed (61 s) |
| `cargo test -p tower-supervisor --lib` | 191 passed |
| `cargo test -p tower-supervisor --test flow` | 50 passed |
| `cargo test -p tower-supervisor --test identity` | 12 passed |
| `cargo test -p tower-supervisor --test evidence_scope` | 10 passed |
| `cargo test -p tower-supervisor --test adversarial` | 8 passed, 1 ignored (the real-model run, as on base) |
| `cargo test -p tower-supervisor --test demo` | 1 passed (runs a project check: `prepare_workspace`'s other caller) |
| `cargo test -p tower-supervisor --test evidence --test loopback_protocols --test isolation --test perf_verify` | 62 + 1 + 21 passed; `perf_verify` 1 ignored (as on base). Run on HEAD `5da02ef`, after every fix |
| `cargo test -p tower-git` | 41 passed, incl. `prepare_recovery` 6/6 |
| `cargo test -p tower-verify` | 16 + 1 passed |
| `cargo fmt --all --check` | clean |
| `cargo clippy -p tower-supervisor -p tower-git -p tower-verify --all-targets -- -D warnings` | clean |
| `tools/line-limit.sh` | ok (touched files: `run/events.rs` 783, `verify/mod.rs` 762, `run/mod.rs` 709 lines before their tests) |
| `node tools/security-tests.mjs` | "all 118 tests SECURITY.md names exist and CI runs them"; with the four rows below appended to a temporary copy: "all 128 tests …" |

## Measurements

None of the races needed statistics. Every red test is deterministic:

- F-094: the fake engine lingers 3 s after its hand-in, and the pause comes after mode `Settled`.
- F-055: the held ref lock makes each snapshot wait 10 s.
- F-093: the base command blocks until the pause.
- F-032: the leftover directory is built by hand.

The new lifecycle suite takes about 60 s on this machine. The F-055 tests are the longest (about 30 s and 15 s),
because of the lock waits.

## Generated bindings and frontend

No ts-rs type changed (`src/gen` untouched), no event or API type changed, no migration, no frontend or extension file
changed, and no UI string was added. `pnpm --dir apps/desktop check` was not needed.

## SECURITY.md rows to add

Checked by running `tools/security-tests.mjs` against a temporary copy of SECURITY.md with these rows appended
(result under Green runs).

| Property | Test |
|---|---|
| A goal runs only the adapter of the engine it names, exactly as the desk names it: an unknown, uninstalled or differently written engine id runs no adapter (never Claude Code's as a fallback) and the goal pauses for its environment, so the trust tier shown is always the tier that runs | `an_unknown_engine_never_starts_claude_codes_adapter`, `a_known_engine_that_is_not_installed_never_starts_claude_codes_adapter`, `an_engine_named_otherwise_than_its_profile_runs_no_adapter`, `an_installed_engine_still_runs_on_its_own_adapter` |
| "Verify again" and a resume never both proceed: a verification never takes a goal that has a run, is running, or is being started | `verify_again_during_a_resume_never_leaves_a_paused_goal_with_a_live_agent`, `verify_again_before_a_resume_starts_wins_and_no_agent_starts` |
| A workspace holding an agent's work (Tower's refs) is never removed to recover a preparation; anything but a plain directory is never removed | `a_workspace_holding_towers_refs_is_never_cleared`, `only_a_plain_directory_is_ever_cleared` |
| A pause or abandon is never lost on a verification: the cancel holds between commands and while a command starts, and a verification cut short before its outcome records no verdict | `a_cancel_while_no_command_runs_still_holds`, `a_cancel_while_a_command_starts_still_stops_it`, `a_pause_during_a_verification_with_no_machine_criterion_records_no_verdict` |
| A note you write to the agent after it hands in, or a file you change while its hand-in is paused, reaches the agent: resume then starts the agent with them instead of verifying the kept hand-in | `a_note_written_while_a_hand_in_is_paused_reaches_the_agent`, `a_note_written_while_a_hand_in_finishes_reaches_the_agent`, `a_file_you_change_while_a_hand_in_is_paused_is_named_to_the_agent`, `a_note_the_agent_heard_while_it_ran_still_lets_resume_verify_its_hand_in` |

The second, fourth and fifth rows are human-control properties more than security ones; the integrator may keep them
in docs/17 only. (Rows 2, 4 and 5 were revised in review round 1; see that section.)

## CHANGELOG `[Unreleased]` lines

Under `### Fixed`:

- A goal whose workspace preparation was interrupted (Tower quit or crashed while cloning) starts again instead of
  failing for ever with "workspace already exists". Workspaces are now prepared whole or not at all, and a workspace
  holding an agent's work is never removed for this.
- A goal set to an engine that is not installed, that Tower does not know, or that is written differently from its
  name in Settings ("Codex") no longer runs on Claude Code's adapter or on an adapter whose trust tier the desk does
  not show. It pauses with "Could not start the engine" and names what Tower looked for.
- Pausing a goal while its agent is handing in its work no longer shows "Tower internal error" or loses the
  submission. The goal pauses with the submission kept, and continuing it verifies that submission instead of
  starting the agent again, unless you wrote a note to the agent or changed its files while it was paused: then the
  agent continues with them, as before. The same applies to a pause during the first verification of a hand-in, and
  to an agent's "blocked" report, whose card is kept. Abandoning a goal while its agent hands in no longer records
  the run's end twice.
- "Verify again" while a resume is starting the agent is refused ("This goal is already starting"). Before, the two
  could both go ahead and leave the goal paused with its agent still running, where pause and the budget caps had no
  effect.
- Pausing during the first checks of your own code no longer leaves a "could not run on the base" result behind that
  paused the next run.
- Pausing or abandoning a goal stops its verification at once, even between two criteria or while a criterion's
  command starts, and for a goal with no machine criterion. Before, it could finish and report on the paused goal.

## What docs/17 and README must say differently

- **docs/17 §17.3, the step that prepares the workspace**: add that the workspace is built beside its final path
  and moved into place when whole. A directory left at that path without a recorded preparation (Tower quit) is
  removed and prepared again, unless it holds Tower's refs (an agent's work), which is never removed.
- **docs/17, the engine row of the table** (and wherever ACP engines are described): "an engine that is unknown, not
  installed, or written otherwise than its id runs no adapter; the goal pauses with '启动引擎失败' and names what Tower
  looked for. Claude Code's adapter is never a fallback." The tier the desk shows is the tier of the adapter that runs.
- **docs/17, the paragraph on pausing** (step 6, "声称"; and line 67 on quitting):
  - Add that a pause while the agent hands in, or during the first verification of that hand-in, keeps the
    submission, and continuing verifies it, in place of a new run. If you wrote a note to the agent or changed its
    files while paused, continuing starts the agent with them instead, as before. A pause during a later
    verification (after "再次验证") still continues the agent, as before.
  - Add that a pause waits for a hand-in's end that is already under way.
  - Replace the claim that the agent is resumed after a pause in verification, if docs/17 makes it anywhere.
- **docs/17, "再次验证"**: refused while the goal is starting ("这个目标正在启动").
- **docs/17 code map**: `tower-git` `prepare_workspace` / `clear_unrecorded_workspace` (satellite.rs);
  `verify::claim`; `run::EndOwner` / `Flags.ended`.
- **README / README.zh-CN**: no current sentence is wrong. If the features list mentions pause and resume, add to
  both: "pausing while a hand-in is first verified keeps the submission; continuing verifies it (or, if you wrote
  to the agent or edited its files meanwhile, hands them to the agent)."

## ADR text (proposal; the integrator decides whether it is needed)

docs/03 already specifies the resume behaviour (ADR-176, `verify{pin}`), so the resume change needs no ADR. One
mechanism is new and may deserve one:

**ADR-2xx（已记为 ADR-250）一次运行的结束只有一个主人：先到的停止记录结束，后到的等它 — Accepted（后端演进 WP9）**

- **背景**：Agent 交卷后，Tower 关引擎（至多 5 s）、取结束快照、转入 claimed。这段时间里的暂停会以“暂停”再结束一次
  这次运行：两条 RunEnded、交卷的转移被生命周期拒绝、界面报内部错误、提交不被验证（F-094）。拥有结束的一方原来是最后
  写 `stopping` 的人。
- **决定**：
  - 在模式锁下第一个写 `stopping` 的停止（交卷、阻塞上报、暂停、放弃、退出）拥有这次运行的结束：由它记录
    `RunEnded`、改变 Goal 的状态，然后才把运行移出 `runs`。
  - 之后到的停止等结束记录完（`Flags.ended`），自己不再结束这次运行，然后按 Goal 那时的状态行事：claimed 就取消
    待开始的验证并暂停，提交保留；已暂停就保持。
  - 恢复一个“最后一次运行交了卷、此后没有验证结果”的 Goal 时，验证这份提交，而不是重启 Agent（docs/03 §3.2.1，
    ADR-176）。
- **备选**：
  - 后到的暂停覆盖交卷（base 的做法）：交卷丢失，界面报错。
  - 交卷先转移、再关引擎：验证会在一个被暂停接手的 Goal 上开始（WP5 证据里已排除）。
  - 交卷期间拒绝暂停：你按了暂停却没有效果，降低了人的控制。
- **后果**：
  - 交卷与暂停相遇时，暂停最多多等一次引擎关闭（≤ 5 s）加一次快照。
  - 一次运行只有一条 RunEnded。
  - 退出应用时同样等交卷完成。

## Known limitations

- **"The same pin"**: docs/03 says a resume after a pause during verification re-verifies the same pin. Tower's
  verification always snapshots the workspace as it is now, so if you edited files while the goal was paused, the
  resume verifies the agent's work plus yours. Your edits are recorded as `HumanEdited` first, as on any resume.
  Verifying an exact earlier pin needs a checkout of that pin instead of a snapshot (outside this WP).
- **`TOWER_ACP_COMMAND_<ID>` is dead code.** `ShellEnv::from_pairs` filters it out, so `resolve_acp_command` never
  sees it. It was left as is: making it reachable would add a way to run an arbitrary command as an engine's adapter,
  which is a decision for its own WP. The integrator may delete the branch.
- **Pi under a variant id** ("Pi") still runs Pi, while the desk shows `experimental` for it. Pi is not an ACP adapter
  and reads no trust tier, so the tier shown does not change what runs. Not changed.
- **A pause at the very end of a verification**: the verification decided its outcome before the cancel and
  transitions to review a moment before the pause's own transition. That pause then fails with the lifecycle's
  refusal. This was on base too; it is narrower now that a cancel is never dropped.
- **A crash during a stop** (`on_exit` with no stop under way, racing a pause) can still record two `RunEnded`, as on
  base. `on_exit` does not take part in the first-stop rule, because a crash is not a stop.
- **DOM-08**, the rest of it: rebuilding a lost workspace from its pins (mirrored refs, a shadow gitdir) is not part of
  F-032 and is not done here. Only a preparation that never got recorded is recovered.
- **Leftover temp siblings**: a `.<id>.preparing-*` directory left by a killed Tower is removed only when that goal's
  workspace is prepared again. Until then the storage view lists it as an orphan of id `.<id>.preparing-…`, which you
  can reclaim from there.

- **A pause during a later verification** of the same hand-in (review → "verify again" → pause → resume) still
  starts the agent again, as on base. `kept_submission` asks only whether any verdict followed the last hand-in.
  Covering it needs a record of which verification a pause cut short (docs/03's `continuation`), which Tower does
  not store yet.
- **A variant id can still install an adapter**: `ensure_for` (the lockfile-verified install of a bundled adapter)
  runs before `engine_config` refuses an id like "Codex". It can install Tower's own bundled Codex adapter, checked
  against its lockfile; nothing runs, and the start is then refused.
- **docs/03's pending openings and `human_change_verify_failed` are not in Tower.** docs/03 would verify a kept
  hand-in even after a `resume{note}` and carry the note into whichever run starts next (`pendingOpenings`), and it
  routes a failed verification with human changes in its attribution window to `paused(human_change_verify_failed)`
  instead of an automatic rework. Tower has neither, so a resume after a note or an edit starts the agent with them
  (review round 1), as base did, rather than verifying the hand-in. The same gap, already on base: edits you make in
  review followed by "verify again" still go to an automatic rework when it fails, and a note you steer during an
  ordinary verification (no pause) is not carried by that verification's automatic rework.
- **A verification's very last step**: the cancel is checked just before every outcome, then the outcome is applied
  (a few store steps). A pause in that window is refused by the lifecycle, as in the limitation above.

## Deferred

- The ideal "engine not installed" string (above) needs the i18n budget.
- Removing the dead `TOWER_ACP_COMMAND_*` override, or deciding to support it.
- Verifying the exact pin on resume (see Known limitations).

## For the integrator

- FINDINGS: set F-032, F-034, F-055, F-093 and F-094 to fixed (WP9), with the commits above. Consider F-058 fixed by
  `65db42c` (its two tests are the F-094 ones). Add WP9-impl-1 (dropped cancel) as a new finding fixed by `5efbd55`.
- SECURITY.md: the four rows above.
- CHANGELOG, docs/17 and README: as above. Optionally the ADR.
- Behaviour change to call out in review: resuming a goal paused while it handed in, or during the first
  verification of that hand-in, now verifies instead of resuming the agent (unless you wrote to the agent or changed
  its files meanwhile; review round 1). This follows docs/03, but base did otherwise. No existing test encoded the
  old behaviour: `flow`, `identity`, `evidence_scope`, `adversarial` (its non-model tests) and the unit tests pass
  unchanged, and no existing test was edited. The `run/asks.rs` unit tests call `settle_on`, whose return type is now
  `Result<bool>`; they compile and pass unchanged.
- `Flags` gained a private field (`ended`); `Run` and its test constructors are unchanged.
- WP5's open issue ("A flake found while running": a cut-short preflight recording "could not run") is F-093 and is
  fixed here. WP5's known limitation on `finish_submitted` is F-094 and is fixed here.
- `tests/lifecycle.rs` adds about 60 s to `cargo test -p tower-supervisor`.

## Review round 1

An independent review of `9dd1105` returned "fail" on one major issue and six minor ones, plus a list of tests that
would not fail without their fix. Each item was checked against the code; all were valid except the two control tests
in that list, which are controls by design.

Commits of this round:

| Commit | Subject |
|---|---|
| `2603bdf` | test: red tests for WP9 review round 1 (notes, edits, cut-short verdicts, cancel race) |
| `8599acf` | fix: a note or an edit made while a hand-in is paused reaches the agent |
| `f5a48d9` | fix: a verification cut short by a pause records no verdict, bench or not |
| `0b267a8` | fix: a cancel that lands while a verification command starts stops it |
| `1674adb`, `3d6a535` | docs: this section and the revised rows |
| `e55f6fa` | test: a note written while a hand-in finishes reaches the agent (red) |
| `2a1ca6c` | fix: a note sent while a hand-in's engine closes still reaches the agent |

**How red was checked this round.** The regressions of this round are against the WP's own pre-review head, so
their red is shown on `9dd1105`'s sources with the tests of `2603bdf` (`git checkout 9dd1105 --
crates/tower-supervisor/src crates/tower-verify/src`, then the tests). The new tests were also run on base `058de75`'s
sources (same procedure as "How red was checked"); results are under each item.

### 1. (major) A note written while a hand-in was paused never reached the agent — valid, fixed in `8599acf`

Checked: `resume` took the kept-submission path before reading notes; `prompts::rework` (the automatic rework after
a failed verification) carries neither notes nor edits; `human_notes_since_last_run` reads from the last
`run_started`, so the rework run's own start puts the note out of reach for good. On base the resume started the
agent with "While paused, the human wrote: …".

Of the two suggested fixes, (b) (notes in the rework prompt) is incomplete: a passing verification goes to review
and no run ever carries the note. Fix (a), refined: `kept_submission` also requires that no `Steered` and no
`HumanEdited` event came after the agent's hand-in, and `resume` records your edits before deciding. The anchor
is the hand-in's `Submitted` event, not its `RunEnded` (`2a1ca6c`). A note steered after the agent submitted, while
Tower was still closing its engine, is recorded before `RunEnded` and was sent to an engine on its way out; with
`8599acf`'s `RunEnded` anchor it was lost the same way. Red test
`a_note_written_while_a_hand_in_finishes_reaches_the_agent` (steer once `Settled`, then pause and resume), on
`8599acf`:

```
panicked at crates/tower-supervisor/tests/lifecycle.rs:630:5:
the note never reached the agent; run 2 began with:
Tower verified your submission in a clean checkout and it did not pass (rework 1/3).
```

Green on `2a1ca6c`. A note or
an edit since the hand-in therefore sends the resume to the agent with them, exactly as base did. Gating on
`human_notes_since_last_run` instead would have been wrong: it includes notes steered live during the run, so any
steer before a hand-in would have undone F-094's resume.

Red test `a_note_written_while_a_hand_in_is_paused_reaches_the_agent` (the reviewer's probe, `submit_linger`,
criterion `test -f never.txt`, pause after `Settled`, steer, resume), on `9dd1105`:

```
panicked at crates/tower-supervisor/tests/lifecycle.rs:615:5:
the note never reached the agent; run 2 began with:
Tower verified your submission in a clean checkout and it did not pass (rework 1/3).

### C1 done.txt 存在 — `test -f never.txt` exited 1
```

Control `a_note_the_agent_heard_while_it_ran_still_lets_resume_verify_its_hand_in` (`ask`: steer while the agent
waits on its question, answer, pause during the hand-in's verification, resume): reaches review with `run_no == 1`.
Passes on `9dd1105` and on the fix; fails on base (`(Running, 2)`, base restarted the agent).

On base the note test passes (base restarted the agent with the note), as the reviewer found.

### 2. (minor) Edits made while a hand-in was paused were verified and reworked without telling the agent — valid, fixed in `8599acf`

Same root cause; `human_edits` was called and its list dropped. Now its `HumanEdited` record takes the resume to the
agent, whose prompt lists the files ("While paused, the human edited these files …").

Red test `a_file_you_change_while_a_hand_in_is_paused_is_named_to_the_agent` (as above, writing `yours.txt` in the
workspace while paused), on `9dd1105`:

```
panicked at crates/tower-supervisor/tests/lifecycle.rs:634:5:
the agent was not told about your edit; run 2 began with:
Tower verified your submission in a clean checkout and it did not pass (rework 1/3).
```

On base it fails earlier, on F-094 itself (`resume`: "Only a paused goal can be resumed").

docs/03's own answer (verify, and on failure `paused(human_change_verify_failed)` rather than a rework) needs a pause
reason, a card and strings Tower does not have; recorded under Known limitations, not built.

### 3. (minor) A cancelled verification could still apply an outcome; `claim` ignored a start on a non-paused goal — valid, fixed in `f5a48d9`

(1) Confirmed by a test. A verification with no machine criterion never reaches the bench, where the only cancel check
was. Cut short by a pause, it recorded `Pinned`, `VerifyStarted` and a passing `VerifyFinished` on the paused goal; the
`VerifyPassed` transition was refused and the error swallowed (cancelled). Resume then saw a verdict and started the
agent again. The same path with a high sentinel, and the full-disk path, call `to_paused`, whose non-`verifying`
branch pauses a goal a resume moved to running without stopping its agent. Fix: `verify` looks at the cancel right
after its snapshot (before `Pinned`) and again before any outcome.

Red test `a_pause_during_a_verification_with_no_machine_criterion_records_no_verdict` (`submit_linger`, one human
criterion; a held `refs/tower/pin.lock` holds the verification's snapshot; pause once `verifying`; drop the lock; wait
for the snapshot to land; resume), on `9dd1105`:

```
panicked at crates/tower-supervisor/tests/lifecycle.rs:751:5:
  left: (Running, 2)
 right: (InReview, 1)
trace: … StateChanged { from: Verifying, to: Paused, reason: Some(Human) }, Pinned { … },
       VerifyStarted { … }, VerifyFinished { passed: true, … }, StateChanged { from: Paused, to: Running },
       RunStarted { run_no: 2, … }
```

On base it fails too, differently: base moved to `verifying` only after the snapshot, so the goal stayed `claimed`,
the snapshot failed on the lock and the goal paused with "Verification could not finish".

(2) By reading; no red test. `retry_verify`'s own check and the claim of the verification it spawns are a few
microseconds apart, and nothing can be held between them. A request for changes moves the goal to `running` before
its start claims its slot. A "verify again" that read `in_review` just before that could claim during the start: it
was refused by the lifecycle ("VerifyStarted is not allowed from Running"), recorded "Verification could not finish",
and paused the goal. `claim` now leaves alone a goal that is `running`, or being started in any state except
`claimed`. The exception matters: `claimed` is the hand-in of the run whose start may still be winding up (its
`Starting` guard lives until `launch` returns, and a fast agent can hand in before that). Bailing there would drop
the hand-in and leave the goal claimed for ever.

Wording: the CHANGELOG line and SECURITY row 2 no longer say "a goal can never be paused with its agent running".
They now name the race that was fixed.

### 4. (minor) A cancel between `run`'s first look and its subscription was not heard — valid, fixed in `0b267a8`

Confirmed: `run` checked `is_cancelled`, spawned the command, then subscribed and waited on `changed()`. A cancel
stored in between is the receiver's current value, which `changed()` never reports, so the command ran to its
timeout. `run` now subscribes before its first look and waits with `wait_for(|c| *c)`, which sees the current value.

Red test `crates/tower-verify/tests/cancel.rs::a_cancel_while_a_command_starts_still_stops_it`. It is statistical: 80
cancels from another thread at 0, 50, …, 3950 µs into `run`, each against `sleep 30` with a 2 s timeout, and every
one must end `Cancelled`. Counts of whole test runs:

| Sources | Passed | Failed |
|---|---|---|
| `9dd1105` (before) | 0 | 20 |
| `0b267a8` (fix) | 20 | 0 |
| base `058de75` (`crates/tower-verify/src` checked out from base) | 0 | 20 |

```
panicked at crates/tower-verify/tests/cancel.rs:42:9:
assertion `left == right` failed: a cancel 0ns into the start was not heard
  left: TimedOut
 right: Cancelled
```

SECURITY row 4 now names only tests that isolate the property:

- `a_cancel_while_no_command_runs_still_holds`;
- `a_cancel_while_a_command_starts_still_stops_it`;
- `a_pause_during_a_verification_with_no_machine_criterion_records_no_verdict`.

It no longer names the F-094 test.

### 5. (minor) The F-055 test asked "verify again" at a fixed 14 s — valid, fixed in `2603bdf`

The fake engine now appends a line to `$HOME/fake_pi_starts` at each start, when that file exists. Tests opt in, so no
other test and no real home is touched. The test asserts one start after run 1, waits for the second (the resume's
engine, spawned just before its start pin waits 10 s on the lock; `wait_until`, so it panics after 60 s rather than
hanging), then asks one second later. On the fix the call is
refused wherever it lands in the window. On base the red still shows:

```
---- verify_again_during_a_resume_never_leaves_a_paused_goal_with_a_live_agent stdout ----
panicked at crates/tower-supervisor/tests/lifecycle.rs:523:5:
paused with the agent still running (resume: Ok(()), verify again: Ok(())): [ …
```

The "F-055 test margin" limitation is removed.

### 6. (minor) English-only error texts from `prepare_workspace` — valid as a record, no code change

Two new `GitError::Invalid` texts can reach the pause card through "准备工作区失败：{e}" / "Could not prepare the
workspace: {e}" (`crates/tower-git/src/satellite.rs`):

- "not a workspace path: {path}";
- "could not move the workspace into place at {path}: {error}".

Both follow the existing untranslated `GitError` texts ("workspace already exists: …"). Translating them means new
UI strings, which this WP may not add. They are listed for the integrator.

### 7. (minor) Claims without a test — valid, tests added in `2603bdf`

| Test | Claim it covers | Base `058de75` | `9dd1105` | Fix |
|---|---|---|---|---|
| `an_abandon_while_a_hand_in_finishes_records_one_end` | F-058, abandon: one `RunEnded`, no error, no verdict | fails: `[(1, "abandoned"), (1, "submitted")]` | passes | passes |
| `an_abandon_while_a_blocked_report_finishes_records_one_end` | the same after a "blocked" report | fails: `[(1, "blocked"), (1, "abandoned")]` | passes | passes |
| `a_pause_during_a_hand_ins_first_verification_keeps_it_and_resume_verifies_it` | a pause during the first verification keeps the hand-in, and resume verifies it | fails: `(Running, 2)` | passes | passes |

These cover what the `9dd1105` fixes did; they are not reds for this round. F-058 can be marked fixed with them.

### The list of tests that would not fail without their fix

- `a_recorded_workspace_keeps_the_agents_work_across_a_pause` and `an_installed_engine_still_runs_on_its_own_adapter`:
  rejected, no change. They are the honest-use controls the method asks for, and were labelled as controls.
- `prepare_recovery.rs::a_prepared_workspace_names_its_own_path_and_leaves_nothing_beside_it` and
  `::a_failed_preparation_leaves_neither_the_workspace_nor_its_build`: correct. They were never given as reds; the F-032
  section now says they are supporting tests, and that these two would pass against base's behaviour.
- SECURITY row 4 naming the F-094 test: corrected (item 4).

### Green, after this round

HEAD `0b267a8`, `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`, machine load average 35–53 (six other worktrees building):

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --test lifecycle` | 19 passed (100 s); on `2a1ca6c`, 20 passed (80 s) |
| `cargo test -p tower-supervisor --test flow` | 50 passed |
| `cargo test -p tower-supervisor --test identity` | 12 passed |
| `cargo test -p tower-supervisor --test evidence_scope` | 10 passed |
| `cargo test -p tower-supervisor --test adversarial` | 8 passed, 1 ignored (the real-model run, as on base) |
| `cargo test -p tower-supervisor --test demo` | 1 passed |
| `cargo test -p tower-supervisor --test evidence` | 62 passed |
| `cargo test -p tower-supervisor --test loopback_protocols` | 1 passed |
| `cargo test -p tower-supervisor --test isolation` | 21 passed |
| `cargo test -p tower-supervisor --lib` | 191 passed |
| `cargo test -p tower-verify` | 16 + 2 passed. A first run under load failed the two timing tests in `redact.rs` (2.7 s and 3.6 s against a 2 s bound; F-027 class). `redact.rs` is unchanged since base. Rerun alone, both pass (0.70 s, 0.76 s), and `a_url_full_of_ats_is_read_in_one_pass` passes on base sources too (0.78 s). The full suite then passed. |
| `a_cancel_while_a_command_starts_still_stops_it`, 20 runs | 20 passed (before the fix: 0 of 20) |
| `cargo fmt --all --check` | clean |
| `cargo clippy -p tower-verify -p tower-supervisor --all-targets -- -D warnings` | clean |
| `tools/line-limit.sh` | ok |
| `node tools/security-tests.mjs` | "all 118 tests SECURITY.md names exist and CI runs them"; with the five revised rows appended to a temporary copy: "all 133 tests …" |

On `2a1ca6c` (after the late-note fix in `control.rs`): `--lib` 191 passed, `flow` 50 passed, `identity` 12 passed,
`lifecycle` 20 passed; clippy on `tower-supervisor` clean; `tools/line-limit.sh` ok.

`tower-git` was not touched this round and was not rerun.

### For the integrator (this round)

- **SECURITY.md rows**: use the five rows in "SECURITY.md rows to add" as now written. Rows 2 and 4 are narrowed and
  row 5 is new.
- **CHANGELOG**: use the revised lines above. Changed: the hand-in line (a note or edit sends the resume to the
  agent; the abandon), the "verify again" line (it no longer claims a goal can never be paused with its agent
  running), and the verification-cancel line.
- **docs/17 and README**: the pause bullets above now carry the note-or-edit exception.
- **Behaviour change to call out**: resuming a goal whose hand-in a pause kept verifies the hand-in only when you
  neither wrote to the agent nor changed its files while it was paused. Otherwise the agent continues with them, as
  on base.
- **F-058**: can be marked fixed by `65db42c`. Pause evidence: the two F-094 tests. Abandon evidence:
  `an_abandon_while_a_hand_in_finishes_records_one_end` and `an_abandon_while_a_blocked_report_finishes_records_one_end`.
- **Strings**: two English-only texts can reach the pause card (item 6). They are not translated and nothing new was
  added to the locales.
- **Test fixture**: `fake_pi.py` gained an opt-in start marker (`$HOME/fake_pi_starts`). Nothing else in it changed.
- **Test time**: `tests/lifecycle.rs` now has 20 tests, about 80–100 s under load.

## Review round 2

This record was copied on 2026-11-28 from the review's output file (`batch2-result.json`, kept outside the
repository), after the final review's first round found no record of this review in the repository (FR-05 in
`../FINAL_REVIEW.md`). The reviewer's full text, with the commits of the fix stage it followed, is in
`batch2-review2.json`, entry `WP9`. What follows summarises it; where a line says what happened later, that comes
from the repository at `2acbf06`, not from the review.

**Verdict:** pass, with five minor issues and nothing under "findings not actually fixed".

**What it reviewed.** The review output keeps the stages in order (review, fix, review2, fix2, red). Round 2 ran
after the fix stage, whose last commit, `1000daa` (this file only), is the branch head that `5d87a5a` merged (its
second parent). `fix2` is empty, so nothing was committed on the branch after round 2. The review has `2a1ca6c`, the
last code commit, in front of it: it swaps `control.rs` back to `8599acf`'s version to show the late-note test red.
It quotes line 529 of this file ("the four rows above"), which reads so from `3d6a535` on. That it also had
`1000daa` in front of it rests on the order of the stages alone.

**Round-1 fixes it checked again.** Red runs used a `git archive 9dd1105` scratch copy with HEAD's `lifecycle.rs`,
`fake_pi.py` and `cancel.rs`: `a_cancel_while_a_command_starts_still_stops_it` (round 1's issue 4, `0b267a8`),
`a_note_written_while_a_hand_in_is_paused_reaches_the_agent` (issue 1), `a_file_you_change_while_a_hand_in_is_paused_is_named_to_the_agent`
(issue 2, both `8599acf`) and `a_pause_during_a_verification_with_no_machine_criterion_records_no_verdict` (issue 3,
`f5a48d9`) failed there; the control `a_note_the_agent_heard_while_it_ran_still_lets_resume_verify_its_hand_in`
passed. With `control.rs` at `8599acf`, `a_note_written_while_a_hand_in_finishes_reaches_the_agent` failed at
`lifecycle.rs:630` (`2a1ca6c`). At HEAD: lifecycle 20/20 (it holds round 1's tests for issues 5 and 7), flow 50,
`--lib` 191, identity 12, evidence_scope 10, tower-git `prepare_recovery` 6, tower-verify 16 + 2, clippy and fmt
clean, `tools/line-limit.sh` and `tools/security-tests.mjs` (118) OK. By reading: every `spawn_asked` caller, and on
base `VerifyStarted` is illegal from Running, so `claim()`'s new refusal drops nothing base could do; every canceller
moves the goal out of Verifying or verifies it again, so the new early returns strand no goal. This covers round 1's
issues 1–5 and 7, which were on WP9's fixes for F-055, F-094 and F-105 and on the tests for F-055 and F-058.

**Issues, and what happened to them**

1. By reading, not run: proposed SECURITY row 5 (a note after the hand-in, or a file changed while it is paused,
   reaches the agent) does not hold in three cases. When the hand-in's end-pin snapshot failed, `human_edits` finds
   no pin from after the run and returns no edits, so `kept_submission` keeps the hand-in and the resume verifies
   your edits with the agent's work (reachable: the no-machine-criterion test fails the end pin with a held
   `pin.lock`); the `VerifyEnvError` branch of resume returns before notes are read; and "verify again" from the
   paused card after a note goes to rework without it. The last two were so on base. Not fixed and not registered in
   FINDINGS.md: at `2acbf06` `human_edits` and `kept_submission` (`control.rs`) read a missing end pin as no edits,
   and SECURITY.md's row for these tests states the property without the exceptions. This record does not change
   SECURITY.md.
2. By reading, not run: no test isolates the new guards. Nothing reaches `claim()` with `starting` held (its
   `started` clause, `f5a48d9`, and `65db42c`'s paused-and-starting refusal), and removing either of the two new
   cancel checks in `verify/mod.rs` alone keeps the no-machine-criterion test green. Not followed up: at `2acbf06`
   that test still asserts nothing about `Pinned` or `VerifyStarted`.
3. `a_note_written_while_a_hand_in_finishes_reaches_the_agent` tells `2a1ca6c` from `8599acf` only when the steer
   lands between `Submitted` and `RunEnded`, and it does not assert that it did. It reproduced red on `8599acf` in
   the review. Not changed (`lifecycle.rs` 618–631 at `2acbf06`).
4. Lines 482–485 ("The same pin": a resume after edits verifies the agent's work plus yours) and 529 ("the four rows
   above") of this file are stale after `8599acf` and round 1's five rows. Left as written.
5. Carried from round 1: two English-only `GitError` texts can reach the pause card. Registered as F-111 (DEFERRED).

**Findings not actually fixed:** none.

**Tests that would not fail without the fix:** all by reading, not run. `claim()`'s `started` clause and `65db42c`'s
refusal (no test reaches them; `retry_verify` refuses first); each of the two new cancel checks taken alone (the
no-machine-criterion test returns at the first and never reaches the second); and the late-note test, which depends
on timing as in issue 3.

**Weakened tests:** none.
