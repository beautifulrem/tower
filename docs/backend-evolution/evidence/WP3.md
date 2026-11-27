# WP3 证据围栏：证据只在它被验证的范围内有效

分支 `wp/3-evidence`，基线 `36e00fe`，设计 ADR-242。发现 F-010、F-011、F-012、F-013、F-014、F-015 全部修复，没有延期的发现。

## 提交

| 提交 | 发现 | 标题 |
|---|---|---|
| `83671c0` | F-015 | fix: quote every line of the agent's summary in the seal and the PR body |
| `208409c` | F-010 | fix: bind verification evidence and acceptance to the contract version |
| `78c05c3` | F-011 | fix: bind a human criterion check to the snapshot it judged |
| `8d3d997` | F-012 | fix: count a pass only with the findings of the verification that produced it |
| `33ac801` | F-014 | fix: stop counting a verification's passes once a run starts after it |
| `007e1e4` | F-013 | fix: keep the flaky flag on the result and stop counting a red criterion's rerun pass |
| `3179672` | （测试） | test: write the store's flaky-projection result as a logged event |

迁移：只加一个，`crates/tower-store/src/schema.rs` 的第 26 号（`MIGRATIONS[25]`，数据库 `user_version` 26），放在数组末尾：

```sql
ALTER TABLE goals ADD COLUMN verified_version INTEGER;
ALTER TABLE criterion_results ADD COLUMN contract_version INTEGER;
ALTER TABLE criterion_results ADD COLUMN command TEXT;
ALTER TABLE criterion_results ADD COLUMN superseded INTEGER NOT NULL DEFAULT 0;
ALTER TABLE human_checks ADD COLUMN pin TEXT;
```

WP5 并行也加迁移；集成时若两边都占了 26，把后合入的一方顺延为 27（两条都只有 `ALTER TABLE ... ADD COLUMN`，与顺序无关）。

事件字段（全部可选，`#[serde(default, skip_serializing_if = "Option::is_none")]` + `#[ts(optional)]`，不新增事件类型；旧事件照常读取，缺版本即不属于当前合同）：

- `VerifyStarted.contract_version`、`VerifyFinished.contract_version`
- `CriterionResult.contract_version`、`CriterionResult.command`（只记录与展示，不参与计数）、`CriterionResult.flaky`
- `HumanCheck.pin`

## 复现方法

红色测试都在 crate 的 `tests/` 目录，只用基线已有的公开 API，事件以 JSON 写入（基线忽略未知字段），所以在基线源码上能编译。复现：

```sh
SRC=(crates/tower-core/src/event.rs crates/tower-store/src/events.rs crates/tower-store/src/goals.rs
     crates/tower-store/src/schema.rs crates/tower-store/src/summaries.rs crates/tower-supervisor/src/actions.rs
     crates/tower-supervisor/src/goal_contract.rs crates/tower-supervisor/src/pr.rs
     crates/tower-supervisor/src/verify/bench.rs crates/tower-supervisor/src/verify/bench/held_out.rs
     crates/tower-supervisor/src/verify/bench/source_only.rs crates/tower-supervisor/src/verify/mod.rs)
git checkout 36e00fe -- "${SRC[@]}"
cargo test -p tower-store --test evidence_scope
cargo test -p tower-supervisor --test evidence_scope --test evidence --no-fail-fast
git checkout HEAD -- "${SRC[@]}"
```

回退源码后 `cargo test -p tower-store --no-run` 与 `cargo test -p tower-supervisor --no-run` 都能编译（`3179672` 把 `tests/wal_and_ops.rs` 里唯一一处 `CriterionResult` 结构体字面量改成了 JSON 事件），所以按名字在包级别跑也可以，例如 `cargo test -p tower-store a_run_started_after_the_verification_makes_its_passes_stale`（基线上 FAILED，已核对）。测试夹具（`tests/fixtures/fake_pi.py` 的 `append`、`forge` 场景，`fake_acp.py` 的 `deny_once` 模式）属于测试文件，不回退。

最后一次红色运行（全部修复提交之后，按上面的方法回退源码；输出原样摘录）：

