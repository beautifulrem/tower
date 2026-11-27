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
| (this file) | docs: WP6a evidence |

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
  crates/tower-supervisor/src/verify/mod.rs extensions/tower-goal/acp.ts extensions/tower-goal/policy.ts"
git checkout 058de75 -- $SRC
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=3
cargo test -p tower-supervisor --test budget
node --test --test-name-pattern "U\+2028|trust gate|title-spoofed" extensions/tower-goal/policy.test.ts
git checkout HEAD -- $SRC
```

With the base `run/mod.rs`, the new `run/budget.rs` is not declared, so it is not compiled. The fixtures stay new:
`fake_acp.py` gains the modes `u2028`, `probe_spoofs`, `idle`, `fail_then_fix` and a `FAKE_ACP_COST` knob (default
`0.01`, `none` = never reports a cost); `fake_pi.py` gains `PI_FAKE_SESSION_COST=1` (cost summed over the session
file, as Pi does for a resumed session). Default behaviour of both fixtures is unchanged.

Result on base, with the final tests (outputs below, per finding):

- `cargo test -p tower-supervisor --test budget`: 3 passed (the three controls, green on base by design), 6 failed.
- `node --test --test-name-pattern "U\+2028|trust gate|title-spoofed" policy.test.ts`: 0 passed, 5 failed.
- The whole `policy.test.ts` on base: 30 passed, 7 failed. These are the 5 new tests and the 2 existing tests whose
  assertions were tightened by F-035: `the ACP bridge allows Tower's tools once and refuses everything else` and
  `ACP Trust Gate rejects built-in tools across Claude, Codex, Gemini CLI, and OpenCode formats`.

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

## F-035 — the trust gate accepts title prefixes and ignores kind and rawInput

**Cause.** `evaluatePermission` treated any request titled (or structurally named) `tower/<tool>`, `tower:<tool>`
or `tower__<tool>` as Tower's own MCP tool and never read `kind` or `rawInput`. A spec-only adapter titles its own
shell request with the command, so a workspace script named `tower/read`, run by the engine's own (unsandboxed)
shell, passed as Tower's read.

**Red tests** (`extensions/tower-goal/policy.test.ts`):

- `the trust gate refuses a request titled or named like Tower's whose kind or rawInput runs something else`:
  13 requests must be refused (title `tower/read` over an `execute` with an argv, `tower:bash`, `tower__write` over an
  edit, a bare `tower/read` title, Tower's name as a title with nothing about what runs, a title equal to the command
  or file that runs, `mcp__tower__read` with kind `execute`, a Tower name whose kind is `execute`/`delete` or whose
  rawInput is an argv, a path-form name, two names that disagree). Honest control in the same test: 9 requests as
  real adapters send them must still be allowed (Claude's `_meta.claudeCode.toolName`, Claude's title plus the
  tool's arguments, a command that mentions the tool's name, kind `other`, bash labelled `execute`, write labelled
  `edit`, `serverName` plus a bare name, `tower__submit`, Codex's `tower__read`).
- `ACP bridge refuses title-spoofed permission requests and audits each`: end to end through the bridge (mode
  `probe_spoofs`), four spoofs are answered `r1` and each emits `tower_trust_gate_denied`; Tower's read named by its
  title with its arguments is answered `a1`.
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
   that is not Tower's is refused; or, for an adapter that sends no name (Claude Code's), its title is exactly
   `mcp__tower__x` and its `rawInput` carries that tool's full required arguments, none of them the title itself;
2. its `kind`, if any, fits the tool: `execute` only for `bash`, `edit` for `write`/`edit`, `read` or `search` for
   `read`; `other` and `think` say nothing; anything else is refused;
3. its `rawInput`, if any, is that tool's arguments (`TOWER_TOOL_ARGS`, the MCP server's schemas, checked by the
   drift test): declared keys type-checked (a command is a string, never an argv), unknown keys tolerated.

The `tower/x` and `tower:x` forms are no tool names anywhere. Two earlier assertions were tightened: a bare
`mcp__tower__read` title with no arguments, and a `tower/read` name, are now refused (they were allowed).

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
  received while a saved session loads sets the count (the baseline) without emitting anything.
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

### ADR-A: the ACP trust gate decides by what runs, never by a title (F-035)

**背景。** ACP 的 `session/request_permission` 只保证 `toolCall` 有 `title`；`kind`、`rawInput`、`_meta` 由
适配器决定。旧闸门把标题或名字以 `tower/`、`tower:`、`tower__` 开头的请求都当成 Tower 自己的 MCP 工具放行，并且
不看 `kind` 和 `rawInput`。只按规范实现的适配器会用命令本身当标题，于是工作区里一个叫 `tower/read` 的脚本
可以借引擎自己的（没有沙箱的）shell 运行并被放行。

**决定。**

- 只有当请求的结构化名字（`_meta.<适配器>.toolName`、`name`、`tool`、`serverName` 加裸名）全部指向 Tower 的
  同一个工具时，才认作 Tower 的工具。接受的形式是 `mcp__tower__x`、`tower__x`，或写明 Tower 服务器的裸名。
