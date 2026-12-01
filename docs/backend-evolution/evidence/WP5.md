# WP5 — Goal identity survives retries, session loss, engine switches and crashes

Branch `wp/5-brief`, base `41f6658`. Findings F-028, F-029, F-030. Design: ADR-243.

## Commits

| Commit | Subject |
|---|---|
| `d3d138d` | test: goal identity across retries, session loss, engine switches and crashes |
| `f104a9c` | refactor: move the engine's start configuration out of run/mod.rs |
| `888553c` | fix: a run's end pins what it left, so its edits are never the human's (F-030) |
| `a6d2145` | fix: the ACP bridge never writes over a session file it could not load (F-029, bridge side) |
| `308b953` | fix: brief the agent whenever its session does not know the current goal (F-028, F-029 supervisor side) |

The refactor only moves `agent_contract` and `engine_config` from `run/mod.rs` to `run/config.rs`, so `mod.rs`
stays under the 800-line limit. It changes no behaviour.

## How red was checked

The new tests use only public APIs and the test fixtures, so they compile against the base sources. Checker
procedure (run at authoring time, then again with the final tests):

```sh
cd tower-wp5
git checkout 41f6658 -- apps/desktop/src/gen/EventKind.ts crates/tower-core/src/event.rs \
  crates/tower-store/src/events.rs crates/tower-supervisor/src/control.rs crates/tower-supervisor/src/prompts.rs \
  crates/tower-supervisor/src/recovery.rs crates/tower-supervisor/src/run/asks.rs \
  crates/tower-supervisor/src/run/events.rs crates/tower-supervisor/src/run/mod.rs extensions/tower-goal/acp.ts
export CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3
cargo test -p tower-supervisor --test identity
(cd extensions/tower-goal && node --test --test-name-pattern "ACP bridge" policy.test.ts)
git checkout HEAD -- <same files>
```

With the base `run/mod.rs`, the new `run/config.rs` and `run/session.rs` are not declared, so they are not compiled.
The test fixtures (`fake_pi.py`, `fake_acp.py`) stay new. With base sources and the new fixtures, `--test flow`
passes 50/50, so the fixture changes do not change any existing scenario.

Result on base: `identity` 2 passed, 6 failed; node `ACP bridge` tests 5 passed, 2 failed. The two identity tests
that pass on base are guards by design (`a_resumed_session_is_not_briefed_again`, `an_edit_made_while_paused_is_the_humans`).

## F-028 — the goal brief reaches the agent only in run 1's scheduler message

**Red tests** (`crates/tower-supervisor/tests/identity.rs`):

- `a_retried_first_start_brings_the_goal_brief`: the first start fails (`pi_path` does not exist), the goal is
  restored and "Retry" is answered. The next run's first prompt must carry the brief.
- `an_amended_contract_reaches_the_resumed_session`: run 1 is paused, the contract is amended (new intent, new
  criterion C2), and the goal is resumed. The resumed prompt must say "amended to v<n>", carry the new intent and
  carry C2.
- `a_lost_session_is_briefed_again`: run 1 is paused, its session file is deleted, and the goal is resumed. The
  prompt must carry the brief.
- Guard `a_resumed_session_is_not_briefed_again`: a resumed session on an unchanged contract gets only the resume
  message, with no repeated brief.

`a_lost_session_is_briefed_again` also asserts that the delivered brief carries a recorded fact, the
"## Where the goal stands (recorded by Tower)" section with "- Last stop: paused (". That assertion was added after
the red check (commit after `110528f`) and passes on HEAD. Passed and failed criteria in the brief are covered only
by the unit test `prompts::tests::a_later_brief_names_the_amendment_and_the_recorded_facts`, not end to end.

**Red output (base):**

```
thread 'a_retried_first_start_brings_the_goal_brief' panicked at crates/tower-supervisor/tests/identity.rs:204:5:
The goal was paused (Could not prepare the workspace or start the engine) and the human resumed it. Continue from where you stopped.
thread 'an_amended_contract_reaches_the_resumed_session' panicked at crates/tower-supervisor/tests/identity.rs:228:5:
The goal was paused (You paused it) and the human resumed it. Continue from where you stopped.
thread 'a_lost_session_is_briefed_again' panicked at crates/tower-supervisor/tests/identity.rs:261:5:
The goal was paused (You paused it) and the human resumed it. Continue from where you stopped.
```

(The assertion message is the whole prompt the agent got: no goal, intent or criteria.)

**Fix:**

- `prompts::brief(title, contract, facts)` is a pure function. Its inputs are the contract the agent may see and
  `BriefFacts`, which Tower builds only from its own records:
  - the version the contract was amended from;
  - visible criteria that passed or failed Tower's verification on the current pin (not stale);
  - the pause the goal is leaving.

  It never uses the agent's claims. Run 1's first prompt has the same bytes as before (`a_first_brief_is_the_first_prompt`).
