# WP6a — ACP bridge records, the trust gate, and the goal's budget

Branch `wp/6a-acp-budget`, base `058de75`. Findings F-033 (ENG-03), F-035 (ENG-13), F-039 (ENG-05, RT-03).
Design records for the integrator: ADR text for F-035 and F-039 below (§ADR drafts).

## Commits

| Commit | Subject |
|---|---|
| `27f7eb7` | fix: the ACP bridge splits records on LF only, not on U+2028/U+2029 |
| `af0c032` | fix: the ACP trust gate decides by kind and rawInput, never by a title |
| `fa4cd23` | test: a goal's budget across its runs and resumes (F-039) |
| `352f1a9` | fix: the budget belongs to the goal, across its runs and resumes (F-039) |
| `49caf4d` | docs: WP6a evidence (F-033, F-035, F-039) |
| `efa5ebb` | test: runs cut short and a failed session load in the goal's budget (F-039 review) |
| `8778372` | fix: a run cut short mid-prompt is not left out of the goal's spend (F-039) |
| `2481946` | fix: a saved session that fails to load does not set the new session's baseline (F-039) |
| `24496c7` | test: the inline FS helper takes a path holding U+2028 or U+2029 whole (F-033) |
| `a74d2ec` | fix: the inline FS helper splits requests on LF only (F-033) |
| `915338f` | test: the trust gate never takes a title alone as Tower's tool (F-035) |
| `799dee4` | fix: the trust gate refuses a request that names no tool (F-035) |
| `bc47846` | test: the ACP rework tests say their engine prices what it spends (F-039) |
| `9e695e3` | docs: WP6a review round 1 (F-033, F-035, F-039) |
| `69631ae` | test: a note queued behind a prompt leaves the goal's spend measured (F-039) |
| `b49ff2a` | fix: a prompt pending at a message end is the next one, not one cut short (F-039) |
| (this file) | docs: WP6a review round 1, a queued note and the base output of the gate tests |

The last twelve commits answer review round 1 (see "Review round 1" at the end).

F-033 and F-035 carry their tests in the fix commit (Node tests in `extensions/tower-goal/policy.test.ts` plus
`fake_acp.py` modes). F-039's tests come in their own commit first.

## How red was checked

The tests use only public APIs, the fixtures and (for the new summary field) `serde_json::to_value(summary)`, so they
compile against the base sources. The node tests reach the new export `TOWER_TOOL_ARGS` through a namespace import,
so `policy.test.ts` still loads with the base `policy.ts`. Checker procedure, run with the final tests (bash; in
zsh write `${=SRC}`):

```bash
cd tower-wp2
SRC="apps/desktop/src/gen/Budget.ts apps/desktop/src/gen/EventKind.ts apps/desktop/src/gen/GoalSummary.ts \
  crates/tower-core/src/contract.rs crates/tower-core/src/event.rs crates/tower-core/src/i18n.rs \
  crates/tower-core/src/view.rs crates/tower-store/src/events.rs crates/tower-store/src/goals.rs \
  crates/tower-store/src/schema.rs crates/tower-store/src/summaries.rs crates/tower-supervisor/examples/run_goal.rs \
  crates/tower-supervisor/src/control.rs crates/tower-supervisor/src/recovery.rs \
  crates/tower-supervisor/src/run/events.rs crates/tower-supervisor/src/run/mod.rs \
  crates/tower-supervisor/src/verify/mod.rs extensions/tower-goal/acp.ts extensions/tower-goal/policy.ts \
  extensions/tower-goal/sandboxfs.ts"
git checkout 058de75 -- $SRC
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3
cargo test -p tower-supervisor --test budget
node --test --test-name-pattern "U\+2028|trust gate|title-spoofed|allows Tower's tools once" extensions/tower-goal/policy.test.ts
node --test --test-name-pattern "U\+2028 or U\+2029 whole" extensions/tower-goal/sandboxfs.test.ts
git checkout HEAD -- $SRC
```

With the base `run/mod.rs`, the new `run/budget.rs` is not declared, so it is not compiled. The fixtures stay new:

- `fake_acp.py` gains the modes `u2028`, `probe_spoofs`, `idle`, `fail_then_fix`, `crash` and `hang`, and the knobs
  `FAKE_ACP_COST` (`none` = never reports a cost), `FAKE_ACP_COST_AT` (`end`, the default, or `start`) and
  `FAKE_ACP_RESTORE` (also with `FAKE_ACP_LOAD=fail`).
- **Its default behaviour changed** (corrected in review round 1; this file said it had not). The base fixture
  never sent a `usage_update`. It now reports $0.01 per prompt, at the end of the prompt as the Claude Code adapter
  does. Under F-039 an engine that prices nothing gets no automatic rework, so the existing ACP rework test
  `evidence_scope::a_refused_tool_still_holds_the_snapshot_after_an_automatic_rework` depends on this default (with
  the base default it pauses `VerifyFailedLimit`). The two `evidence_scope` ACP tests now set `FAKE_ACP_COST=0.01`
  explicitly (`bc47846`), and the unpriced behaviour is pinned by
  `spend_that_was_not_measured_does_not_start_an_automatic_rework`.
- `fake_pi.py` gains `PI_FAKE_SESSION_COST=1` (cost summed over the session file, as Pi does for a resumed session)
  and the scenario `ask_then_fail`. Its default behaviour is unchanged.

Result on base, with the tests of the first version (outputs below, per finding; the tests review round 1 added
were checked the same way, see "Review round 1"):

- `cargo test -p tower-supervisor --test budget`: 3 passed (the three controls, green on base by design), 6 failed.
  Round 1's seven tests on base: 1 passed (the Pi control, by design), 6 failed.
- `node --test --test-name-pattern "U\+2028|trust gate|title-spoofed" policy.test.ts`: 0 passed, 5 failed.
- The whole `policy.test.ts` on base: 30 passed, 7 failed. These are the 5 new tests and the 2 existing tests whose
  assertions were tightened by F-035: `the ACP bridge allows Tower's tools once and refuses everything else` and
  `ACP Trust Gate rejects built-in tools across Claude, Codex, Gemini CLI, and OpenCode formats`.
- Round 1: `sandboxfs.test.ts` `the inline helper takes a path holding U+2028 or U+2029 whole` fails on base (the
  request times out), and the four F-035 tests matched by `trust gate|title-spoofed|allows Tower's tools once` fail.

## F-033 — the bridge's readline splits records on U+2028/U+2029

**Cause.** Every channel of the bridge (Tower's commands on stdin, the agent's stdout, the MCP server's stdin, the
bridge socket both ways) read records with `node:readline`, which also ends a line at U+2028 and U+2029.
`JSON.stringify` and serde_json leave both unescaped, so a record holding one was cut into unparsable pieces and
dropped: the prompt was never answered (Tower pauses PrepareFailed after 30 s), and a tool call waited forever.

**Red tests** (`extensions/tower-goal/policy.test.ts`):

- `ACP bridge carries U+2028 and U+2029 through every channel intact`: a prompt holding both characters, sent in
  two chunks split inside the UTF-8 bytes of U+2028 and ending in CRLF, must reach the agent intact; the agent's
  tool call (through the MCP server and the bridge socket) and its result must carry them back intact.
- `ACP bridge carries U+2028 from the agent's side intact`: the agent's own stdout records hold U+2028.

Red output on base:

```
✖ ACP bridge carries U+2028 and U+2029 through every channel intact (15008.946125ms)
  Error: bridge timed out in mode=u2028; saw []
✖ ACP bridge carries U+2028 from the agent's side intact (15006.628333ms)
  Error: bridge timed out in mode=u2028; saw ["response","agent_start","turn_start","message_update"]
```

**Fix** (`acp.ts`, `lines()`): records split on LF only; a trailing CR is dropped; a `StringDecoder` keeps a
multi-byte character split across chunks whole; an unterminated last record is delivered at end of stream. Blank
records are skipped, as before.

**Honest-use control.** Every other bridge test (prompt, steer, resume, session files, permission flows) runs over
the same `lines()` and passes; the test helpers that read the bridge's own output use the same LF-only split.

**Review round 1: the inline FS helper.** `sandboxfs.ts`'s inline Node helper, which serves Tower's file tools
inside the sandbox by default (no `TOWER_FS_HELPER` is set), read its requests with `node:readline` too. A path
holding U+2028 or U+2029 split the request, and the call timed out. It now splits on LF only (`a74d2ec`; test
`the inline helper takes a path holding U+2028 or U+2029 whole` in `sandboxfs.test.ts`). The native Rust helper
(`fs_helper.rs`) reads bytes up to LF and was not affected; no other `readline` is left in the extension.

## F-035 — the trust gate accepts title prefixes and ignores kind and rawInput

**Cause.** `evaluatePermission` treated any request titled (or structurally named) `tower/<tool>`, `tower:<tool>`
or `tower__<tool>` as Tower's own MCP tool and never read `kind` or `rawInput`. A spec-only adapter titles its own
shell request with the command, so a workspace script named `tower/read`, run by the engine's own (unsandboxed)
shell, passed as Tower's read.