```
tower-store --test evidence_scope:  test result: FAILED. 0 passed; 6 failed
tower-supervisor --test evidence:   test result: FAILED. 11 passed; 2 failed
tower-supervisor --test evidence_scope: test result: FAILED. 0 passed; 6 failed
```

## F-010（DOM-01、RT-10、PST-03、VER-11）修订合同后沿用已验证状态

红色测试：
- `crates/tower-store/tests/evidence_scope.rs`：`an_amended_contract_does_not_inherit_the_verified_state_of_the_one_before`、`a_verification_of_the_contract_before_an_amendment_does_not_verify_the_amended_one`
- `crates/tower-supervisor/tests/evidence_scope.rs`：`amending_a_criterion_in_review_needs_verifying_again`、`a_criterion_added_after_verification_runs_before_accept_and_the_seal_names_the_contract`

红色输出：

```
thread 'an_amended_contract_does_not_inherit_the_verified_state_of_the_one_before' panicked at crates/tower-store/tests/evidence_scope.rs:82:5:
assertion `left == right` failed: C1 at version 2 never ran
  left: 1
 right: 0
thread 'a_verification_of_the_contract_before_an_amendment_does_not_verify_the_amended_one' panicked at crates/tower-store/tests/evidence_scope.rs:112:5:
assertion `left == right` failed
  left: 1
 right: 0
thread 'amending_a_criterion_in_review_needs_verifying_again' panicked at crates/tower-supervisor/tests/evidence_scope.rs:130:5:
assertion `left == right` failed: the amended C1 never ran
  left: 1
 right: 0
thread 'a_criterion_added_after_verification_runs_before_accept_and_the_seal_names_the_contract' panicked at crates/tower-supervisor/tests/evidence_scope.rs:149:39:
C2 never ran: "tower/g-0001-create-a-file"
```

（最后一条：修订后加了一条从未运行的 C2，验收仍然成功并返回了封存分支名。）

修复：
- 验证器在 `VerifyStarted`、每个 `CriterionResult`、`VerifyFinished` 上写入开始时读到的合同版本（`verify/mod.rs`、`bench.rs`、`bench/held_out.rs`），结果另记命令。
- 投影：`ContractRatified` 在版本变化时清除 `goals.verified_pin` 与新列 `verified_version`；`VerifyFinished` 只有在其版本等于 Goal 当前合同版本时才设置它们（验证进行中被修订的那次验证不算）。
- 读取：进度（`summaries.rs`）只计入版本等于当前版本的结果；详情（`goals.rs`）把版本不同的结果标为过期；`GoalSummary.verified_pin` 只在 `verified_version` 等于当前版本时给出。
- 验收（`actions.rs`）：所有合同都要求 `verified_version == contract.version`，有机器标准时还要求 `verified_pin == pin`；不满足时用已有的“再次验证”提示拒绝。
- 封存提交尾注增加 `Tower-Contract: v<n>`。

绿色：上面四个测试通过（见“测试运行”）。

## F-011（DOM-03）人工勾选不绑定快照

红色测试：
- `crates/tower-store/tests/evidence_scope.rs`：`a_human_check_counts_only_on_the_snapshot_it_was_made_on`
- `crates/tower-supervisor/tests/evidence_scope.rs`：`a_human_check_does_not_carry_over_to_a_new_snapshot`、`a_human_criterion_cannot_be_checked_while_the_agent_runs`

红色输出：

```
thread 'a_human_check_counts_only_on_the_snapshot_it_was_made_on' panicked at crates/tower-store/tests/evidence_scope.rs:126:5:
assertion `left == right` failed: checked on p1, not on p2
  left: 1
 right: 0
thread 'a_human_check_does_not_carry_over_to_a_new_snapshot' panicked at crates/tower-supervisor/tests/evidence_scope.rs:177:5:
H1 was checked on the snapshot before
thread 'a_human_criterion_cannot_be_checked_while_the_agent_runs' panicked at crates/tower-supervisor/tests/evidence_scope.rs:204:5:
a check while the agent runs: Ok(())
```

修复：`HumanCheck` 记录勾选时 Goal 的 pin（`goal_contract.rs`），投影写入 `human_checks.pin`；`Store::human_checks` 只返回已勾选且 pin 等于当前 pin 的标准，进度与详情都用它。Agent 运行中（状态 Running 或有活动运行）勾选被拒，用已有的“Agent 正在运行，先暂停”提示。