- `run/session.rs::opening` decides at launch, after the engine reports its session, whether the first message
  carries the brief. It carries it when:
  - `run_no == 0`;
  - the engine did not resume the session it was asked to;
  - the last delivered brief was for a different contract version.

  After an amendment the brief opens with "The contract was amended to v<n> (it was v<m>)". A new session also gets
  the contract's images again.
- Delivery is recorded as a fact: `EventKind::Injected` gains an optional `brief: Option<u32>`, the contract version
  it briefed. `Store::last_brief` reads the newest one, so no projection column or migration is needed.
  (Changed in the review round: a brief now counts only once the engine accepted it, recorded as
  `RunEnded.brief`, and only for the session that took it. See "Review round".)
- `resume()` with `run_no == 0` (a goal that never ran) sends `prompts::first_run(notes)` instead of "continue
  where you stopped". The scheduler's first-run message is no longer the only carrier of the contract.

## F-029 — the session handle is goal-level and engine-agnostic

**Red tests:**

- `crates/tower-supervisor/tests/identity.rs`
  - `switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one`: run 1 on fake Pi, pause, switch the
    goal's engine to the ACP bridge (`fake_acp.py`), resume. Pi's session file must be unchanged, and the new
    session must be another file and get the brief. It returns early if `node` is missing; CI has node.
- `extensions/tower-goal/policy.test.ts`
  - `ACP bridge never writes over a session file that is not its own (Pi's transcript)`: the bridge is started with
    `--session` pointing at a Pi JSONL transcript, once with an agent without `loadSession` and once with an agent
    whose load succeeds.
  - `ACP bridge never writes over a saved session the agent could not load`: once without `loadSession`, once with
    a load that fails.
  - Guard `ACP bridge resumes a saved session it can load, in the same file`.

**Red output (base):**

```
thread 'switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one' panicked at crates/tower-supervisor/tests/identity.rs:294:5:
assertion `left == right` failed: Pi's session file is unchanged
  left: "{\"sessionId\":\"fake-session\",\"engine\":\"claude-code\",\"trustLevel\":\"full_s2\"}"
 right: "{\"type\": \"session\", \"id\": \"s-1795766321273-6979.jsonl\"}\n{\"type\": \"message\", \"role\": \"user\", \"text\": \"# Goal: ...

✖ ACP bridge never writes over a session file that is not its own (Pi's transcript)
  AssertionError [ERR_ASSERTION]: the transcript is untouched (load=)
    actual: '{"sessionId":"fake-session","engine":"claude-code","trustLevel":"full_s2"}',
    expected: '{"type":"session","id":"pi-1"}\n{"type":"message","role":"user","text":"# Goal: x"}\n...'
✖ ACP bridge never writes over a saved session the agent could not load
  AssertionError [ERR_ASSERTION]: the saved session is untouched (load=)
    actual: '{"sessionId":"fake-session","engine":"claude-code","trustLevel":"full_s2"}',
    expected: '{"sessionId":"gone","engine":"claude-code","trustLevel":"full_s2"}'
```

**Fix:**

- **Supervisor:**
  - `EventKind::SessionAttached` gains an optional `engine: Option<String>`.
  - `run/session.rs::resumable` passes `--session` only when the goal's latest handle was recorded by the engine
    this run starts (`engine_of(goal)`) and the file still exists.
  - `attach` records the session the engine reports, with its engine, whenever the path or the engine differs.
  - "Resumed" means the engine reported the very file it was asked to resume. Anything else is a new session,
    which `opening` briefs.
- **Bridge** (`extensions/tower-goal/acp.ts`):
  - A `--session` file is reused only when the agent advertises `loadSession` and the file parses as this bridge's
    own record for this engine (a JSON object with a non-empty `sessionId` and a matching `engine`).
  - Otherwise, or when `session/load` fails, the bridge starts a new session in a new file
    `acp-<engine>-<ms>[-n].json` that never names an existing file, and writes it with `wx`.
  - `get_state` starts the session first, so the supervisor learns the real file before the first prompt.
- **Fixtures:**
  - `fake_acp.py` gets `FAKE_ACP_LOAD` (`ok` / `fail`).
  - `fake_pi.py` keeps a real session file (honours `--session`, else creates one) and appends each prompt to it.

## F-030 — crash and forced-quit recovery record the agent's edits as HumanEdited

**Red tests** (`crates/tower-supervisor/tests/identity.rs`):