**Red tests** (`extensions/tower-goal/policy.test.ts`):

- `the trust gate refuses a request titled or named like Tower's whose kind or rawInput runs something else`:
  16 requests must be refused (title `tower/read` over an `execute` with an argv, `tower:bash`, `tower__write` over an
  edit, a bare `tower/read` title, Tower's name as a title with nothing about what runs, a title equal to the command
  or file that runs, `mcp__tower__read` with kind `execute`, a Tower name whose kind is `execute`/`delete` or whose
  rawInput is an argv, a path-form name, two names that disagree, and since review round 1 three title-only
  requests: a title built from what runs, a title with the tool's arguments, a title with a command). Honest
  control in the same test: 9 requests as real adapters send them must still be allowed (Claude's
  `_meta.claudeCode.toolName`, Claude's `name` beside its title with kind `other`, a command that mentions the
  tool's name, kind `other`, bash labelled `execute`, write labelled `edit`, `serverName` plus a bare name,
  `tower__submit`, Codex's `tower__read`).
- `ACP bridge refuses title-spoofed permission requests and audits each`: end to end through the bridge (mode
  `probe_spoofs`), five spoofs (one title-only) are answered `r1` and each emits `tower_trust_gate_denied`; Tower's
  read named as the Claude Code adapter names it (`name` beside the title) is answered `a1`.
- `the trust gate knows the arguments of every tool Tower's MCP server offers`: a drift guard that ties the gate's
  argument table to the MCP server's schemas. It is red on base only because the table does not exist there (the
  namespace import reads `undefined`); it guards the fix and does not reproduce the finding.

Red output on base (the 13 refused cases, as decided by the base gate):

```
ALLOWED  title tower/ over a shell  (verified Tower MCP tool "tower/read")
ALLOWED  title tower: over a shell  (verified Tower MCP tool "tower:bash")
ALLOWED  title tower__ over an edit  (verified Tower MCP tool "tower__write")
ALLOWED  title tower/ alone  (verified Tower MCP tool "tower/read")
ALLOWED  mcp title alone  (verified Tower MCP tool "mcp__tower__read")
ALLOWED  title is the command  (verified Tower MCP tool "mcp__tower__bash")
ALLOWED  title is the file  (verified Tower MCP tool "mcp__tower__read")
ALLOWED  read run as shell  (verified Tower MCP tool "mcp__tower__read")
ALLOWED  named read as shell  (verified Tower MCP tool "tower__read")
ALLOWED  named bash argv  (verified Tower MCP tool "tower__bash")
ALLOWED  named read deleting  (verified Tower MCP tool "mcp__tower__read")
ALLOWED  path form name  (verified Tower MCP tool "tower/read")
ALLOWED  names disagree  (verified Tower MCP tool "tower__bash")
```

And from the node run on base:

```
✖ the trust gate refuses a request titled or named like Tower's whose kind or rawInput runs something else (2.433875ms)
  AssertionError [ERR_ASSERTION]: title tower/ over a shell must be refused: verified Tower MCP tool "tower/read"
✖ ACP bridge refuses title-spoofed permission requests and audits each (954.94075ms)
  AssertionError [ERR_ASSERTION]: title_path must be refused: {"title_path":{"outcome":"selected","optionId":"a1"},"title_colon":{"outcome":"selected","optionId":"a1"},"title_bare":{"outcome":"selected","optionId":"a1"},"named_argv":{"outcome":"selected","optionId":"a1"},"tower_read":{"outcome":"selected","optionId":"a1"}}
```

**Fix** (`policy.ts`). A request is Tower's only when:

1. its structured names (`_meta.<adapter>.toolName`, `name`, `tool`, `serverName` + bare name) all dispatch to one
   of Tower's seven tools: `mcp__tower__x`, `tower__x`, or the bare tool with Tower's server named; a server named
   that is not Tower's is refused; a request with no structured name is refused whatever its title (review round 1;
   the first version still accepted an exact `mcp__tower__x` title with that tool's arguments);
2. its `kind`, if any, fits the tool: `execute` only for `bash`, `edit` for `write`/`edit`, `read` or `search` for
   `read`; `other` and `think` say nothing; anything else is refused;
3. its `rawInput`, if any, is that tool's arguments (`TOWER_TOOL_ARGS`, the MCP server's schemas, checked by the
   drift test): declared keys type-checked (a command is a string, never an argv), unknown keys tolerated.

The `tower/x` and `tower:x` forms are no tool names anywhere. Earlier assertions were tightened: a bare
`mcp__tower__read` title (with or without arguments), and a `tower/read` name, are now refused (they were allowed).

## F-039 — the budget is not the goal's

**Cause.**

- The supervisor wrote the engine's own count as the goal's total (`CostUpdated { total_usd: cost }`, SET). Pi's
  count is its session's (a new session starts at $0); the ACP bridge's is its process's (every run starts at $0).
  A goal's spend fell back each run, so the hard cap never held across runs, and an automatic rework checked a
  number that was only the last run's.
- An engine that reports no cost (the bridge's `cost = 0` default; an ACP agent without `usage_update`) was
  recorded as $0 spent.
- The wall-clock cap was `run.started.elapsed()`: every resume started it again.

**Red tests** (`crates/tower-supervisor/tests/budget.rs`; ACP runs use `fake_acp.py` behind the real bridge):

| Test | What it proves | Base result |
|---|---|---|
| `two_acp_runs_whose_spend_passes_the_hard_cap_stop_the_goal` | run 1 spends $1.20 (cap $1.50) and stops; the resumed run 2 adds $0.60 and pauses `BudgetHardCap` at $1.80 | red: run 2 paused `IdleWithoutSubmit` at $1.20 (its own count overwrote the goal's) |
| `a_resume_does_not_reset_the_wall_clock` | 42 s of run 1 under a 1-minute cap, pause, resume: run 2 is paused `WallClockCap` within 48 s. Then a third resume, already past the cap, still sends its opening message (`Injected` after `RunStarted { run_no: 3 }`) before it is stopped | red: still `Running` 48 s after the resume (it fails at the first assertion, line 283) |
| `a_run_whose_engine_reports_no_cost_is_not_shown_as_measured` | an engine that never reports a cost: the summary carries `cost_unmeasured: true` | red: field absent (the goal read as $0 spent) |
| `spend_that_was_not_measured_does_not_start_an_automatic_rework` | a failed verification after unmeasured spend pauses `VerifyFailedLimit` (run 1) instead of starting rework run 2 | red: `(InReview, None, 2)` — reworked on $0 |
| `a_new_pi_session_adds_to_the_goals_spend` | Pi path: run 2 in a new session adds to run 1 ($0.04, not $0.02) | red: $0.02 |
| `measured_spend_under_the_cap_still_reworks_on_its_own` | honest control for the rework rule: measured spend under the cap still reworks, and both runs' spend adds up ($0.50) | red: $0.25 (the rework itself happened on base) |
| `a_resumed_pi_session_is_not_counted_twice` | honest control, Pi path: a resumed session whose count includes run 1 adds only what it grew by ($0.04, not $0.06) | green on base by design (base wrote the session count) |
| `a_restored_acp_session_is_not_counted_twice` | honest control, ACP path: an adapter that loads the saved session and reports its $1.20 while loading; run 2 adds only its own $1.20 ($2.40, not $3.60) | green on base by design (base wrote the agent's count, here the session's) |
| `a_run_whose_engine_reports_its_cost_is_measured` | honest control: a priced engine is measured ($0.25, no mark) | green on base by design |

Red output on base (`red-f039-final`, abridged to the assertions; each panic also prints the whole summary):

```
test a_new_pi_session_adds_to_the_goals_spend ... FAILED
test a_restored_acp_session_is_not_counted_twice ... ok
test a_resumed_pi_session_is_not_counted_twice ... ok
test a_run_whose_engine_reports_its_cost_is_measured ... ok
test a_run_whose_engine_reports_no_cost_is_not_shown_as_measured ... FAILED
test spend_that_was_not_measured_does_not_start_an_automatic_rework ... FAILED
test measured_spend_under_the_cap_still_reworks_on_its_own ... FAILED
test two_acp_runs_whose_spend_passes_the_hard_cap_stop_the_goal ... FAILED
test a_resume_does_not_reset_the_wall_clock ... FAILED
thread 'a_new_pi_session_adds_to_the_goals_spend' panicked at crates/tower-supervisor/tests/budget.rs:262:5:
run 2 adds to run 1: GoalSummary { state: Paused, cost_usd: 0.02, run_no: 2, .. }
thread 'a_run_whose_engine_reports_no_cost_is_not_shown_as_measured' panicked at crates/tower-supervisor/tests/budget.rs:181:5:
  (state: InReview, cost_usd: 0.0)  left: Null  right: Bool(true)
thread 'spend_that_was_not_measured_does_not_start_an_automatic_rework' panicked at crates/tower-supervisor/tests/budget.rs:202:5:
  left: (InReview, None, 2)  right: (Paused, Some(VerifyFailedLimit), 1)   (cost_usd: 0.0)
thread 'measured_spend_under_the_cap_still_reworks_on_its_own' panicked at crates/tower-supervisor/tests/budget.rs:218:5:
both runs' spend: GoalSummary { state: InReview, cost_usd: 0.25, run_no: 2, .. }
thread 'two_acp_runs_whose_spend_passes_the_hard_cap_stop_the_goal' panicked at crates/tower-supervisor/tests/budget.rs:169:5:
  left: Some(IdleWithoutSubmit)  right: Some(BudgetHardCap)   (cost_usd: 1.2, run_no: 2)
thread 'a_resume_does_not_reset_the_wall_clock' panicked at crates/tower-supervisor/tests/budget.rs:283:5:
  left: (Running, None)  right: (Paused, Some(WallClockCap))   (run_no: 2)
test result: FAILED. 3 passed; 6 failed; 0 ignored; 0 measured; 0 filtered out; finished in 92.79s
```

Mutation checks on the fix (each reverted after):

- With the bridge's load-time `usage_update` ignored again, `a_restored_acp_session_is_not_counted_twice` fails
  with `cost_usd: 3.5999999999999996`.
- With the watchdog's first look at the start of the run again (`tokio::time::interval`, whose first tick is
  immediate), `a_resume_does_not_reset_the_wall_clock` fails at line 304 with "run 3's opening message was sent".
  The goal is paused `WallClockCap` before anything is sent, so a free-text answer or a rework's failures would be
  lost. This check was found in review, and the test's third leg was added for it.

Unit tests added with the fix (inline, so not part of the red check): `run::budget::tests::*` (the ledger: delta
from the baseline, a falling count takes nothing back, no baseline counts all, never a number = unmeasured, NaN is
none), `tower_store::events::tests::runs_add_up_on_the_goal_and_an_unmeasured_spend_stays_marked`, and
`tower_core::event::tests::a_cost_updates_unmeasured_mark_is_optional_both_ways` plus the `ran_ms` cases of the
existing optional-field test.

**Pi baseline.** `fake_pi.py` models Pi's session-cumulative cost. `real_pi` runs real Pi but does not check its
cost. That real Pi answers `get_session_stats` with the session's total before the first prompt of a resumed
session is an assumption: `baseline()` swallows an error. If real Pi did not answer this way, every resumed Pi run
would count the session's earlier spend again (see Known limitations).

**Fix.**

- `run/budget.rs` (new): a per-run `Ledger`.
  - `carried` is the goal's spend when the run starts.
  - `base` is the engine's count read in `launch()` before the first message (Pi: the session's total so far; bridge:
    what the agent restored while loading the session, else none = 0).
  - `spent = max(spent, count − base)`.
  - The goal's total `carried + spent` is written as before (`CostUpdated`, SET semantics kept). The budget check
    moved here from `run/events.rs` unchanged in when it runs (message end, turn end).
