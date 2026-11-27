# WP5 — Goal identity survives retries, session loss, engine switches and crashes

Branch `wp/5-brief`, base `36e00fe`. Findings F-028, F-029, F-030. Design: ADR-243.

## Commits

| Commit | Subject |
|---|---|
| `837a9d9` | test: goal identity across retries, session loss, engine switches and crashes |
| `2d8a6fa` | refactor: move the engine's start configuration out of run/mod.rs |
| `8a742cd` | fix: a run's end pins what it left, so its edits are never the human's (F-030) |
| `59c5c63` | fix: the ACP bridge never writes over a session file it could not load (F-029, bridge side) |
| `b05d34f` | fix: brief the agent whenever its session does not know the current goal (F-028, F-029 supervisor side) |

The refactor only moves `agent_contract` and `engine_config` from `run/mod.rs` to `run/config.rs`, so `mod.rs`
stays under the 800-line limit. It changes no behaviour.

## How red was checked

The new tests use only public APIs and the test fixtures, so they compile against the base sources. Checker
procedure (run at authoring time, then again with the final tests):

```sh
cd tower-wp5
git checkout 36e00fe -- apps/desktop/src/gen/EventKind.ts crates/tower-core/src/event.rs \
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
the red check (commit after `739d4b6`) and passes on HEAD. Passed and failed criteria in the brief are covered only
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

  `finish_submitted` keeps `end_pin: None`, because verification pins the submission first.
- `human_edits` compares only against a pin taken when Tower knew the run had stopped. `pinned_since_the_run_stopped`
  is true when there is no `RunEnded`, when the last `RunEnded` carries `end_pin`, or when a `Pinned` came after it.
  Otherwise no HumanEdited is recorded. The check fails closed: the agent's edits are never the human's.
- `pause()` no longer repins on its own before stopping the engine; `stop_engine` pins at the run's end.
  `finish_blocked`'s separate repin, whose error was dropped, is replaced by `end_run`. `end_run` logs a failed
  snapshot and records no end pin.

## Green runs (HEAD `b05d34f`, `CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3`)

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --test identity` | ok, 8 passed |
| `node --test extensions/tower-goal/policy.test.ts extensions/tower-goal/sandboxfs.test.ts` | 37 pass, 0 fail |
| `cargo test -p tower-supervisor --test flow` | ok, 50 passed |
| `cargo test -p tower-supervisor --lib` | ok, 162 passed (includes `prompts::tests::a_first_brief_is_the_first_prompt`, `a_later_brief_names_the_amendment_and_the_recorded_facts`) |
| `cargo test -p tower-supervisor --test evidence` / `--test demo` / `--test isolation` | ok, 12 / 1 / 10 passed |
| `cargo test -p tower-store` | ok, 35 + 2 + 2 passed (includes `the_last_brief_is_the_newest_injected_brief`) |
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

- No new event kind and no migration. The three new fields are optional, skipped when absent and default to
  `None`, so older binaries ignore them and older events read as `None`. Both directions are tested.
- The session's engine and the last brief are derived from events (`last_event("session_attached")`,
  `Store::last_brief`); no projection column was added.

## SECURITY.md rows to add

Checked by running a copy of `tools/security-tests.mjs` against a temporary copy of SECURITY.md with exactly the three
rows below appended (extracted from this file). The check printed "security tests: all 132 tests SECURITY.md names exist and CI runs them" (118 existing plus 14 new names).

| Property | Test |
|---|---|
| A run's edits are never recorded as yours: a run that blocks, crashes, is stopped or is found interrupted at the next start is pinned at its end, a submitted run is pinned by its verification, and HumanEdited counts only changes since a pin taken once Tower knew the run had stopped | flow (`tests/identity.rs`) `an_engine_crash_in_a_rework_run_is_not_recorded_as_human_edits`, `a_forced_quit_in_a_rework_run_does_not_record_the_agents_edits_as_the_humans`, `an_edit_made_while_paused_is_the_humans` |
| One engine's session is never handed to another, and the ACP bridge never writes over a session file it could not load | flow (`tests/identity.rs`) `switching_the_engine_leaves_pis_session_alone_and_briefs_the_new_one`; extension `ACP bridge never writes over a session file that is not its own (Pi's transcript)`, `ACP bridge never writes over a saved session the agent could not load` |
| The agent works from the current contract: the brief, built from the contract and what Tower recorded (never the agent's claims), is sent at every first start, whenever the session is lost or belongs to another engine, and after an amendment | flow (`tests/identity.rs`) `a_retried_first_start_brings_the_goal_brief`, `an_amended_contract_reaches_the_resumed_session`, `a_lost_session_is_briefed_again`, `a_resumed_session_is_not_briefed_again`; `prompts::tests::a_later_brief_names_the_amendment_and_the_recorded_facts` |

The third row is a human-control property more than a security one; the integrator may keep it in docs/17 only.

## CHANGELOG `[Unreleased]` lines

Under `### Fixed`:

- After an engine crash or a forced quit, continuing a goal no longer tells the agent that its own edits were yours: every run's end pins what the run left.
- The agent always gets the goal: a retried first start, a lost session, a new engine, and an amended contract each start with the current contract (an amendment says which version it is), built from the contract and what Tower verified, never from what the agent said.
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
  - each delivery is recorded in the trace with the contract version (`Injected.brief`).
- **docs/17, the paragraph on quitting** ("应用被强制结束时，未结束的运行在下次启动时记为“被中断”"): add that a run
  that blocks, crashes, is stopped or is found interrupted pins the workspace at its end, and that a submitted run is
  pinned by its verification. Also add that "you changed these files" is computed only against a pin taken once
  Tower knew the run had stopped.
- **docs/17, the engine row in the table at line 95**: a session handle belongs to the engine that wrote it, and a
  goal switched to another engine starts a new, briefed session. The ACP bridge resumes only its own session record
  for the same engine, and only when the agent can load it.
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
- **Brief recorded at injection**: `Injected.brief` is appended before the prompt is sent, not when the engine
  acknowledges it. If the prompt never reaches the engine, the brief is still counted as delivered for that
  version, and that run ends anyway (the engine failed).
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