- `an_engine_crash_in_a_rework_run_is_not_recorded_as_human_edits`:
  - run 1 submits without the file; verification fails and hands the goal back as rework;
  - run 2 writes `agent_only.txt`, then the engine crashes (`os._exit(3)`);
  - the test writes `human.txt` and resumes.
  - Expected: `HumanEdited` must be exactly `["human.txt"]`, and the prompt must not name `agent_only.txt`.
- `a_forced_quit_in_a_rework_run_does_not_record_the_agents_edits_as_the_humans`:
  - same path, but run 2 writes `agent_only.txt` and holds on a dialog;
  - supervisor #1 runs on its own runtime and is dropped (kill_on_drop kills the engine), which simulates a forced
    quit;
  - supervisor #2 starts on the same data root; recovery pauses the goal and resumes it (AppQuit).
  - Expected: no `HumanEdited` names `agent_only.txt`.
- Guard `an_edit_made_while_paused_is_the_humans`: a file the human writes while the goal is paused is still
  recorded as HumanEdited and named in the resume prompt.

**Red output (base):**

```
thread 'an_engine_crash_in_a_rework_run_is_not_recorded_as_human_edits' panicked at crates/tower-supervisor/tests/identity.rs:320:5:
the agent's file recorded as the human's: ["agent_only.txt", "human.txt"]
thread 'a_forced_quit_in_a_rework_run_does_not_record_the_agents_edits_as_the_humans' panicked at crates/tower-supervisor/tests/identity.rs:378:9:
the agent's file recorded as the human's: ["agent_only.txt"]
```

**Fix:**

- `control::end_run(goal, run_no, outcome)` takes a snapshot, appends `Pinned` if the pin moved, then appends
  `RunEnded` with the new optional `end_pin: Option<String>`. Every run end goes through it:
  - `stop_engine` (pause, abandon, stop);
  - `finish_blocked`;
  - `on_exit` ("crashed");
  - recovery of a goal left Running ("interrupted").

  `finish_submitted` keeps `end_pin: None`, because verification pins the submission first. (Changed in the
  review round: a submitted run's end carries its end pin too. See "Review round".)
- `human_edits` compares only against a pin taken when Tower knew the run had stopped. `pinned_since_the_run_stopped`
  is true when there is no `RunEnded`, when the last `RunEnded` carries `end_pin`, or when a `Pinned` came after it.
  Otherwise no HumanEdited is recorded. The check fails closed: the agent's edits are never the human's.
  (Review round: renamed `pin_since_the_run_stopped`, which returns that pin: a `Pinned` after the last
  `RunEnded`, else its `end_pin`.)
- `pause()` no longer repins on its own before stopping the engine; `stop_engine` pins at the run's end.
  `finish_blocked`'s separate repin, whose error was dropped, is replaced by `end_run`. `end_run` logs a failed
  snapshot and records no end pin.

## Green runs (HEAD `308b953`, `CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3`)

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --test identity` | ok, 8 passed |
| `node --test extensions/tower-goal/policy.test.ts extensions/tower-goal/sandboxfs.test.ts` | 37 pass, 0 fail |
| `cargo test -p tower-supervisor --test flow` | ok, 50 passed |
| `cargo test -p tower-supervisor --lib` | ok, 162 passed (includes `prompts::tests::a_first_brief_is_the_first_prompt`, `a_later_brief_names_the_amendment_and_the_recorded_facts`) |
| `cargo test -p tower-supervisor --test evidence` / `--test demo` / `--test isolation` | ok, 12 / 1 / 10 passed |
| `cargo test -p tower-store` | ok, 35 + 2 + 2 passed (includes `the_last_brief_is_the_newest_injected_brief`, renamed in the review round to `the_last_brief_is_the_newest_one_a_run_took`) |
| `cargo test -p tower-core` | ok, 139 + 4 passed (includes `a_runs_end_pin_is_optional_both_ways`, `a_sessions_engine_and_a_briefs_version_are_optional_both_ways`) |
| `cargo check --workspace --all-targets` | ok (no other crate or the Tauri app builds the changed variants) |
| `cargo fmt --all --check` | ok |
| `cargo clippy -p tower-supervisor -p tower-core -p tower-store --all-targets -- -D warnings` | clean |
| `tools/line-limit.sh` | ok (run/mod.rs 658, control.rs 381, prompts.rs 460, run/events.rs 722, run/config.rs 134, run/session.rs 100) |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| `pnpm --dir apps/desktop check` | ok |
| `pnpm --dir apps/desktop build && tools/bundle-budget.sh && tools/doc-numbers.sh` | ok; all interface JS 163665 bytes (unchanged, 175 left) |

Not run:
- `real_pi`, which needs a real Pi engine and model.
- `adversarial` and `perf_verify`, which are `#[ignore]` and run by hand against a real model or a large repository.

They compile under `clippy --all-targets`.

## Generated bindings and frontend

`apps/desktop/src/gen/EventKind.ts` was regenerated by `cargo test`. The change is type-only:

- `SessionAttached` gains `engine?: string`;
- `RunEnded` gains `end_pin?: string`;
- `Injected` gains `brief?: number`.

No other frontend file changed. No user-visible strings were added; the JS bundle is byte-identical in size.

## Persistence and compatibility (PST-12)

- No new event kind and no migration. The four new fields (`SessionAttached.engine`, `RunEnded.end_pin`,
  `RunEnded.brief` from the review round, `Injected.brief`) are optional, skipped when absent and default to
  `None`, so older binaries ignore them and older events read as `None`. Both directions are tested.
- The session's engine and the last brief are derived from events (`last_event("session_attached")`,
  `Store::last_brief`); no projection column was added.