- The caps act on the goal's measured total, checked when they were before (message end, turn end), with the same
  `PauseReason`s and `PauseNote::Spent`. They are not checked before the first message: a pause there would drop
  the run's opening message (a rework's failures, the human's notes since the last run, the notice of the human's
  edits), because those are keyed on the run that started.
- Unknown cost:
  - The first budget check in a run whose engine gives no number appends
    `CostUpdated { total_usd, unmeasured: Some(true) }`.
  - The mark is sticky on the goal (`goals.cost_unmeasured`, `GoalSummary.cost_unmeasured`): every later total is
    a lower bound.
  - `verify` no longer starts an automatic rework when the goal's spend is not all measured: a failed
    verification pauses `VerifyFailedLimit`, and the human picks one more rework or abandon (existing actions).
- Wall clock:
  - Each run's end records `RunEnded.ran_ms` (monotonic, sleep not counted), and the goal sums it
    (`goals.wall_ms`).
  - The watchdog compares `wall_ms + this run's elapsed` with `wall_minutes`. Its first look is now 30 s after the
    run starts (`interval_at`), where it was at the start. At the start, elapsed was 0, so nothing was lost before;
    now a goal already past its wall clock would be paused before its opening message was sent.
  - A run Tower's exit cut short gets `ran_ms` from its trace (its `RunStarted` to the newest event, before
    recovery writes anything), unless its end was already recorded.
  - "More time" (+30 minutes) now adds 30 minutes to the goal's total.
- ACP bridge: `get_session_stats` returns `cost: null` until the agent reports a USD amount, and a `usage_update`
  received while a saved session loads sets the count (the baseline) without emitting anything. If that load then
  fails, the count goes back to `null` (review round 1, `2481946`): the restored figure is not the new session's.
- Runs cut short (review round 1, `8778372`). The count used to be read only at a message or turn end, so a run
  stopped in the middle of a prompt added nothing and was not marked.
  - The ledger knows when a call to the model may be under way (`open`: set when a message is sent and at each
    `agent_start`/`turn_start`, cleared when the count is read at a message or turn end).
  - `stop_engine` (every pause, abandon and app quit) reads the count once after the abort, before the engine's
    input closes (2 s at most). What the engine counted is kept. A call under way that the engine did not price
    marks the spend unmeasured: the bridge says so (`costPending`); for an engine that does not say (Pi), the
    count must have grown since the last read.
  - The bridge's `costPending` is true while a prompt runs, and after a cancelled prompt unless the agent priced it
    after the cancel. Its `abort` now waits up to 2 s for the cancelled prompt to end, so a price the agent gives
    for it is counted.
  - Tower reads `costPending` only when a run stops (`b49ff2a`). At a message end a pending prompt is the next one:
    the bridge sends a queued note as soon as the prompt before it ends, and that prompt is priced when it ends.
    A cancelled prompt the agent did not price is still caught at the stop, also when its message end was read
    first.
  - An engine crash during a call marks the spend unmeasured (nothing can be read). Recovery after a forced quit
    marks it unmeasured for every run it closes: the ledger is gone, and nothing read the engine after the last
    count.
- `CostUpdated` was the only budget event, so no new event kinds. New optional fields:
  - `RunEnded.ran_ms?: u64`
  - `CostUpdated.unmeasured?: bool`
  - `GoalSummary.cost_unmeasured?: bool`

  Each is `#[serde(default, skip_serializing_if = "Option::is_none")]` and `#[ts(optional)]`.
- Store: migration 27, appended at the end of `MIGRATIONS`:
  `ALTER TABLE goals ADD COLUMN wall_ms INTEGER NOT NULL DEFAULT 0; ALTER TABLE goals ADD COLUMN cost_unmeasured INTEGER NOT NULL DEFAULT 0;`
  Projections:
  - `RunEnded` with `ran_ms` adds it to `wall_ms`.
  - `CostUpdated` sets `cost_usd` and ORs `cost_unmeasured`.
- Texts (Rust side, wording only, no new keys):
  - `pause_label(VerifyFailedLimit)` changed from "…no rework cycles are left" to "Verification failed; no
    automatic rework follows" (验证失败，不会自动返工).
  - `pause_label(WallClockCap)` now says "The goal passed its wall-clock cap" (超过目标的墙钟上限).
  - `PauseNote::RanPast` now says "Its runs together have passed {minutes} minutes" (各次运行合计已超过 {minutes} 分钟).

  The old wording would be false under the new rules. The doc on `Budget.wall_minutes` says it is the goal's cap.

## ADR drafts (for docs/15; numbers are the integrator's)

### ADR-A (recorded as ADR-246): the ACP trust gate decides by what runs, never by a title (F-035)

**背景。** ACP 的 `session/request_permission` 只保证 `toolCall` 有 `title`；`kind`、`rawInput`、`_meta` 由
适配器决定。旧闸门把标题或名字以 `tower/`、`tower:`、`tower__` 开头的请求都当成 Tower 自己的 MCP 工具放行，并且
不看 `kind` 和 `rawInput`。只按规范实现的适配器会用命令本身当标题，于是工作区里一个叫 `tower/read` 的脚本
可以借引擎自己的（没有沙箱的）shell 运行并被放行。

**决定。**

- 只有当请求的结构化名字（`_meta.<适配器>.toolName`、`name`、`tool`、`serverName` 加裸名）全部指向 Tower 的
  同一个工具时，才认作 Tower 的工具。接受的形式是 `mcp__tower__x`、`tower__x`，或写明 Tower 服务器的裸名。
- 标题永远不是工具名：它只是适配器显示的文字，可能由要运行的内容拼成。不带结构化名字的请求一律拒绝，
  不论标题是什么。Tower 固定的 Claude Code 适配器（0.97.0）在标题旁边带 `name`。