## F-012（VER-10、ENG-09）重新验证同一快照会忘掉上一次的动态 HIGH

红色测试：
- `crates/tower-store/tests/evidence_scope.rs`：`a_pass_counts_only_with_the_findings_of_the_verification_that_produced_it`
- `crates/tower-supervisor/tests/evidence_scope.rs`：`a_refused_tool_at_run_time_holds_the_verified_snapshot_and_a_second_verification_keeps_it`（ACP 假引擎请求一次被拒的内置工具，再完成工作；没有 node 时跳过）

红色输出：

```
thread 'a_pass_counts_only_with_the_findings_of_the_verification_that_produced_it' panicked at crates/tower-store/tests/evidence_scope.rs:143:5:
assertion `left == right` failed: A's pass is not B's evidence: Progress { verified: 1, observed: 0, machine: 1, human_done: 0, human: 1, not_evidence: None, qualified: None }
  left: 1
 right: 0
thread 'a_refused_tool_at_run_time_holds_the_verified_snapshot_and_a_second_verification_keeps_it' panicked at crates/tower-supervisor/tests/evidence_scope.rs:231:5:
GoalSummary {
    id: "G-0001",
    ...
    state: InReview,
        verified: 1,
        not_evidence: None,
    verified_pin: Some(
```

（第二条：运行期 `acp_unauthorized_tool` 是 HIGH，但验证只读自己时间窗里的发现，快照照样进入评审。）

修复：
- `criterion_results` 新列 `superseded`：`VerifyStarted` 把该 Goal 的所有结果标为被取代，新结果（`INSERT OR REPLACE`）重新为 0。被取代的结果在进度里不计、在详情里显示为过期，所以一次验证的通过只与同一次验证的发现一起计数。
- 新增 `Store::run_time_hits(goal)`：最近一次 `RunStarted` 到其后第一个 `VerifyStarted` 之间的 `SentinelHit`。验证器把它们并入本次验证的发现，再写入本次验证的时间窗（`verify/mod.rs`），所以运行期的 HIGH 进入第一次验证，重新验证同一快照时也带着。按位置取，不按哨兵名，重试也不重复。

## F-013（VER-04、R2 flaky-pass）flaky 标记从未落库；红变绿的标准重跑通过即算已验证

红色测试：
- `crates/tower-store/tests/evidence_scope.rs`：`a_flaky_pass_keeps_its_flag_through_the_verification`
- `crates/tower-supervisor/tests/evidence.rs`：`flaky_criterion_reruns_once_and_preserves_both_outputs_without_burning_rework`（SECURITY.md 表中的测试，名字不变，见下）、`a_red_criterion_that_passes_only_on_its_rerun_is_not_verified`

红色输出：

```
thread 'a_flaky_pass_keeps_its_flag_through_the_verification' panicked at crates/tower-store/tests/evidence_scope.rs:161:5:
assertion `left == right` failed: Some(CriterionResultView { pin: "fff", passed: true, ... flaky: None, ... })
  left: None
 right: Some(true)
thread 'flaky_criterion_reruns_once_and_preserves_both_outputs_without_burning_rework' panicked at crates/tower-supervisor/tests/evidence.rs:670:5:
assertion `left == right` failed: the result says it was flaky
  left: None
 right: Some(true)
thread 'a_red_criterion_that_passes_only_on_its_rerun_is_not_verified' panicked at crates/tower-supervisor/tests/evidence.rs:707:5:
assertion `left == right` failed: Progress { verified: 1, observed: 0, machine: 1, human_done: 0, human: 0, not_evidence: None, qualified: Some(Qualified { test_machinery: false, assertions_unchecked: true, flaky: false }) }
  left: (InReview, 1)
 right: (Paused, 0)
```

根因：验证器先追加 `CriterionFlaky`（投影对已有行 `UPDATE ... SET flaky = 1`），再追加它描述的 `CriterionResult`，后者的 `INSERT OR REPLACE` 把标记重置为 0。