## SECURITY.md rows to add

Checked by running a copy of `tools/security-tests.mjs` against a temporary copy of SECURITY.md with exactly the three
rows below appended (extracted from this file). Review round, final rows: the check printed "security tests: all
136 tests SECURITY.md names exist and CI runs them" (118 existing plus 18 new entries: 15 test names and the three
`tests/identity.rs` file references).

| Property | Test |
|---|---|
| A run's edits are never recorded as yours: every run's end (submitted, blocked, crashed, stopped, or found interrupted at the next start) records the snapshot of what it left, and HumanEdited counts only changes since a pin taken once Tower knew the run had stopped | flow (`tests/identity.rs`) `an_engine_crash_in_a_rework_run_is_not_recorded_as_human_edits`, `a_forced_quit_in_a_rework_run_does_not_record_the_agents_edits_as_the_humans`, `an_edit_made_while_paused_is_the_humans`, `an_edit_while_a_submission_waits_for_verification_is_the_humans` |
| One engine's session is never handed to another, and the ACP bridge never writes over a session file it could not load | flow (`tests/identity.rs`) `switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one`, `switching_from_an_acp_engine_to_pi_leaves_the_bridges_session_alone`; extension `ACP bridge never writes over a session file that is not its own (Pi's transcript)`, `ACP bridge never writes over a saved session the agent could not load` |
| The agent works from the current contract: the brief, built from the contract and what Tower recorded (never the agent's claims), is sent at every first start, whenever the session is lost, belongs to another engine or never took a brief, and after an amendment | flow (`tests/identity.rs`) `a_retried_first_start_brings_the_goal_brief`, `an_amended_contract_reaches_the_resumed_session`, `a_lost_session_is_briefed_again`, `a_resumed_session_is_not_briefed_again`, `a_brief_the_engine_refused_is_sent_again`, `a_new_sessions_refused_brief_is_sent_again`; `prompts::tests::a_later_brief_names_the_amendment_and_the_recorded_facts` |

The third row is a human-control property more than a security one; the integrator may keep it in docs/17 only.

## CHANGELOG `[Unreleased]` lines

Under `### Fixed`:

- After an engine crash or a forced quit, continuing a goal no longer tells the agent that its own edits were yours: every run's end pins what the run left. Edits you make while a submitted goal waits for its verification, then pause and continue it, are still named as yours.
- The agent always gets the goal: a retried first start, a lost session, a new engine, a session whose engine refused the brief, and an amended contract each start with the current contract (an amendment says which version it is), built from the contract and what Tower verified, never from what the agent said.
- Switching a goal to another engine no longer overwrites the previous engine's session file; the ACP bridge never writes over a session file it could not load, and starts a new one instead.

Possible extra line (user-visible once, after the upgrade; the integrator decides):

- The first run of each existing goal after this update starts a new, briefed engine session instead of resuming the old one, because older session records do not say which engine wrote them.

## What docs/17 and README must say differently

- **docs/17 §17.3 step 3** ("第一条消息是合同"): state that the first message of every new session carries the goal
  brief, i.e. a first run, a session that was not resumed (lost, or written by another engine), and a contract
  version other than the last one briefed. Also state:
  - the brief is generated from the contract and Tower's recorded facts (verification on the current snapshot, the
    pause being left) and contains none of the agent's claims;
  - after an amendment it says "amended to v<n>";
  - the message that carries it is marked with the contract version (`Injected.brief`); the brief counts as
    delivered only when the engine accepted that message (`RunEnded.brief`), and only for the session that took it.
    A run found interrupted at start-up records no brief, so the continuing run is briefed again.