- `kind` 若有，必须与工具相符（`other`、`think` 不表态）。`rawInput` 若有，必须符合该工具的参数表
  （与 MCP 服务器的 schema 同源，由漂移测试守住）。
- `tower/x`、`tower:x` 在任何位置都不是工具名。

**备选。**

- **把这类请求一律转到普通 shell 闸门。** 落选：桥对引擎内置工具一律拒绝，"同一道闸门"就是拒绝。拒绝不了
  的是 Tower 自己的工具，它们本来就走 MCP 与 Tower 的沙箱。
- **只删掉前缀匹配。** 落选：Claude Code 的标题仍然可以伪造，`kind`、`rawInput` 与名字矛盾的请求仍会被放行。
- **标题恰好是 `mcp__tower__x` 且带齐参数时放行（第一版的做法）。** 落选（审查第 1 轮）：适配器可以从参数
  拼出标题（例如说明文字里的 `` `mcp__tower__bash` ``），这条路径仍能被绕过；而固定的适配器本来就带名字。

**后果。**

- 真实适配器给 MCP 工具的 `kind` 目前是 `other` 或缺省，因此不受影响。
- 只发标题、不发名字的适配器（若有）的 Tower 工具请求会被拒绝。0.97.0 带 `name` 这一点来自审查者对适配器
  源码的阅读，本工作包没有在本机重新核对，集成时应以真实适配器做一次冒烟测试。
- 改了参数名却没改 schema 的工具会被漂移测试拦下。
- Codex 等受限适配器的实际字段没有在真机上验证，只按规范和已知形态测试过。

### ADR-B (recorded as ADR-247): the budget belongs to the goal (F-039)

**背景。** 引擎报告的是一个不断累计的数：Pi 报的是会话总额（续接的会话包含之前的运行），ACP 桥报的是本进程
看到的花费。Tower 却把这个数直接写成目标的总花费，于是新会话、每次 ACP 运行都会把花费归零，硬上限和自动返工
看到的只是最后一次运行。引擎不报花费时记成 $0。墙钟上限按单次运行计，续跑一次就从零开始。

**决定。**

- 每次运行在发出第一条消息前记下引擎的数作为基线。目标的花费等于运行前已有的花费，加上该数此后的增长
  （只增不减）。
- 两个上限都作用于目标已测得的总额，检查时机不变（消息结束、轮次结束）。不在第一条消息之前检查：在那里暂停
  会丢掉这次运行的开场消息（返工的失败详情、人留下的话、人改动的提示）。
- 引擎从没给出数字的运行把目标标为"花费未全部测得"。这个标记不会撤销，此后的总额都只是下限。未测得的花费
  不能用来声称"在上限之内"：不会自动返工，交给人决定；人主动开始的运行照常进行，由墙钟上限兜底。
- 墙钟是各次运行单调时钟（不计睡眠）之和，用于上限判断。被 Tower 退出打断的运行，按其轨迹从开始到最后一条
  记录计时。
- 被中途停下的运行（审查第 1 轮）：停下时在关闭引擎输入前再读一次计数，已计入的保留。正在进行、引擎没有为其
  报价的模型调用，使目标标为"花费未全部测得"：ACP 桥用 `costPending` 说明（只在停下时读；消息结束时的待定
  调用是排队的下一条，结束时会报价）；不说明的引擎（Pi）以计数是否增长为准。引擎崩溃时若有调用在进行，同样标记；强制退出后的恢复一律标记。

**备选。**

- **未测得的花费直接暂停或拒绝运行。** 落选：不报花费的 ACP 代理将完全不能使用，而现有界面没有为此准备的
  状态和文字。
- **由桥把本进程的花费换算成目标总额，或在桥里累计。** 落选：桥不知道目标之前的花费，Pi 路径也需要同样的
  规则，规则应当只有一处。
- **把每次运行的花费存成单独事件，由投影求和。** 落选：`CostUpdated` 的 SET 语义、校准统计和界面都读同一个
  总额，换成增量会改动所有读取方。

**后果。**

- 目标花费在 Pi 与 ACP 两条路径上口径一致。
- 已超过上限的目标被人续跑时，仍要等到第一次检查才暂停：花费上限在 Pi 上是一次模型调用之后，在 ACP 上是一整轮
  提示之后；墙钟上限是运行开始 30 秒后（看门狗的第一次检查不在开始时，以免开场消息丢失）。
- 软上限一旦越过，人不提高它就会每次续跑都暂停（Pi 续接会话本来就是这样）。"再给 30 分钟"现在是给目标再加
  30 分钟。
- ACP 适配器若在续接时恢复了会话花费、却不在加载时报告，第一次报告会被整体计入，造成多算（偏向安全一侧）。
- Claude Code 适配器只在一次提示结束时报价：人在提示中途暂停（或引擎崩溃、Tower 被强制退出），这个目标就标为
  未全部测得，之后验证失败不再自动返工，除非适配器在取消后给出了价格。暂停因此要多等最多 2 秒。
- Pi 的无价模型报 $0，无法和免费的本地模型区分，因此不算"未测得"。