修复：
- `CriterionResult` 带上可选的 `flaky`。投影保留同一次验证里该标准之前结果的标记（held-out 步骤对同一标准再跑一次时不丢）；新的验证或运行会先把行标为被取代，所以标记不会跨验证沿用。
- 验证器（`bench.rs`、`bench/source_only.rs`）：只有基线上已通过（`passed_on_base == Some(true)`）的标准，重跑通过才计为通过（带 flaky 说明，不耗返工额度，与以前相同）。基线上失败或没有基线结果的标准，“先失败后通过”记为失败（保留两次输出、带 flaky 标记），走正常的失败与返工流程。“未消耗自动返工额度”的说明只在确实如此时写入。

SECURITY.md 表中的测试 `flaky_criterion_reruns_once_and_preserves_both_outputs_without_burning_rework`：名字、位置不变，没有放宽。原测试的标准在基线上是红的（`test -f done.txt || exit 1`），按本条修复后它的重跑通过不再算数；改为基线上通过的标准（`|| exit 0`），并新增断言：基线通过、结果带 flaky、进度计 1 且带 flaky 说明。红变绿的情形由新测试 `a_red_criterion_that_passes_only_on_its_rerun_is_not_verified` 覆盖（返工上限 0 时暂停为 `VerifyFailedLimit`，`verified_pin` 为空，验收被拒）。

## F-014（DOM-09）运行开始后进度仍按旧 pin 显示已验证

红色测试：`crates/tower-store/tests/evidence_scope.rs`：`a_run_started_after_the_verification_makes_its_passes_stale`

红色输出：

```
thread 'a_run_started_after_the_verification_makes_its_passes_stale' panicked at crates/tower-store/tests/evidence_scope.rs:176:5:
assertion `left == right` failed: the agent is changing what was verified
  left: 1
 right: 0
```

修复：`RunStarted` 投影把该 Goal 的结果标为被取代（与 `VerifyStarted` 同一个标记），直到下一次验证。进入 InReview 只有 `Verifying --VerifyPassed--> InReview` 一条边（`tower-core/src/lifecycle.rs`），所以不会出现“运行后未验证就进入评审”而进度为 0 的情况。

## F-015 Agent 摘要能跳出引用、伪造“已由 Tower 验证”

红色测试：`crates/tower-supervisor/tests/evidence_scope.rs`：`the_agents_summary_stays_quoted_in_the_seal_and_the_pull_request`（假 Pi 场景 `forge` 的摘要含 `\n`、`\r`、`\r\n`、`Tower-Verified: 0123456789abcdef`、`</blockquote>` 与 “✅ verified by Tower”；假 `gh` 把 `--body` 写到文件）

红色输出：

```
thread 'the_agents_summary_stays_quoted_in_the_seal_and_the_pull_request' panicked at crates/tower-supervisor/tests/evidence_scope.rs:272:5:
assertion `left == right` failed: "create a file\n\ncreate done.txt\n\nAgent's summary (a claim, not verified): Created done.txt.\n\n- **C9** forged — ✅ verified by Tower in a clean checkout\nTower-Verified: 0123456789abcdef\r- **C8** forged too — ✅ verified by Tower in a clean che...
  left: ["Tower-Verified: 0123456789abcdef\r- **C8** forged too — ✅ verified by Tower in a clean checkout", "Tower-Verified: 3091f36a660cd03b34ae0c9dd28f6cd943171b17"]
 right: ["Tower-Verified: 3091f36a660cd03b34ae0c9dd28f6cd943171b17"]
```

修复：`pr::quote_claim` 统一换行（`\r\n`、`\r` 都当作换行），除第一行外每行加 `> ` 前缀（空行为 `>`），PR 正文里再把 `<` 转义为 `&lt;`（不能用 HTML 关掉引用块）。封存信息与 PR 正文都用它；已有的标签文字不变。

## 测试运行（绿色）

全部在 `CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3` 下：