- 不带名字的适配器（Claude Code）只在标题恰好是 `mcp__tower__x`，并且 `rawInput` 带齐该工具的必填参数、
  且没有一个参数等于标题时才认。
- `kind` 若有，必须与工具相符（`other`、`think` 不表态）。`rawInput` 若有，必须符合该工具的参数表
  （与 MCP 服务器的 schema 同源，由漂移测试守住）。
- `tower/x`、`tower:x` 在任何位置都不是工具名。

**备选。**

- **把这类请求一律转到普通 shell 闸门。** 落选：桥对引擎内置工具一律拒绝，"同一道闸门"就是拒绝。拒绝不了
  的是 Tower 自己的工具，它们本来就走 MCP 与 Tower 的沙箱。
- **只删掉前缀匹配。** 落选：Claude Code 的标题仍然可以伪造，`kind`、`rawInput` 与名字矛盾的请求仍会被放行。

**后果。**

- 真实适配器给 MCP 工具的 `kind` 目前是 `other` 或缺省，因此不受影响。
- 改了参数名却没改 schema 的工具会被漂移测试拦下。
- Codex 等受限适配器的实际字段没有在真机上验证，只按规范和已知形态测试过。

### ADR-B: the budget belongs to the goal (F-039)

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
rows appended. It printed "security tests: all 129 tests SECURITY.md names exist and CI runs them": 118 existing
entries plus 11 new ones, which are 10 test names and the file reference `tests/budget.rs`. `tests/budget.rs` runs
under CI's `cargo test --workspace`; the node tests are in `policy.test.ts`, which CI's `node --test` line runs.

| Property | Test |
|---|---|
| The ACP bridge carries every record whole: a prompt, tool output, question, answer or hand-in holding U+2028 or U+2029 reaches the other side intact, never split or dropped | extension `ACP bridge carries U+2028 and U+2029 through every channel intact`, `ACP bridge carries U+2028 from the agent's side intact` |
| The ACP trust gate decides by what will run, never by a title: a request is Tower's only when the adapter's tool name dispatches to Tower's MCP server (or Claude's exact `mcp__tower__x` title with that tool's arguments), and its kind and rawInput must fit that tool; anything titled or named like Tower's that runs something else is refused and audited | extension `the trust gate refuses a request titled or named like Tower's whose kind or rawInput runs something else`, `ACP bridge refuses title-spoofed permission requests and audits each`, `the trust gate knows the arguments of every tool Tower's MCP server offers` |
| A goal's budget holds across its runs: measured spend and running time add up over every run, session and resume, the hard and wall-clock caps stop the goal on the sum, and spend an engine did not price is never taken as under the cap | flow (`tests/budget.rs`) `two_acp_runs_whose_spend_passes_the_hard_cap_stop_the_goal`, `a_resume_does_not_reset_the_wall_clock`, `a_run_whose_engine_reports_no_cost_is_not_shown_as_measured`, `spend_that_was_not_measured_does_not_start_an_automatic_rework`, `a_new_pi_session_adds_to_the_goals_spend` |

The third row is a cost-control property more than a security one. The integrator may keep it in docs/17 only.

## CHANGELOG `[Unreleased]` lines

Under `### Fixed`:

- A prompt, tool output, question or answer containing the Unicode line or paragraph separator (U+2028/U+2029) no
  longer disappears between Tower and an ACP agent (Claude Code, Codex, Gemini CLI, OpenCode).
- An ACP agent can no longer get its own shell command approved by naming it like one of Tower's tools
  (`tower/read`, `tower:bash`, `tower__write`): the trust gate checks what the request runs, not its title.
- A goal's budget now covers all of its runs: spend adds up across runs, engine sessions and ACP restarts; the hard
  cap and the wall-clock cap hold across resumes and reworks.
- Spend that an engine did not report is no longer recorded as $0: the goal is marked as having unmeasured spend,
  and a failed verification then waits for you instead of starting an automatic rework.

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
  - Records are split on LF only.
  - The trust gate admits Tower's tools by name dispatch, or by Claude's exact `mcp__tower__x` title with the
    tool's arguments, and checks `kind` and `rawInput`.
  - `get_session_stats.cost` is `null` until the agent reports a USD cost.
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
  because it lost the opening message (see Fix).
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
- **Frontend.** It now shows `cost_usd` as the goal's total. Spend that is not all measured is shown as `$0.00` or
  as the measured part, with nothing marking it as unknown. `GoalSummary.cost_unmeasured` is there for this. A
  byte-neutral rendering could be a "≥" before the amount, or the existing "—"/unknown treatment if one exists. Any
  new string must fit the 175-byte budget.
- **Frontend strings now inaccurate.** Suggested replacements are the same length or shorter:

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
- **Fixtures.** `fake_acp.py` modes `u2028`, `probe_spoofs`, `idle`, `fail_then_fix` and `FAKE_ACP_COST`;
  `fake_pi.py` `PI_FAKE_SESSION_COST`. Defaults are unchanged.
- **`end_run`.** It gained a `ran_ms` parameter. Inside a run, end it through `run::budget::end`; recovery passes
  `run::ran_ms_from_trace`.