- **docs/17, the paragraph on quitting** ("应用被强制结束时，未结束的运行在下次启动时记为“被中断”"): add that every
  run's end records the snapshot of what it left (`RunEnded.end_pin`): a run that blocks, crashes, is stopped or is
  found interrupted also records it as the goal's pin; a submitted run's pin is recorded by its verification, as
  before. Also add that "you changed these files" is computed only against a pin taken once Tower knew the run had
  stopped (a pin after the run's end, else its end pin).
- **docs/17, the engine row in the table at line 95**: a session handle belongs to the engine that wrote it, and a
  goal switched to another engine starts a new, briefed session. The ACP bridge resumes only its own session record
  for the same engine, and only when the agent can load it.
- **ADR-243 (docs/15)**: "送达本身记为事实（带合同版本）" now means the following:
  - The brief counts as delivered when the engine accepted the message that carried it. This is recorded on the
    run's end (`RunEnded.brief`); `Injected.brief` only marks the message.
  - It counts only for the session that took it, so "没有可续的会话" also covers a session whose engine never took
    a brief.
  - "人的改动只与 Tower 确认运行已停下时取的 pin 比较" holds for every run end, a submitted one included
    (`RunEnded.end_pin`).

  The integrator may add this as a clarifying line to ADR-243 or a short follow-up ADR.
- **docs/17 code map**: `run/config.rs` (engine start configuration) and `run/session.rs` (session ownership and
  the brief) are new.
- **README / README.zh-CN**: no current sentence is wrong. If the features list mentions that goals outlive
  sessions, add "the agent is re-briefed from the contract whenever its session is new or the contract changed" to
  both.

## Known limitations

- **Upgrade, sessions**: handles recorded before this change carry no engine. The first run of each existing goal
  after the upgrade therefore starts a new session, briefed, instead of resuming the old transcript. This is
  deliberate, because before the fix such a handle may already have been overwritten by the other engine. It costs
  one fresh session per goal, once.
- **Upgrade, briefs**: goals briefed before this change have no recorded brief. Their first resumed run after the
  upgrade gets the brief once, without an "amended" line.
- **Upgrade, human edits**: a goal stopped by an earlier version has a `RunEnded` without `end_pin`, preceded by its
  `Pinned`. Its first resume records no HumanEdited, so edits made while it was paused are not named to the agent
  that one time. This fails closed: never the agent's edits as the human's.
- **Failed end snapshot**: if the end-of-run snapshot fails (a git error), `end_pin` is `None` and the next resume
  records no HumanEdited.
- **Edits after a forced quit**: files the human changes after a forced quit and before Tower starts again are
  pinned with the interrupted run's end. They are not reported as HumanEdited.
- **Brief facts**: only verification results on the current pin appear. After a crash or stop that moved the pin,
  earlier results are not listed as passed or failed. Hypotheses, assumptions and the agent's logs are left out by
  design (ADR-243: facts only).
- **Forced-quit test and a surviving engine**: the test kills the engine through `kill_on_drop` when supervisor #1
  is dropped. After a real SIGKILL of Tower the engine (Pi, unsandboxed, its own process group) gets stdin EOF,
  which is its orderly-shutdown signal. `procs::stop_all_leftovers` runs in `Supervisor::start` before `recover()`
  and stops every process in a goal's Seatbelt sandbox, which includes the sandboxed tool processes that write the
  workspace. It does not stop the engine process itself. An engine that outlived Tower and started new tool
  processes after recovery took the "interrupted" pin is not exercised by any test.
- **"Resumed" depends on the engine's report**: a session counts as resumed only when the engine's `get_state`
  `sessionFile` is the exact path string Tower passed with `--session`. This is proven against `fake_pi.py` and the
  ACP bridge, not against real Pi (`real_pi` was not run). If real Pi reported a different spelling of the same
  path, every resume would be briefed again: extra prompt text, not a loss of the goal.
- **Brief taken = prompt accepted**: a brief counts once the engine answered the prompt RPC with success
  (`RunEnded.brief`). An engine that accepts the prompt and dies before it writes the message to its session file
  leaves a session that does not hold the brief while Tower counts it. The window is the engine's own (Pi writes the
  user message as its turn starts). The reverse case (accepted, but Tower could not tell) re-sends the brief:
  extra prompt text only.
- **After a forced quit the brief may be sent again**: a run Tower finds interrupted at start-up records no brief.
  When that run was the one whose first message briefed its session, the run that continues it is briefed again
  (extra prompt text). An earlier run's brief in the same session still counts.
- **Engine-switch test without node**: `switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one` returns
  early when `node` is not on PATH. CI installs node.

## Deferred

- The R1 "handoff packet" beyond ADR-243's scope:
  - human answers and confirmed assumptions since the last brief;
  - review comments not yet addressed;
  - criteria the human ticked.

  These are recorded facts and could be added to `BriefFacts`. Each needs its own wording and test, and the scope
  here was the contract plus verification results. Not done.
- No UI shows that a brief was delivered, beyond the existing "Tower injected" trace entry. A visible marker would
  add user-visible strings, and the JS budget had 175 bytes left.