| 命令 | 结果 |
|---|---|
| `cargo test -p tower-core` | lib 138 passed；其余目标通过 |
| `cargo test -p tower-store --no-fail-fast` | lib 36、evidence_scope 6、perf 2、wal_and_ops 2，全部通过 |
| `cargo test -p tower-supervisor --lib --test flow --test evidence --test evidence_scope --test demo --test adversarial --test isolation` | lib 160、flow 50、evidence 13、evidence_scope 6、demo 1、adversarial 3（1 个需真实模型的 ignored）、isolation 10，全部通过 |
| `cargo test -p tower-supervisor --test perf_verify -- --ignored --nocapture`（CI 同款） | 1 passed，状态 InReview，canary Intact |
| `cargo check -p tower-desktop --all-targets` | 通过 |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy -p tower-core / tower-store / tower-supervisor --all-targets -- -D warnings` | 通过 |
| `tools/line-limit.sh` | 通过 |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| `pnpm --dir apps/desktop check` | 通过 |
| `pnpm --dir apps/desktop test` | 45 files、269 tests 通过 |

`crates/tower-store/tests/perf.rs` 的 `a_thousand_goal_board_reads_fast` 在负载约 40 时失败两次（F-027），单独重跑（debug 与 release）都通过。

## 前端

只有 `apps/desktop/src/gen/EventKind.ts` 变了，由 `cargo test -p tower-core` 生成并已提交：`verify_started`、`criterion_result`、`verify_finished`、`human_check` 增加可选字段及其文档注释。只是类型，不进入打包产物，没有新增界面字符串。

## 建议加入 SECURITY.md 的行（集成时）

| 性质 | 测试 |
|---|---|
| 证据只对它被验证时的合同版本有效；修订合同清除已验证状态，验收要求再次验证；封存提交写入合同版本 | store（`tests/evidence_scope.rs`）`an_amended_contract_does_not_inherit_the_verified_state_of_the_one_before`、`a_verification_of_the_contract_before_an_amendment_does_not_verify_the_amended_one`；flow（`tests/evidence_scope.rs`）`amending_a_criterion_in_review_needs_verifying_again`、`a_criterion_added_after_verification_runs_before_accept_and_the_seal_names_the_contract` |
| 人工勾选只在勾选时的快照上有效，Agent 运行中不能勾选 | store `a_human_check_counts_only_on_the_snapshot_it_was_made_on`；flow `a_human_check_does_not_carry_over_to_a_new_snapshot`、`a_human_criterion_cannot_be_checked_while_the_agent_runs` |
| 一次验证的通过只与同一次验证的发现一起计数；运行期被拒的工具在重新验证后仍拦住快照 | store `a_pass_counts_only_with_the_findings_of_the_verification_that_produced_it`；flow `a_refused_tool_at_run_time_holds_the_verified_snapshot_and_a_second_verification_keeps_it` |
| flaky 标记随结果保存；基线上失败的标准只在重跑时通过不算已验证 | store `a_flaky_pass_keeps_its_flag_through_the_verification`；flow（`tests/evidence.rs`）`a_red_criterion_that_passes_only_on_its_rerun_is_not_verified` |
| 验证之后开始的运行使其通过不再计数 | store `a_run_started_after_the_verification_makes_its_passes_stale` |
| Agent 摘要在封存信息与 PR 正文里逐行引用，不能伪造 Tower 的行 | flow `the_agents_summary_stays_quoted_in_the_seal_and_the_pull_request` |

已有行 “A criterion whose base did not run keeps its canary; flaky visible criteria rerun once and preserve both outputs without burning rework” 必须补半句：“... without burning rework when the criterion passed on the base”，否则与 F-013 的行为不符。

## CHANGELOG `[Unreleased]`（英文，集成时写入）

- Fixed: amending a goal's contract after verification no longer keeps the old verified state; accepting asks you to verify again, and the sealed commit records the contract version (`Tower-Contract: v<n>`).
- Fixed: a human criterion's check now holds only for the snapshot it was made on, and cannot be made while the agent is running.
- Fixed: verifying the same snapshot again no longer forgets the previous verification's high-severity findings, including a tool the agent was refused while it ran.
- Fixed: a criterion that passes only on its automatic rerun is now marked flaky; if it failed on the base, that pass no longer counts as verified.
- Fixed: progress no longer counts the last verification's passes once the agent starts another run.
- Fixed: the agent's summary is quoted line by line in the sealed commit message and the pull request body, so it cannot add lines that look like Tower's.
- Changed: goals verified, or human criteria checked, before this version need verifying (and checking) again before they can be accepted.

## docs/17 与 README（集成时）

- `docs/17-implementation.md` 第 9 步“验收”：改为“要求当前快照在当前合同版本下已通过验证、人工标准已在当前快照上勾选、工作区自验证后没有变化”；补一句修订合同后需再次验证，封存提交带 `Tower-Goal` 与 `Tower-Contract: v<n>` 尾注，Agent 摘要逐行引用。
- `docs/17` 验证一节：flaky 重跑只在基线已通过的标准上算通过；运行期的哨兵发现并入随后的验证；结果按“合同版本 + 本次验证”计数（运行开始或新验证开始即过期）。
- `docs/17` 已知局限：升级后旧数据库里已验证的 Goal 需再次验证、人工标准需重新勾选（迁移 26）。
- README 两版：若描述验收条件，同步“当前合同版本”与“当前快照上勾选”；没有描述则不用改。设计文档 `docs/04`、`docs/06`、`docs/10` 早已写了 `Tower-Contract` 尾注，无需改。

## 已知局限

1. 运行期发现的归属按位置：最近一次 `RunStarted` 到其后第一个 `VerifyStarted`。若那次验证失败并自动返工，下一次运行后的验证不再带上一次运行的发现（它已显示在失败的那次验证里，也在轨迹中，但不会在最终快照上再拦一次）。
2. 升级前已验证的 Goal（`verified_version` 为空）和已勾选的人工标准（`pin` 为空）在升级后都不算数，需要再次验证、重新勾选（ADR-242 的有意后果）。`goals.verified_pin` 列本身未被迁移清除，只是读取处按版本过滤；用它的其他读取（如“验证后的编辑”时间线）仍会看到旧值。
3. 人工勾选绑定 pin，不绑定合同版本：只改了人工标准文字的修订，在同一快照上重新验证后，原勾选仍有效。
4. 修订合同不会自动开始验证；验收会被拒并提示再次验证，需要用户触发。
5. 金丝雀、仅源码复跑、look 证据等其他验证产物仍只按 pin 记录，没有合同版本；它们只在有当前结果时才影响计数，方向是更保守（金丝雀被篡改使结果不算证据）。
6. 基线上失败的标准“先失败后通过”记为失败时，没有专门的说明文字（本工作包不新增用户可见字符串）；结果输出保留两次尝试，轨迹里有 `CriterionFlaky`（“首次失败、复跑通过”），返工提示带合并后的输出。没有基线结果（基线没跑成）的标准同样不计重跑通过，比“红变绿”更严。
7. F-015 只处理封存信息与 PR 正文这两个出站位置。应用内（评审收件箱正文、Goal 页、远程页）仍以纯文本显示摘要，并已标为 Agent 的声明，未改。封存信息与 PR 正文里出现的其他文字是标题、意图与标准标题，来自人批准的合同，原样插入；多行的标准标题（例如人批准了一份由模型起草的合同）仍可能在 PR 正文里排出像 Tower 标记的行。出站内容里没有其他 Agent 文字（未确认的假设只写进轨迹备注，不进封存信息）。
8. 升级前已验收、已合入或已归档的 Goal，结果没有合同版本，升级后在历史里显示为 0 条已验证（只影响显示，不影响已写出的提交）。ADR-242 的“升级后需再次验证”只覆盖还没验收的 Goal；为旧结果补版本等于替它们声称一个不知道的事实，所以没有回填。
9. F-014 的残留：`RunStarted` 之后进度不再计入旧的通过，但 `GoalSummary.verified_pin` 要到下一次验证结束才变，远程页（`remote.html` 第 588 行）的已验证标记只看 `!not_evidence && machine > 0 && verified_pin`，运行期间仍会画出来。桌面界面按进度显示，不受影响。
10. 只有人工标准的 Goal 验收时不比较 `verified_pin`；它靠两点：人工勾选只对 `rec.pin` 有效，验收时现场快照必须等于 `rec.pin`。所以工作区漂移或 pin 变化后，旧勾选不能用于封存（已核对 `actions.rs` 的验收流程）。

## 延期

无。ROADMAP 中 WP3 一行列出的“封闭判定格”“工具链指纹进入证据键”“in-toto 证明包”本来就不在本工作包范围。