## Green runs (HEAD `352f1a9`, `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`)

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --no-fail-fast` (an earlier version of the fix commit, without the watchdog's first-tick change and the wall-clock test's third leg; that version has since been rewritten) | ok: lib 194 (includes `run::budget::tests::*`, 3); adversarial 8 (+1 ignored); budget 9; demo 1; evidence 62; evidence_scope 10; flow 50; identity 12; isolation 21; loopback_protocols 1; real_pi 2 (local Pi with a scripted model); perf_verify ignored |
| After the watchdog change, at `352f1a9`: `cargo test -p tower-supervisor --test budget` | ok, 9 passed, 76 s (the wall-clock test is the long one) |
| After the watchdog change: `--lib`, `--test flow`, `--test identity`, `--test evidence_scope`, `--test demo` | ok, 194 / 50 / 12 / 10 / 1 |
| `cargo test -p tower-store` | ok, 40 + 7 + 2 + 2 (includes `runs_add_up_on_the_goal_and_an_unmeasured_spend_stays_marked`) |
| `cargo test -p tower-core` | ok, 141 + 2 + 1 + 4 + 2 (regenerates `src/gen`; no diff after) |
| `node --test extensions/tower-goal/*.test.ts` | 42 pass, 0 fail |
| `cargo fmt --all --check` | ok |
| `cargo clippy -p tower-core/-p tower-store/-p tower-supervisor --all-targets -- -D warnings` | clean (each crate) |
| `tools/line-limit.sh` | ok (non-test lines: run/mod.rs 679, run/events.rs 685, run/budget.rs 145, acp.ts 713, policy.ts 720) |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| `pnpm --dir apps/desktop check` | ok |
| `pnpm --dir apps/desktop build && tools/bundle-budget.sh && tools/doc-numbers.sh` | ok; all interface JS 163665 bytes gzipped (unchanged, 175 left) |

A flake seen once: in the first full run (before the final change), `tests/demo.rs` `the_demo_runs_without_pi`
failed with "the demo asks a question first". It waits 10 s for the demo's first question while the rest of the
suite loads the machine. It passed alone (22 s) and in the final full run (37 s). The test is not changed by this
WP; the demo engine answers `get_session_stats`, so the baseline read adds one round trip before its first prompt.

Not run: `perf_verify` and the ignored `adversarial` case, which run by hand against a large repository or a real
model; both compile under `clippy --all-targets`. No e2e (no frontend change beyond generated types).

## Generated bindings and frontend

`apps/desktop/src/gen` was regenerated by `cargo test -p tower-core`; the change is type-only:

- `EventKind.ts`: `run_ended` gains `ran_ms?: number`, and `cost_updated` gains `unmeasured?: boolean`.
- `GoalSummary.ts`: gains `cost_unmeasured?: boolean`, with doc comments.
- `Budget.ts`: doc comment only.

`pnpm --dir apps/desktop check` passes. No other frontend file changed and no string was added; the JS bundle
does not change (types only).

## Persistence and compatibility

- Migration 27 (appended last in `MIGRATIONS`): two columns with defaults. Existing goals start with `wall_ms = 0`
  and `cost_unmeasured = 0`. Their earlier runs count for nothing on the wall clock, and their earlier ACP spend
  (recorded as `$0` or as a per-process figure) is not re-derived. A goal running across the upgrade gets its next
  run's baseline from the engine, so its Pi session is not counted twice.
- Older binaries ignore the optional fields. Events written before them read as `None`, and the projection then
  adds no time and sets no mark. Both directions are tested in tower-core.

## SECURITY.md rows to add

Checked by running a copy of `tools/security-tests.mjs` against a temporary copy of SECURITY.md with exactly these
rows appended (after review round 1). It printed "security tests: all 135 tests SECURITY.md names exist and CI runs
them": 118 existing entries plus 17 new ones, which are 16 test names and the file reference `tests/budget.rs`.
`tests/budget.rs` runs under CI's `cargo test --workspace`; the node tests are in `policy.test.ts` and
`sandboxfs.test.ts`, both on CI's `node --test` line.

| Property | Test |
|---|---|
| The ACP bridge and Tower's sandboxed file helper carry every record whole: a prompt, tool output, question, answer, hand-in or file path holding U+2028 or U+2029 reaches the other side intact, never split or dropped | extension `ACP bridge carries U+2028 and U+2029 through every channel intact`, `ACP bridge carries U+2028 from the agent's side intact`, `the inline helper takes a path holding U+2028 or U+2029 whole` |
| The ACP trust gate decides by what will run, never by a title: a request is Tower's only when the adapter's tool name dispatches to Tower's MCP server, and its kind and rawInput must fit that tool; a request that names no tool, or is titled or named like Tower's and runs something else, is refused and audited | extension `the trust gate refuses a request titled or named like Tower's whose kind or rawInput runs something else`, `ACP bridge refuses title-spoofed permission requests and audits each`, `the trust gate knows the arguments of every tool Tower's MCP server offers` |
| A goal's budget holds across its runs: measured spend and running time add up over every run, session and resume, also a run cut short by a pause, a crash or a quit; the hard and wall-clock caps stop the goal on the sum; and spend an engine did not price is never taken as under the cap | flow (`tests/budget.rs`) `two_acp_runs_whose_spend_passes_the_hard_cap_stop_the_goal`, `a_resume_does_not_reset_the_wall_clock`, `a_run_whose_engine_reports_no_cost_is_not_shown_as_measured`, `spend_that_was_not_measured_does_not_start_an_automatic_rework`, `a_new_pi_session_adds_to_the_goals_spend`, `a_run_paused_in_the_middle_of_its_prompt_is_not_shown_as_measured`, `what_the_engine_counted_before_a_pause_is_kept`, `an_engine_that_dies_in_the_middle_of_a_prompt_leaves_the_spend_unmeasured`, `a_run_cut_short_by_a_forced_quit_is_not_shown_as_measured`, `a_saved_session_that_does_not_load_does_not_hide_the_new_sessions_spend` |

The third row is a cost-control property more than a security one. The integrator may keep it in docs/17 only.

## CHANGELOG `[Unreleased]` lines

Under `### Fixed`:

- A prompt, tool output, question or answer containing the Unicode line or paragraph separator (U+2028/U+2029) no
  longer disappears between Tower and an ACP agent (Claude Code, Codex, Gemini CLI, OpenCode), and a file tool whose
  path contains one no longer times out.
- An ACP agent can no longer get its own shell command approved by naming or titling it like one of Tower's tools
  (`tower/read`, `tower:bash`, `tower__write`, `mcp__tower__bash`): the trust gate checks the tool's name and what
  the request runs, never its title.
- A goal's budget now covers all of its runs: spend adds up across runs, engine sessions and ACP restarts, including
  a run you paused, one that crashed and one cut short when Tower quit; the hard cap and the wall-clock cap hold
  across resumes and reworks.
- Spend that an engine did not report is no longer recorded as $0: the goal is marked as having unmeasured spend,
  and a failed verification then waits for you instead of starting an automatic rework. This applies to ACP engines
  that do not report a cost (in practice Codex and Gemini CLI), and to a Claude Code goal paused in the middle of a
  prompt, since Claude Code prices a prompt only when it ends.

## What docs/17 and README must say differently

- **docs/17, budget / caps** (where soft/hard caps and `wall_minutes` are described):
  - The caps apply to the goal, across all runs. Spend is the goal's sum (each run adds what the engine's count
    grew by since that run started), and the wall clock is the sum of the runs' monotonic time (sleep not counted).
  - The spend caps are checked at each message and turn end (for an ACP engine: at the end of each prompt), the
    wall clock every 30 s.
  - If any run's engine reported no cost, the goal's spend is a lower bound (`cost_unmeasured`), and no automatic
    rework follows a failed verification.
  - "More time" adds 30 minutes to the goal's total.
- **docs/17, the ACP bridge**:
  - Records are split on LF only (also in the inline sandboxed file helper, `sandboxfs.ts`).
  - The trust gate admits Tower's tools by name dispatch only (a request without a tool name is refused, whatever its
    title), and checks `kind` and `rawInput`.
  - `get_session_stats.cost` is `null` until the agent reports a USD cost; `costPending` says the count may leave out
    a prompt (one under way, or one cancelled without a price). `abort` waits up to 2 s for a cancelled prompt.
  - A cost reported while a saved session loads is the run's baseline; if the load fails it is dropped.
- **docs/17, budget, runs cut short**: a stop (pause, abandon, quit) reads the engine's count once after the abort.
  A model call under way that the engine did not price, an engine crash during a call, and every run recovered
  after a forced quit mark the spend unmeasured.
- **docs/17 code map**: `run/budget.rs` is new (the per-run ledger, the cap checks, run end with `ran_ms`).
- **README / README.zh-CN**: if the feature list says "budget per run" or "wall clock per run", change it to per
  goal in both. Nothing else they say is wrong.

## Known limitations

- **ACP over-count.** An ACP adapter that restores a session's cost on `session/load` without reporting it during
  the load, then reports the session total in its first `usage_update`, has that whole total added once. This is
  the safe direction for the caps.
- **Pi unpriced models.** A Pi model without prices reports $0, which cannot be told apart from a free local model.
  It is recorded as measured $0, not as unmeasured.
- **Sticky mark.** A run whose first budget check found no number keeps the goal marked unmeasured even if a later
  check in the same run is priced. This also errs on the safe side.
- **ACP caps act on whole prompts.** The ACP bridge emits `message_end` only when a prompt completes, so a cap is
  noticed at the end of the turn that passed it. A goal already over a cap that a human resumes (free-text answer,
  "one more rework") is paused at its first check: after one model call on Pi, and after one whole prompt on ACP.
  The wall-clock cap is checked 30 s after the start. A check before the first message was tried and dropped,
  because it lost the opening message (see Fix). A prompt cut short is no longer lost (review round 1): what the
  bridge counted is kept, and an unpriced rest marks the spend unmeasured.
- **A pause in the middle of an ACP prompt marks the goal (review round 1).** The Claude Code adapter prices a
  prompt only when it ends. Unless it prices a cancelled prompt within the 2 s the bridge waits, a pause, app quit
  or crash in the middle of a prompt marks the goal's spend unmeasured, and the mark is sticky: no automatic rework
  for that goal after it. Whether the pinned adapter (0.97.0) prices a cancelled prompt was not checked here.
- **Pi, a call cut short.** For Pi, which does not say whether its count is complete, a call under way at a stop
  counts as priced when Pi's count grew after the abort (an engine prices a call when it ends; Pi is assumed to
  record an aborted message with its usage). If the count did not grow, the spend is marked unmeasured. The fake Pi
  does not model an aborted message's price, so this path is covered by unit tests only.
- **Forced quit.** Recovery marks the spend unmeasured for every run it closes, also a Pi run that was only waiting
  on a question (nothing was in flight). A forced quit is rare; this errs on the safe side.
- **Stops take up to 2 s longer** when a prompt is under way on ACP (the bridge waits for the cancelled prompt),
  and the count read at a stop adds up to 2 s when the engine does not answer.
- **Baseline read failure.** If `get_session_stats` fails at the start of a run on a resumed Pi session, the
  baseline is 0 and the session's earlier spend is added again. This is an over-count, and it can trip a cap
  spuriously.
- **Recovered runs.** The wall-clock time of a run cut short by Tower quitting ends at the last event it recorded;
  time after that (for example an engine waiting on a question until the quit) is not counted.
- **Unmeasured runs keep going.** Such a run still proceeds when a human starts it. Only the wall-clock cap bounds
  it.
- **Pre-upgrade history.** Spend and time recorded before the upgrade are not re-derived (see Persistence).
- **CI time.** `a_resume_does_not_reset_the_wall_clock` waits on the real watchdog. It takes about 80 s (92 s on
  base) and asserts a pause within 48 s of the resume, where base would pause at about 90 s.

## Deferred

- **Mid-turn ACP check.** Run the budget check on `usage_update`, rather than only at the end of a prompt.
- **Calibration.** `CalibrationRow` averages `cost_usd` over goals and has no unknown state, so it should leave out
  goals marked `cost_unmeasured`.
- **UI.** Show unmeasured spend (see "For the integrator").

## For the integrator

- **Migration.** Migration 27 is appended last in `MIGRATIONS` (`crates/tower-store/src/schema.rs`). If another WP
  also appends one, renumber on merge and keep both.
- **Frontend (required, not optional; review round 1).** It now shows `cost_usd` as the goal's total. Spend that
  is not all measured is shown as `$0.00` or as the measured part, with nothing marking it as unknown.
  `GoalSummary.cost_unmeasured` is there for this. Unmeasured spend is common, not an edge case: every goal on an
  ACP engine that prices nothing (Codex, Gemini CLI), and every Claude Code goal paused in the middle of a prompt.
  A byte-neutral rendering could be a "≥" before the amount, or the existing "—"/unknown treatment if one exists.
  Any new string must fit the 175-byte budget.
- **Frontend strings now inaccurate (required).** `verify_failed_limit` now also shows after a failed verification
  with unmeasured spend, where "no reworks left" is false. Suggested replacements are the same length or shorter:

  | File | Key | Now | Suggested |
  |---|---|---|---|
  | `locales/en.ts` | `wall_clock_cap` | "Run time limit passed" | "Time limit passed" |
  | `locales/zh-CN.ts` | `wall_clock_cap` | "超过单次运行时长" | "超过目标时长上限" |
  | `locales/en.ts` | `verify_failed_limit` | "Verification failed, no reworks left" | "Verification failed, no auto rework" |
  | `locales/zh-CN.ts` | `verify_failed_limit` | "验证失败，返工次数用完" | "验证失败，不自动返工" |
  | `locales/en.later.ts` | `wallClock` | "Wall clock per run" | "Wall clock, all runs" (+2 bytes) |
  | `locales/zh-CN.later.ts` | `wallClock` | "单次运行墙钟" | "目标墙钟" |

  The ContractRail's elapsed bar reads `run_started_at`; it should add the goal's earlier runs. That needs `wall_ms`
  on the summary, which is not exposed now.
- **Rework rule.** `VerifyFailedLimit` is now also the pause after a failed verification when spend is not all
  measured. Its card's actions (one more rework, abandon) are the right ones.
- **F-035.** Two existing node assertions were tightened (a bare `mcp__tower__read` title, a `tower/read` name: now
  refused). If another WP's tests send a title-only Tower request, they must add the tool's arguments.
- **Fixtures.** `fake_acp.py` modes `u2028`, `probe_spoofs`, `idle`, `fail_then_fix`, `crash`, `hang` and the knobs
  `FAKE_ACP_COST`, `FAKE_ACP_COST_AT`, `FAKE_ACP_RESTORE`; `fake_pi.py` `PI_FAKE_SESSION_COST` and `ask_then_fail`.
  `fake_acp.py`'s default changed: it reports $0.01 per prompt at the prompt's end (the base fixture reported no
  cost). An ACP test of another WP that expects an automatic rework needs a priced engine (the default, or set
  `FAKE_ACP_COST`).
- **Behaviour change to call out.** ACP engines that price nothing (Codex, Gemini CLI in practice) no longer get an
  automatic rework after a failed verification; the goal pauses `VerifyFailedLimit` for the human. Pinned by
  `spend_that_was_not_measured_does_not_start_an_automatic_rework`.
- **Smoke test with the real adapter.** The trust gate now requires a tool name. That claude-agent-acp 0.97.0 sends
  `name` beside the title for a non-AIR client comes from the reviewer's reading of its source, not re-checked here.
  Run one Claude Code goal end to end before release; if Tower's tools are refused, the adapter's payload differs.
- **`end_run`.** It gained a `ran_ms` parameter. Inside a run, end it through `run::budget::end`; recovery passes
  `run::ran_ms_from_trace`.

## Review round 1

The reviewer's verdict was "fail": one major issue (F-039 only partly fixed) and four minor ones, plus two side
lists. Each is answered below. The sections above were corrected in place where they had become false (fixtures,
F-033, F-035 and its ADR, F-039's fix and ADR, known limitations, SECURITY rows, CHANGELOG, docs/17 notes and "For
the integrator").

Red was shown twice for each new test: against the code before this round (HEAD `49caf4d`, the tests committed
first) and with the checker's procedure on base `058de75` (the `SRC` list above, which now includes `sandboxfs.ts`).

### Issue 1 (major): a run cut short in the middle of a prompt — fixed

**Verdict: valid.** `check_budget` was the only reader of the engine's count, and it ran only at a message or turn
end. `stop_engine`, `on_exit` and recovery never read it, and `Ledger::unmeasured()` needed a read, so a cut run was
neither counted nor marked. On ACP the bridge emits `message_end` only when a prompt returns, and the Claude Code
adapter prices a prompt when it ends, so a pause in the middle of a prompt is the common case.

**Fix** (`8778372`; see F-039 "Runs cut short" above). The ledger tracks whether a call to the model may be under
way. A stop reads the count once after the abort and before the input closes: what the engine counted is kept, and
an unpriced call under way marks the spend unmeasured. The bridge reports `costPending` and gives a cancelled prompt
2 s to end with its price. An engine crash during a call, and every run recovery closes after a forced quit, mark
the spend unmeasured.

**Tests** (`tests/budget.rs`, commit `efa5ebb`):

| Test | Variant | Red before this round (HEAD `49caf4d`) | Red on base `058de75` |
|---|---|---|---|
| `a_run_paused_in_the_middle_of_its_prompt_is_not_shown_as_measured` | human pause while the prompt waits on a question; the adapter prices at prompt end (as Claude Code) | `cost_unmeasured` left: Null, right: true (`cost_usd: 0.0`) | same |
| `what_the_engine_counted_before_a_pause_is_kept` | the reviewer's probe: the adapter had reported $0.60 before the pause | `cost_usd: 0.0` after the pause (expected 0.6) | same |
| `an_engine_that_dies_in_the_middle_of_a_prompt_leaves_the_spend_unmeasured` | engine crash mid-prompt | `cost_unmeasured` left: Null, right: true | same |
| `a_run_cut_short_by_a_forced_quit_is_not_shown_as_measured` | Tower killed (runtime dropped, no shutdown), then restarted | `cost_unmeasured` left: Null, right: true | same |
| `a_cancelled_prompt_the_engine_priced_stays_measured` | control against over-marking: the adapter prices the cancelled prompt | red too: `cost_usd: 0.0` (expected 0.3): the cancelled prompt's price never reached the goal | same |
| `a_pi_run_paused_on_its_question_stays_measured` | control, Pi: paused on a question after its message ended, resumed, verification fails, automatic rework (run 3) | green (by design) | green |

Red excerpt (before this round; each panic also prints the whole summary, abridged here):

```
test a_run_cut_short_by_a_forced_quit_is_not_shown_as_measured ... FAILED
test a_cancelled_prompt_the_engine_priced_stays_measured ... FAILED
test a_run_paused_in_the_middle_of_its_prompt_is_not_shown_as_measured ... FAILED
test a_pi_run_paused_on_its_question_stays_measured ... ok
test an_engine_that_dies_in_the_middle_of_a_prompt_leaves_the_spend_unmeasured ... FAILED
test what_the_engine_counted_before_a_pause_is_kept ... FAILED
thread 'a_run_paused_in_the_middle_of_its_prompt_is_not_shown_as_measured' panicked at crates/tower-supervisor/tests/budget.rs:352:5:
    cost_usd: 0.0,
    cost_unmeasured: None,
  left: Null
 right: Bool(true)
thread 'what_the_engine_counted_before_a_pause_is_kept' panicked at crates/tower-supervisor/tests/budget.rs:370:5:
    cost_usd: 0.0,
    cost_unmeasured: None,
thread 'an_engine_that_dies_in_the_middle_of_a_prompt_leaves_the_spend_unmeasured' panicked at crates/tower-supervisor/tests/budget.rs:385:5:
  left: Null
 right: Bool(true)
thread 'a_run_cut_short_by_a_forced_quit_is_not_shown_as_measured' panicked at crates/tower-supervisor/tests/budget.rs:472:9:
  left: Null
 right: Bool(true)
thread 'a_cancelled_prompt_the_engine_priced_stays_measured' panicked at crates/tower-supervisor/tests/budget.rs:405:5:
    cost_usd: 0.0,
```

On base (checker procedure) the same six fail at the same assertions, with the same values (after `cargo fmt` the
later tests moved by 4 lines: 476, 409, 441), and the Pi control passes.

Unit tests added with the fix (inline): `run::budget::tests::a_call_cut_short_is_unknown_unless_the_engine_priced_it`,
`a_run_stopped_between_calls_stays_measured`, `an_engine_that_dies_during_a_call_leaves_it_unknown`. They cover
the Pi rule (a call under way counts as priced only if the count grew), which the fake Pi does not model.

**Not added, and why.**

- A separate `WallClockCap` or sentinel pause test. Every pause, abandon and app quit goes through the same
  `stop_engine`, which is where the fix reads the count. A wall-clock variant would wait 60 s or more on the real
  watchdog. The existing `a_resume_does_not_reset_the_wall_clock` still passes with the fix.
- An end-to-end "no automatic rework after a pause mid-prompt" test. The new tests show the mark is set. That a
  marked goal does not rework on its own is the rule `spend_that_was_not_measured_does_not_start_an_automatic_rework`
  already pins.
- The fixture's prompt-end pricing. `FAKE_ACP_COST_AT` defaults to `end` (as the real adapter), and `start` is kept
  for an adapter that reports while a prompt goes on.

### Issue 2 (minor): the fixture's default changed, and the evidence said it had not — fixed (docs and test)

**Verdict: valid.** `fake_acp.py` went from reporting no cost to $0.01 per prompt, and the existing ACP rework test
`evidence_scope::a_refused_tool_still_holds_the_snapshot_after_an_automatic_rework` keeps its premise only because
of that. The reviewer showed it pausing `VerifyFailedLimit` with the base default; that run was not repeated here.

**Done.**

- The "How red was checked" and "For the integrator" sections now say the default changed, and why.
- The two `evidence_scope` ACP tests set `FAKE_ACP_COST=0.01` explicitly (`bc47846`; 10 passed).
- The behaviour change is in the CHANGELOG line and in "For the integrator": unpriced ACP engines (Codex, Gemini
  CLI in practice) no longer get an automatic rework. `spend_that_was_not_measured_does_not_start_an_automatic_rework`
  pins it.
- The frontend follow-up (`cost_unmeasured` display, the `verify_failed_limit` and wall-clock labels) is now listed
  as required.

### Issue 3 (minor): the trust gate's title-only path — fixed

**Verdict: valid.** The reviewer's gate probe was re-run on this WP's `policy.ts` before the fix:

```
ALLOWED reviewer_probe - verified Tower MCP tool "mcp__tower__bash"
ALLOWED title_only_with_args - verified Tower MCP tool "mcp__tower__read"
ALLOWED named_0_97_shape - verified Tower MCP tool "mcp__tower__read"
```

`showsInput` matched only a value equal to the title or starting with it, so a description holding
`` `mcp__tower__bash` `` got past it. The brief and the audit both say a title is never enough.

The claim that claude-agent-acp 0.97.0 sends `name` beside the title was not re-checked here: the adapter's
source is not on this machine, and it was not downloaded. The fix does not depend on the claim. Base's own
`probe_builtins` already models Claude by `_meta.claudeCode.toolName`, and a title-only request is now refused
whoever sends it. "For the integrator" asks for one end-to-end smoke test with the real adapter.

**Fix** (`799dee4`). A request with no structured tool name is refused, whatever its title. `showsInput` and the
`complete` flag of `isTowerArgs` are gone. The doc comment, ADR-A (ADR-246), the SECURITY row and the docs/17 note are
corrected.

**Tests** (`915338f`):

- Three title-only requests were added to the refused list of `the trust gate refuses a request titled or named
  like Tower's whose kind or rawInput runs something else`: the reviewer's payload, a title with the tool's
  arguments, and a title with a command.
- The honest controls now use the named shape: `name` beside the title, kind `other`.
- `the ACP bridge allows Tower's tools once and refuses everything else` refuses a title with arguments and allows
  the named form.
- `fake_acp.py` `probe_spoofs` gains a title-only probe (refused and audited: 5 denials). Its `tower_read` is the
  named form.

Red before the fix:

```
✖ the ACP bridge allows Tower's tools once and refuses everything else
  AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
  +   optionId: 'a1',
  -   optionId: 'r1',
✖ the trust gate refuses a request titled or named like Tower's whose kind or rawInput runs something else
  AssertionError [ERR_ASSERTION]: a title made from what runs must be refused: verified Tower MCP tool "mcp__tower__bash"
✖ ACP bridge refuses title-spoofed permission requests and audits each
  AssertionError [ERR_ASSERTION]: title_args must be refused: {...,"title_args":{"outcome":"selected","optionId":"a1"},"tower_read":{"outcome":"selected","optionId":"a1"}}
ℹ pass 1
ℹ fail 3
```

On base (checker procedure) all four F-035 tests fail (`pass 0`, `fail 4`), each earlier than above: base's gate
already lets the round-0 spoofs through, so each test stops at its first case.

```
✖ the ACP bridge allows Tower's tools once and refuses everything else
  + actual - expected  +   optionId: 'a1',  -   optionId: 'r1',   (policy.test.ts:615)
✖ the trust gate refuses a request titled or named like Tower's whose kind or rawInput runs something else
  AssertionError [ERR_ASSERTION]: title tower/ over a shell must be refused: verified Tower MCP tool "tower/read"
✖ ACP bridge refuses title-spoofed permission requests and audits each
  AssertionError [ERR_ASSERTION]: title_path must be refused: {"title_path":{...,"optionId":"a1"},...,"title_args":{...,"optionId":"a1"},...}
✖ the trust gate knows the arguments of every tool Tower's MCP server offers
  + actual - expected  + undefined  - { ask_user: { required: [ 'question' ], ...
```

The drift guard fails there because `TOWER_TOOL_ARGS` does not exist on base. Green: `policy.test.ts` 37 pass, 0 fail. After the fix, the probe gives `refused`, `refused`,
`ALLOWED`.

### Issue 4 (minor): a failed `session/load` left its restored cost as the baseline — fixed

**Verdict: valid.** The catch in `startSession` reset `loading` and `sessionFile`, but not `cost`.

**Fix** (`2481946`): `cost = null` when the load fails.

**Test** (`efa5ebb`): `a_saved_session_that_does_not_load_does_not_hide_the_new_sessions_spend`. `fake_acp.py`
with `FAKE_ACP_LOAD=fail` and `FAKE_ACP_RESTORE=1.2` reports $1.20 for the saved session, then fails the load. The
new session spends $1.20 (two prompts at $0.60), so the goal must reach $2.40.

- Red with the issue 1 fix but without this one: `cost_usd: 1.2` at line 437 (run 2's spend counted as nothing).
- Red on base: `cost_usd: 1.2` at line 441. This is for a different reason: base wrote the process count as the
  goal's total.
- Green: ok, with the control `a_restored_acp_session_is_not_counted_twice`.

### Issue 5 (minor): the inline FS helper's readline — fixed

**Verdict: valid.** See "Review round 1: the inline FS helper" under F-033.

**Test** (`24496c7`, `sandboxfs.test.ts`): `the inline helper takes a path holding U+2028 or U+2029 whole`. It reads
a file whose name holds both characters, creates a directory and writes a file under such names, and checks that
the persistent helper (not the per-call fallback) answered. `requestTimeoutMs` is 3 s.

Red, both before this round and on base:

```
✖ the inline helper takes a path holding U+2028 or U+2029 whole (3995.331541ms)
  Error: cannot read /private/var/folders/.../tower-fs-u2028-KYJ66f/ws/a b c.txt: sandbox helper timed out after 3000 ms
```

Green (`a74d2ec`): `sandboxfs.test.ts` 6 pass, 0 fail.

### The reviewer's side lists

**Findings not actually fixed: F-039 (partial).** Fixed in this round (issue 1).

**Tests that would not fail without the fix.** These are not defects. Each was declared for what it is, and none
is counted as a reproduction:

- `a_resumed_pi_session_is_not_counted_twice`, `a_restored_acp_session_is_not_counted_twice` and
  `a_run_whose_engine_reports_its_cost_is_measured` are honest-use controls, which the method requires. The F-039
  table marks them "green on base by design". The ACP one is also mutation-checked: it fails with
  `cost_usd: 3.5999999999999996` when the bridge ignores the load-time `usage_update`. This round adds two more
  controls of the same kind (`a_pi_run_paused_on_its_question_stays_measured`, and
  `a_cancelled_prompt_the_engine_priced_stays_measured`, which is red on base anyway).
- The third leg of `a_resume_does_not_reset_the_wall_clock` guards the fix's own watchdog change (the first check
  30 s in). Without that change, a goal over its wall clock would be paused before its opening message was sent. It
  was mutation-checked, failing at the "run 3's opening message was sent" assertion, and is described as such above.
- `the trust gate knows the arguments of every tool Tower's MCP server offers` is a drift guard. The F-035 section
  already says it is red on base only because the table does not exist there, and that it does not reproduce the
  finding.

**Weakened tests.** None, as the reviewer found. The caveat about the fixture's default is answered in issue 2.

### Found after the round-1 fixes: a note queued behind a prompt marked the goal unmeasured — fixed

The issue 1 fix read the bridge's `costPending` at every message end. The bridge emits `message_end` and
`turn_end`, then in the same tick takes a queued note (a `steer` or `follow_up` sent while it was busy), sets
`costPending` and sends that note's prompt. Tower's `check_budget` for that message end reads the stats after
this, so it saw `costPending: true` and marked the spend lost. The mark is sticky, so any note sent to a busy ACP
run turned off automatic rework for the goal: the over-marking the controls were meant to rule out.

**Fix** (`b49ff2a`). `Ledger::observe` (message and turn ends) no longer reads `short`. `Ledger::stopped` marks the
spend lost when the bridge says `costPending` at the stop, whether or not a call was open, so a cancelled prompt
the agent did not price is caught also when its message end was read before the stop. Only `stop_engine` sends
`abort`, so every cut prompt goes through `stopped`. Pi is unchanged (it sends no `costPending`).

**Tests** (`69631ae`):

- `tests/budget.rs` `a_note_queued_behind_a_prompt_leaves_the_spend_measured`. A new `fake_acp.py` mode,
  `queued`, works in its first prompt until a gate file exists. The test sends a steer once the agent has logged
  (`"queued"`), opens the gate, and the second prompt writes `done.txt` and submits. Each prompt costs $0.30.
- Unit `run::budget::tests::a_prompt_already_sent_at_a_message_end_is_not_lost`: the same sequence on the ledger,
  plus two cases that must still mark: a stop in the middle of the queued prompt, and a cancelled prompt whose end
  was read before the stop.

Red (at `69631ae`, the tests committed first):

```
test a_note_queued_behind_a_prompt_leaves_the_spend_measured ... FAILED
thread 'a_note_queued_behind_a_prompt_leaves_the_spend_measured' panicked at crates/tower-supervisor/tests/budget.rs:435:5:
    state: InReview,
    cost_usd: 0.6,
    cost_unmeasured: Some(
        true,
    ),
  left: Bool(true)
 right: Null
test run::budget::tests::a_prompt_already_sent_at_a_message_end_is_not_lost ... FAILED
thread 'run::budget::tests::a_prompt_already_sent_at_a_message_end_is_not_lost' panicked at crates/tower-supervisor/src/run/budget.rs:335:9:
assertion failed: !l.unmeasured()
```

Not run on base `058de75`: the fault was in this round's own code, and base has neither the ledger nor
`costPending`. The red that counts is the one above, at the commit before the fix.

Green (`b49ff2a`): `run::budget` 7 passed; `tests/budget.rs` 17 passed (81 s), including every round-1 test and
both controls; `a_cancelled_prompt_the_engine_priced_stays_measured` still passes.

**Leftover processes.** After the `budget`, `demo` and `evidence_scope` runs, `pgrep -fl
'fake_acp.py|fake_pi.py|acp.ts'` showed no process from this worktree (the only match belonged to another
worktree's tests). The crash, hang, queued, mid-question pause and forced-quit tests leave nothing running.

### Green runs after round 1 (HEAD `bc47846`, `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3`)

Rerun at `b49ff2a`, after the queued-note fix:

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --lib` | ok, 198 passed (`run::budget::tests::*`, 7) |
| `cargo test -p tower-supervisor --test budget` | ok, 17 passed, 81 s |
| `cargo test -p tower-supervisor --test demo --test evidence_scope` | ok: demo 1 passed (34 s), evidence_scope 10 passed |
| `node --test extensions/tower-goal/*.test.ts` | 43 pass, 0 fail (no `.ts` changed since `bc47846`) |
| `cargo fmt -p tower-supervisor -- --check` | ok |
| `cargo clippy -p tower-supervisor --all-targets -- -D warnings` | clean |
| `tools/line-limit.sh` | ok (run/budget.rs 231 non-test lines) |
| `node tools/security-tests.mjs` | 118 on the tree; the proposed rows are unchanged (135 on the temporary copy) |

The earlier run at `bc47846`:

| Command | Result |
|---|---|
| `cargo test -p tower-supervisor --no-fail-fast` | lib 197 (with `run::budget::tests::*`, 6); adversarial 8 (+1 ignored); budget 16 (86 s); evidence 62; evidence_scope 10; flow 50; identity 12; isolation 21; loopback_protocols 1; perf_verify 1 ignored; real_pi 2. `demo` failed once: `the_demo_runs_without_pi` panicked "the demo asks a question first" (its 10 s window, the flake already recorded above) |
| `cargo test -p tower-supervisor --test demo`, alone, three times | ok 3/3 (18 s, 20 s, 13 s; machine load average 30 to 40). The test is unchanged; this round adds no I/O before the demo's first prompt |
| `cargo test -p tower-supervisor --test budget`, a second run (at `8778372`, before issues 2, 3 and 5) | ok, 16 passed, 82 s |
| `node --test extensions/tower-goal/*.test.ts` | 43 pass, 0 fail |
| `cargo fmt --all --check` | ok |
| `cargo clippy -p tower-supervisor --all-targets -- -D warnings` | clean (`tower-core` and `tower-store` are not touched in this round) |
| `tools/line-limit.sh` | ok (non-test lines: run/mod.rs 687, run/events.rs 697, run/budget.rs 234, acp.ts 749, policy.ts 701, sandboxfs.ts 583) |
| `node tools/security-tests.mjs` | 118 on the tree; 135 with the three proposed rows on a temporary copy |

Not run in this round: `pnpm --dir apps/desktop check`, the build, `bundle-budget.sh` and `doc-numbers.sh`.
Neither a frontend file nor `src/gen` changed this round (`git diff 49caf4d..HEAD` touches neither), so the JS
bundle is as measured above. `cargo test -p tower-core` and `-p tower-store` were not run either: neither crate
changed. No migration and no event or API type was added in this round: `costPending` is a field of the bridge's
`get_session_stats` reply, which Tower reads from JSON, and the mark reuses `CostUpdated.unmeasured`.

## Review round 2

This record was copied on 2026-11-28 from the review's output file (`batch2-result.json`, kept outside the
repository), after the final review's first round found no record of this review in the repository (FR-05 in
`../FINAL_REVIEW.md`). The reviewer's full text, with the commits of the fix stage it followed, is in
`batch2-review2.json`, entry `WP6a`. What follows summarises it; where a line says what happened later, that comes
from the repository at `2acbf06`, not from the review.

**Verdict:** pass, with four minor issues and one item under "findings not actually fixed".

**What it reviewed.** The review output keeps the stages in order (review, fix, review2, fix2, red). Round 2 ran
after the fix stage, whose last commit, `7c067a3`, is the branch head that `94ea54e` merged (its second parent).
`fix2` is empty, so nothing was committed on the branch after round 2. The review never names `7c067a3`, but its text
places it after the fix stage: it says the queued-note tests are red at `69631ae` and green at HEAD, so HEAD holds the
fix `b49ff2a`, and the evidence lines it quotes (this file, 528–531, the "Pi, a call cut short" paragraph) read so at
`7c067a3` and not at `9e695e3`.

**Round-1 fixes it checked again** (its "findings not actually fixed" entry): the six ACP tests for a run cut short
and for a failed `session/load` are red at `efa5ebb` and green at HEAD; the queued-note tests are red at `69631ae` and
green at HEAD; the three F-035 title-only policy tests fail with HEAD's tests on `49caf4d`'s `policy.ts`; the F-033
inline-helper test fails on `49caf4d`'s `sandboxfs.ts`. This covers round 1's issues on F-033 (issue 5), F-035
(issue 3) and F-039 (issues 1, 2 and 4).

**Issues, and what happened to them**

1. F-039, Pi only. A Pi call cut short by a pause, an abandon or a quit is counted at the partial usage Pi gives it,
   and the goal stays measured: Pi sends the aborted call's `message_end` before it answers `abort`, and `observe()`
   clears `open` before `Ledger::stopped` reads it. Shown with a patched fake Pi (`cost_unmeasured=null` with Pi's
   real order, `true` without the `message_end`). Not fixed: it is F-039's remainder in `../FINDINGS.md`. The "Pi, a
   call cut short" paragraph above, docs/17 §17.6 and SECURITY.md's budget row ("spend an engine did not price is
   never taken as under the cap") still state the rule as if it ran for Pi.
2. `budget::stopped` folds the engine's whole count when a pause or an abandon lands before the run's baseline is
   taken, so spend already counted is counted again (read, not run). Not fixed: F-039's remainder.
3. An ACP prompt that ends in an error without a Tower cancel leaves `costPending` false, so spend the adapter did
   not price reads as priced (read, not run). Not fixed: F-039's remainder.
4. Each stop now waits up to 2 s more on ACP, and `shutdown` pauses runs one at a time, so quitting with several ACP
   goals takes about 4 s longer per goal (read, not run). Not fixed. The per-stop delay is in "Known limitations"
   above and in docs/17 §17.6; that it adds up on quit is the serial shutdown of F-052 (RT-07), which is DEFERRED.

**Findings not actually fixed:** F-039, the Pi mid-call case only (issue 1). The reviewer says everything else in
round 1 was fixed and checked.

**Tests that would not fail without the fix:** the Pi branch of the unit test
`a_call_cut_short_is_unknown_unless_the_engine_priced_it` failed before the fix only because `Ledger::stopped` did
not exist, and the order of events it feeds is not the order real Pi sends; `a_pi_run_paused_on_its_question_stays_measured`
is a declared control; the fixer's three rejections in round 1 are justified.

**Weakened tests:** none found. The reviewer went through the round's test changes (title-only requests moved to the
refused list; the allowed cases gained a `name`, which the pinned adapter 0.97.0 sends beside the title, read in its
`renderer.js` and not run against it), checked the cached adapter's sha512, and ran at HEAD the whole
`cargo test -p tower-supervisor --no-fail-fast`, the node policy and sandboxfs tests (43/43), `tools/line-limit.sh`
and `node tools/security-tests.mjs` (118).