## Review round

The independent review passed WP5 with four minor issues and a list of tests that would not fail without their fix.
Each was checked against the code and, where it could be, a run.

### Commits

| Commit | Subject |
|---|---|
| `6a29bca` | test: review round for WP5: refused briefs, ACP to Pi, edits while a submission waits |
| `7e9f5fb` | fix: a submitted run's end pins what it left, for a pause before its verification |
| `cfbb3af` | fix: a brief counts once the engine took it, and only for the session that took it |
| `637d343` | test: a retried first start does not tell the agent to continue |
| `dd168a4` | docs: WP5 evidence: review round |
| `113f56d` | test: the waiting-submission test checks the human's edit right after resuming |

### Fixtures

`fake_pi.py` gains two behaviours:

- While `$HOME/reject_prompt` exists it answers every `prompt` with an RPC error.
- It exits 1 at start when `--session` names a file that is not a Pi session, as Pi 1.5 does ("Session file is not
  a valid pi session"; audit record DOM-04, verdict "challenge").

Neither changes any existing scenario: the scripted Pi was only ever given its own session files.

### Issue 1 (F-028): a brief counted as delivered before it was sent. Valid, fixed.

The issue was real, and it was wider than reported. `Injected{brief}` was appended before `prompt_with_images`, and
`last_brief` was goal-wide.

- A refused first message left the session "briefed", so the retry, which resumes that session, got only "continue".
- A new session whose brief was refused counted an earlier session's brief of the same contract version.

**Red tests** (`crates/tower-supervisor/tests/identity.rs`):

- `a_brief_the_engine_refused_is_sent_again`: the engine refuses the first prompt (the brief), and the goal pauses
  PrepareFailed. The prompts are let through and the goal resumed. The same session must be resumed, and its first
  message must carry the brief.
- `a_new_sessions_refused_brief_is_sent_again`: run 1 is briefed and paused. The session file is deleted, and
  run 2's new session has its brief refused. Run 3 resumes that new session, and its first message must carry the
  brief.

Red output, with the non-test sources of pre-review HEAD `4e86a53`:

```
thread 'a_brief_the_engine_refused_is_sent_again' panicked at crates/tower-supervisor/tests/identity.rs:443:5:
The goal was paused (Could not prepare the workspace or start the engine) and the human resumed it. Continue from where you stopped.
thread 'a_new_sessions_refused_brief_is_sent_again' panicked at crates/tower-supervisor/tests/identity.rs:471:5:
The goal was paused (Could not prepare the workspace or start the engine) and the human resumed it. Continue from where you stopped.
```

(Line numbers are those of the final test file; they were 441 and 469 before `637d343` added two lines above.)

With a goal-wide "taken" check only (the session check removed), `a_brief_the_engine_refused_is_sent_again` passes
and `a_new_sessions_refused_brief_is_sent_again` still fails (at what is now `:471`). The second test is what proves the session
scoping.

**Fix (`cfbb3af`):**

- `RunEnded` gains an optional `brief: Option<u32>`: the contract version of the brief the run's engine took.
  - `launch` sets it in the run's flags only when `prompt_with_images` returns success for a message that carried
    the brief.
  - Every run end records it (`end_run(..., brief)`).
  - Recovery of an interrupted run records none.
- `Store::last_brief` returns the newest `RunEnded.brief` with its seq.
- `opening` skips the brief for a resumed session only when that brief was taken after the session's handle was
  recorded (the latest `SessionAttached`) and is for the current contract version. A brief that was sent and
  refused, or one another session took, is not this session's.
- The "amended to v<n> (it was v<m>)" line still uses the last brief any session took.
- `Injected.brief` stays and is documented as "this message carried the brief".
- No new event kind and no migration. The field is optional both ways (`a_runs_end_pin_is_optional_both_ways`).

**Green:** both tests pass. So do the guards `a_resumed_session_is_not_briefed_again` and
`an_amended_contract_reaches_the_resumed_session`, and `tower-store` `the_last_brief_is_the_newest_one_a_run_took`
(rewritten for `RunEnded.brief`).

### Issue 2 (F-029): the supervisor's engine guard was untested, and so was the reverse switch. Valid, fixed with a test.

The reviewer's trace is confirmed by a run. With `resumable` ignoring the engine (the guard removed, everything else
HEAD), `switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one` passes, because the HEAD bridge alone
protects Pi's file.

New test: `switching_from_an_acp_engine_to_pi_leaves_the_bridges_session_alone`.

1. Run 1 runs on the ACP fake (`FAKE_ACP_MODE=blocked`, so it pauses AgentReportedBlocked) and records
   `acp-claude-code-<ms>.json`.
2. The engine is switched to Pi and the goal resumed.
3. The test asserts: the resume succeeds, the goal reaches InReview, the bridge's record is byte-identical, Pi's
   session is another file, and Pi's first message carries the brief.

Red with the guard removed (HEAD otherwise):

```
thread 'switching_from_an_acp_engine_to_pi_leaves_the_bridges_session_alone' panicked at crates/tower-supervisor/tests/identity.rs:502:5:
Pi could not start: Err(Engine(Closed))
  ... "Pi exited unexpectedly (exit code 1)\nSession file is not a valid pi session: <tmp>/tower/sessions/G-0001/acp-claude-code-1795770959984.json"
```

It is red on base too (`:502` in the final file, same message). The fix was already in HEAD (`308b953`). The test is green with it,
and no source changed for this issue.

### Issue 3 (F-030): a submitted run had no end pin. Valid, fixed.

The window is wider than "between finish_submitted and the verify task's snapshot". `verify::spawn` defers the
verification while the goal's preflight still runs (`inner.verifications` holds it), which can take as long as the
criteria take on your code. A goal paused there had no pin from after its run stopped. The human's edits were then
dropped from HumanEdited and from the resume prompt.

**Red test:** `an_edit_while_a_submission_waits_for_verification_is_the_humans`.

1. The criterion is `sleep 5 && test -f done.txt`, so the preflight is still running when the agent hands in.
2. The test waits for Claimed, pauses, writes `human.txt` and resumes.
3. HumanEdited must be `["human.txt"]`. `resume()` records it before the next run starts, and the test checks it
   right after `resume()` returns. It does not wait for the next run's prompt (see the open issue below);
   `an_edit_made_while_paused_is_the_humans` checks that the prompt names the file.

Red output (pre-review HEAD sources, and base, both at `:536` of the final file):

```
thread 'an_edit_while_a_submission_waits_for_verification_is_the_humans' panicked at crates/tower-supervisor/tests/identity.rs:536:5:
  left: []
 right: ["human.txt"]
```

**Fix (`7e9f5fb`):**

- `finish_submitted` now ends the run through `end_run` like every other end, so `RunEnded.end_pin` is set.
- The submitted run's snapshot is not recorded as a `Pinned`. Verification still appends its own `Pinned`, as
  before, so the trace and the review page are unchanged.
- The reviewer's suggested fix was "verification's own Pinned adds no event". That is not so: `verify` appends
  `Pinned` unconditionally. Dropping that append would also stop the review page from reloading its snapshot list
  when the same pin is verified again (`Review.tsx` RELOAD_VIEW, `e2e/review-scope.spec.ts` "verified again"), so
  that append was left alone.
- `human_edits` counts from `pin_since_the_run_stopped`: the newest `Pinned` after the last `RunEnded`, else that
  run's `end_pin`, else nothing (fail closed, as before).
- Cost: each submission takes one more workspace snapshot (the end pin) before verification takes its own.

**Green:** the test passes. All 12 identity tests and 50 flow tests pass.

### Issue 4: handles are not kept per engine; the engine is not pinned at ratify. Rejected (resume per engine) and deferred (pin at ratify).

**Resume the newest handle of the same engine (Pi, then ACP, then Pi resumes Pi's first transcript): rejected.**

- That transcript predates the other engine's work. It describes a workspace and a plan the ACP engine has since
  changed.
- Tower records nothing that would tell the old session what happened in between. The other engine's edits are not
  the human's, so no HumanEdited names them.
- A new, briefed session reads the workspace as it is. That is what the charter's "会话短暂；Agent 可丢弃" asks for.
- Nothing is lost: Pi's file stays intact on disk (tested both ways).
- ROADMAP WP5's acceptance ("只有记录的引擎与本次引擎相同时才续用会话文件") is met.

**Pin the resolved engine at ratify (DOM-04's other suggestion): deferred.**

- It changes what an empty contract engine means. Today it means "follow Settings" (`contract.rs`, the contract
  editor, `view.rs` `Settings::engine`).
- After that change, a Settings switch would no longer move live goals. That is a product and docs decision outside
  ADR-243, and it touches what the editor shows.
- With WP5, such a switch is safe: the goal gets a new, briefed session, and the other engine's session is left
  untouched.

### Tests the reviewer said would not fail without their fix

- `switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one` passes without the supervisor guard
  (confirmed by a run). Now covered by the new reverse test.
- No test failed if `resume()`'s `run_no == 0` branch was reverted. `a_retried_first_start_brings_the_goal_brief`
  now also asserts that the first message does not say "Continue from where you stopped" (`637d343`). With the
  branch disabled, the test fails at `:232` with "The goal was paused (Could not prepare the workspace or start the
  engine) and the human resumed it. Continue from where you stopped."; with it, the test passes.
- The guards (`a_resumed_session_is_not_briefed_again`, `an_edit_made_while_paused_is_the_humans`, the bridge's
  resume test) pass on base by design.
- The new unit tests do not build on base, because their fields are new. Nothing to change for either.

### A flake found while running, and an open issue

Under this machine's load, `switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one` failed three times
in a row. Run 2 was paused by its preflight with "they cannot run there … C1: could not run
on the base (did not start)". The trace shows two `BaselineResult` for C1 after run 2 started:

- one with `could_not_run`, no exit code and an empty tail;
- one red, with no error.

Run 1's preflight had been cut short by the pause.

Control: with the whole tree at pre-review `4e86a53` (sources, `tests/identity.rs` and `fake_pi.py`; `git diff
4e86a53 -- crates extensions apps/desktop/src` empty), the test run alone failed 5 times out of 5, each time with
the same "they cannot run there" pause. The flake predates this round. With `4e86a53`'s tests and fixture on the
final sources it failed 4 times out of 5.

**Test mitigation (`6a29bca`):** `paused_after_first_run` waits for the first run's `BaselineResult` before pausing.
With both fixes in, all 12 identity tests passed in 5 full runs out of 5.

**Open issue (not fixed, outside WP5):** pausing a goal while its first run's preflight is still running, then
resuming it, can make the next run's preflight record the criterion as "could not run" and pause the goal. The
cause was not pinned down. Likely candidates: the cut-short preflight still winding down while the next one starts
on the same goal, or its stopped command being recorded. This belongs with the verification races (F-055 family).

`an_edit_while_a_submission_waits_for_verification_is_the_humans` pauses during a preflight on purpose. It checks
only the HumanEdited that `resume()` records before the next run starts, then abandons the goal. A first version
also waited for the next run's first prompt. That wait is exposed to this race: in the failing trace above, the
next run was paused about a second after it started, before it sent anything. `113f56d` dropped it.

**Known limitation found in review (not fixed):** `finish_submitted` runs `remove_run`, then the end snapshot, then
`transition(Submitted)`. A pause that lands in between finds no run, so `pause()` leaves the goal Paused, and the
lifecycle then refuses `Running -> Claimed`. `report()` turns that into a "Tower internal error" toast, and the
submission is not verified: the goal stays Paused, and resuming it starts a new run. The same window already
existed during the engine's shutdown before `finish_submitted`, which takes up to 5 s, on base and before the
review. The end snapshot lengthens it by one snapshot. `finish_blocked` has had the same shape since `888553c`.
Ordering the transition first is no better: verification would then start on a goal paused under it.

### Green runs (HEAD `113f56d`, `CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3`)

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --test identity` | ok, 12 passed (5 full runs out of 5 before `113f56d`, 3 out of 3 after it) |
| `cargo test -p tower-supervisor --test flow` | ok, 50 passed |
| `cargo test -p tower-supervisor --lib` | ok, 162 passed |
| `cargo test -p tower-supervisor --test evidence` / `--test demo` / `--test isolation` | ok, 12 / 1 / 10 passed |
| `cargo test -p tower-store` | ok, 36 + 2 + 2 passed |
| `cargo test -p tower-core` | ok, 139 + 4 passed (regenerates `src/gen`) |
| `node --test extensions/tower-goal/policy.test.ts extensions/tower-goal/sandboxfs.test.ts` | 37 pass, 0 fail |
| `cargo fmt --all --check` | ok |
| `cargo clippy -p tower-core -p tower-store -p tower-supervisor --all-targets -- -D warnings` | clean |
| `cargo check --workspace --all-targets` | ok |
| `tools/line-limit.sh` | ok |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| `pnpm --dir apps/desktop check` | ok |
| `pnpm --dir apps/desktop build && tools/bundle-budget.sh && tools/doc-numbers.sh` | ok; all interface JS 163665 bytes (unchanged) |

Red against base, with the checker's procedure from "How red was checked", rerun on the final tests: the four new
tests all fail. `a_brief_the_engine_refused_is_sent_again` fails at `:443`; `a_new_sessions_refused_brief_is_sent_again`
fails at `:463` (base sends no brief on any resume, so it fails at the first check); the ACP-to-Pi test fails at
`:502` with "Pi could not start"; the waiting-submission test fails at `:536`. The same run with pre-review `4e86a53`
sources: 9 passed, and the three new non-guard tests fail at `:443`, `:471` and `:536`.

### Generated bindings

`apps/desktop/src/gen/EventKind.ts` was regenerated. The change is type-only: `RunEnded` gains `brief?: number`, and
the `Injected.brief` doc comment changed. No other frontend file changed. No user-visible strings were added.
