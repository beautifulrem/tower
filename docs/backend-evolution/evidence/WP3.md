# WP3 证据围栏：证据只在它被验证的范围内有效

分支 `wp/3-evidence`，基线 `41f6658`，设计 ADR-242。发现 F-010、F-011、F-012、F-013、F-014、F-015 全部修复，没有延期的发现。独立评审之后又修了 4 条评审意见，另有 3 条评审意见延期或不改，见文末“评审轮”。

## 提交

| 提交 | 发现 | 标题 |
|---|---|---|
| `d701ae7` | F-015 | fix: quote every line of the agent's summary in the seal and the PR body |
| `5abff8b` | F-010 | fix: bind verification evidence and acceptance to the contract version |
| `1e8485c` | F-011 | fix: bind a human criterion check to the snapshot it judged |
| `a634552` | F-012 | fix: count a pass only with the findings of the verification that produced it |
| `13891e2` | F-014 | fix: stop counting a verification's passes once a run starts after it |
| `b78b1e6` | F-013 | fix: keep the flaky flag on the result and stop counting a red criterion's rerun pass |
| `b39920b` | （测试） | test: write the store's flaky-projection result as a logged event |

迁移：只加一个，`crates/tower-store/src/schema.rs` 的第 26 号（`MIGRATIONS[25]`，数据库 `user_version` 26），放在数组末尾：

```sql
ALTER TABLE goals ADD COLUMN verified_version INTEGER;
ALTER TABLE criterion_results ADD COLUMN contract_version INTEGER;
ALTER TABLE criterion_results ADD COLUMN command TEXT;
ALTER TABLE criterion_results ADD COLUMN superseded INTEGER NOT NULL DEFAULT 0;
ALTER TABLE human_checks ADD COLUMN pin TEXT;
ALTER TABLE human_checks ADD COLUMN contract_version INTEGER;  -- 评审轮加入
```

WP5 并行也加迁移；集成时若两边都占了 26，把后合入的一方顺延为 27（两条都只有 `ALTER TABLE ... ADD COLUMN`，与顺序无关）。

事件字段（全部可选，`#[serde(default, skip_serializing_if = "Option::is_none")]` + `#[ts(optional)]`，不新增事件类型；旧事件照常读取，缺版本即不属于当前合同）：

- `VerifyStarted.contract_version`、`VerifyFinished.contract_version`
- `CriterionResult.contract_version`、`CriterionResult.command`（只记录与展示，不参与计数）、`CriterionResult.flaky`
- `HumanCheck.pin`、`HumanCheck.contract_version`（后者为评审轮加入）

## 复现方法

红色测试都在 crate 的 `tests/` 目录，只用基线已有的公开 API，事件以 JSON 写入（基线忽略未知字段），所以在基线源码上能编译。复现：

```sh
SRC=(crates/tower-core/src/event.rs crates/tower-store/src/events.rs crates/tower-store/src/goals.rs
     crates/tower-store/src/schema.rs crates/tower-store/src/summaries.rs crates/tower-supervisor/src/actions.rs
     crates/tower-supervisor/src/goal_contract.rs crates/tower-supervisor/src/pr.rs
     crates/tower-supervisor/src/verify/bench.rs crates/tower-supervisor/src/verify/bench/held_out.rs
     crates/tower-supervisor/src/verify/bench/source_only.rs crates/tower-supervisor/src/verify/mod.rs)
git checkout 41f6658 -- "${SRC[@]}"
cargo test -p tower-store --test evidence_scope
cargo test -p tower-supervisor --test evidence_scope --test evidence --no-fail-fast
git checkout HEAD -- "${SRC[@]}"
```

回退源码后 `cargo test -p tower-store --no-run` 与 `cargo test -p tower-supervisor --no-run` 都能编译（`b39920b` 把 `tests/wal_and_ops.rs` 里唯一一处 `CriterionResult` 结构体字面量改成了 JSON 事件），所以按名字在包级别跑也可以，例如 `cargo test -p tower-store a_run_started_after_the_verification_makes_its_passes_stale`（基线上 FAILED，已核对）。测试夹具（`tests/fixtures/fake_pi.py` 的 `append`、`forge` 场景，`fake_acp.py` 的 `deny_once` 模式）属于测试文件，不回退。

最后一次红色运行（全部修复提交之后，按上面的方法回退源码；输出原样摘录）：

```
tower-store --test evidence_scope:  test result: FAILED. 0 passed; 6 failed
tower-supervisor --test evidence:   test result: FAILED. 11 passed; 2 failed
tower-supervisor --test evidence_scope: test result: FAILED. 0 passed; 6 failed
```

评审轮之后同样回退、不加过滤重跑这三个测试文件（已含评审轮的测试，以及本轮改动过的两个首轮测试）：

```
tower-store --test evidence_scope:  test result: FAILED. 0 passed; 7 failed
tower-supervisor --test evidence:   test result: FAILED. 11 passed; 2 failed
tower-supervisor --test evidence_scope: test result: FAILED. 0 passed; 10 failed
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

1. ~~运行期发现的归属按位置：最近一次 `RunStarted` 到其后第一个 `VerifyStarted`。~~ 评审轮已修复（评审 1）：这条局限的说法不成立，自动返工时那次失败的验证不暂停，人看不到它；继续、要求修改、CI 修复同样丢失。见“评审轮”。
2. 升级前已验证的 Goal（`verified_version` 为空）和已勾选的人工标准（`pin` 为空）在升级后都不算数，需要再次验证、重新勾选（ADR-242 的有意后果）。`goals.verified_pin` 列本身未被迁移清除，只是读取处按版本过滤；用它的其他读取（如“验证后的编辑”时间线）仍会看到旧值。
3. ~~人工勾选绑定 pin，不绑定合同版本。~~ 评审轮已修复（评审 2）：勾选同时绑定 pin 与合同版本。
4. 修订合同不会自动开始验证；验收会被拒并提示再次验证，需要用户触发。
5. 金丝雀、仅源码复跑、look 证据等其他验证产物仍只按 pin 记录，没有合同版本；它们只在有当前结果时才影响计数，方向是更保守（金丝雀被篡改使结果不算证据）。
6. 基线上失败的标准“先失败后通过”记为失败时，没有专门的说明文字（本工作包不新增用户可见字符串）；结果输出保留两次尝试，轨迹里有 `CriterionFlaky`（“首次失败、复跑通过”），返工提示带合并后的输出。没有基线结果（基线没跑成）的标准同样不计重跑通过，比“红变绿”更严。
7. F-015 只处理封存信息与 PR 正文这两个出站位置。应用内（评审收件箱正文、Goal 页、远程页）仍以纯文本显示摘要，并已标为 Agent 的声明，未改。封存信息与 PR 正文里出现的其他文字是标题、意图与标准标题，来自人批准的合同，原样插入；多行的标准标题（例如人批准了一份由模型起草的合同）仍可能在 PR 正文里排出像 Tower 标记的行。出站内容里没有其他 Agent 文字（未确认的假设只写进轨迹备注，不进封存信息）。
8. 评审轮已部分修复（评审 5）：升级前已验收、已合入的 Goal 按当时的记录显示。仍适用于已归档的 Goal：升级前已验收、后来归档的，结果没有合同版本，在历史里显示为 0 条已验证（只影响显示，不影响已写出的提交；归档的 Goal 本来不画封存章）。ADR-242 的“升级后需再次验证”只覆盖还没验收的 Goal；为旧结果补版本等于替它们声称一个不知道的事实，所以没有回填。
9. F-014 的残留：`RunStarted` 之后进度不再计入旧的通过，但 `GoalSummary.verified_pin` 要到下一次验证结束才变，远程页（`remote.html` 第 588 行）的已验证标记只看 `!not_evidence && machine > 0 && verified_pin`，运行期间仍会画出来。桌面界面按进度显示，不受影响。
10. 只有人工标准的 Goal 验收时不比较 `verified_pin`；它靠两点：人工勾选只对 `rec.pin` 有效，验收时现场快照必须等于 `rec.pin`。所以工作区漂移或 pin 变化后，旧勾选不能用于封存（已核对 `actions.rs` 的验收流程）。

## 延期

发现层面无。评审轮有 3 条评审意见延期或不改（评审 3、6、7），见“评审轮”。ROADMAP 中 WP3 一行列出的“封闭判定格”“工具链指纹进入证据键”“in-toto 证明包”本来就不在本工作包范围。

## 评审轮（独立评审之后）

评审结论为 fail，列出 1 条 major、6 条 minor。逐条核对代码后：4 条有效并已修复（先写失败的测试，再修），3 条有效但不在本轮修改（理由见各条）。

| 提交 | 评审条目 | 标题 |
|---|---|---|
| `de98388` | 1（major，F-012 的 ENG-09 一半） | fix: carry a run's refused-tool finding to every verification until review |
| `590429f` | 2（F-011） | fix: bind a human criterion check to the contract version it judged |
| `fde55c7` | 4（F-010，DOM-01 记录的 “also”） | fix: name the sentinel findings a human overrode in the sealed commit |
| `5ef38d2` | 5（升级后的显示） | fix: show goals accepted before contract versions as they were accepted |

本轮的红色都对评审前的 HEAD（`ea94f1f`）跑出；流程测试与 store 集成测试另外按“复现方法”回退到 `41f6658` 复核（见本节末“基线复核”）。

### 评审 1（major）F-012 的 ENG-09 一半：再有一次运行，运行期 HIGH 就丢失。有效，已修复

核对：成立。`run_time_hits` 只取最近一次 `RunStarted` 到其后第一个 `VerifyStarted` 之间的命中。在快照被验证之前，下列路径都会再追加一次 `RunStarted`：失败后的自动返工（`verify/mod.rs` 的 `Outcome::Failed`）、暂停后继续（`control::resume`，AppQuit 的 continue 也在内）、要求修改、CI 修复。自动返工时，失败的那次验证不暂停，HIGH 只写进了返工提示。人看不到它，所以原局限 1 说的“已显示在失败的那次验证里”不成立。Agent 被告知工具被拒后，可以先故意交付一次失败的工作，借此把这条命中洗掉。

红色测试：
- `crates/tower-supervisor/tests/evidence_scope.rs`：
  - `a_refused_tool_still_holds_the_snapshot_after_an_automatic_rework`：假 ACP 模式 `deny_then_fail`。第 1 次运行请求一次被拒的 Bash，然后交付会失败的工作；自动返工的第 2 次运行完成工作。修复后测试继续：人选“我已确认，进入评审”，再验证同一快照，结果是 InReview，不再拦（断言了）。
  - `a_refused_tool_still_holds_the_snapshot_after_a_pause_and_resume`：假 ACP 模式 `deny_then_ask`。被拒后提问并等待；人暂停再继续，第 2 次运行完成工作。
  - 两条都先断言轨迹里确有 `acp_unauthorized_tool`，所以红色不是因为假引擎没有触发。
- `crates/tower-store/src/events.rs` 内联：`a_runs_own_findings_follow_its_work_until_the_goal_goes_to_review`。事件序列依次是：运行 1 的命中、继续、失败的验证（含它写的副本）、返工、再次验证、进入评审，用来检查去重和截止点。它调用的 `run_time_hits` 在基线上不存在，所以只能对评审前的实现显示红色：我把函数体换回评审前的实现跑了一次，再换回修复版。

红色输出（评审前的源码）：

```
thread 'a_refused_tool_still_holds_the_snapshot_after_a_pause_and_resume' panicked at crates/tower-supervisor/tests/evidence_scope.rs:281:5:
    state: InReview,
    run_no: 2,
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
thread 'a_refused_tool_still_holds_the_snapshot_after_an_automatic_rework' panicked at crates/tower-supervisor/tests/evidence_scope.rs:281:5:
    state: InReview,
    run_no: 2,
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
thread 'events::tests::a_runs_own_findings_follow_its_work_until_the_goal_goes_to_review' panicked at crates/tower-store/src/events.rs:539:9:
assertion `left == right` failed: a resume is not a verification
  left: []
 right: ["run 1"]
```

修复（`crates/tower-store/src/events.rs`）：`run_time_hits` 现在读 Goal 最近一次进入 InReview 之后（以 `state_changed` 的 `to = in_review` 为界）的 `sentinel_hit`，条件是命中之前最近的 `run_started` 晚于最近的 `verify_started`，也就是写下它时最近开始的是一次运行、不是一次验证。验证自己写的副本都在它的 `verify_started` 之后，所以不会再读到，不会重复。`verify()` 照旧把这些命中并入本次验证的发现。

为什么以进入评审为界：进入 InReview 只有 `Verifying --VerifyPassed--> InReview` 一条边（`tower-core/src/lifecycle.rs`）。代码里只有三处触发它：`verify/mod.rs` 的两处都要求 `high_titles(&hits)` 为空，`actions.rs` 的第三处是人在 SentinelHigh 暂停里选了 `OverrideSentinel`。所以截止点之前的运行期 HIGH，要么拦住过一次验证并被人覆盖，要么根本没有。

行为后果（更保守）：人在 SentinelHigh 暂停里选“让 Agent 重做”（SentinelRework），不算放行运行期命中，下一次验证会再拦一次，直到人覆盖。按差异得出的命中本来就是这样：每次验证都从累计差异重新得出。

### 评审 2（minor）人工勾选不绑定合同版本。有效，已修复

核对：成立。`human_checks` 只比较 pin，`ContractRatified` 不动 `human_checks`。改写人工标准的文字，或删掉 H1、再加一条沿用 H1 编号的新标准（PST-03），旧勾选都还在。ADR-242 要求修订后重新验证，而同一快照重新验证后 pin 通常不变，所以验收会凭一份针对另一段文字的判断通过。章程的不变量写的是“快照、合同修订、验证器、环境”，只绑 pin 不够。

红色测试：
- `crates/tower-store/tests/evidence_scope.rs`：`a_human_check_counts_only_for_the_contract_version_it_was_made_on`（事件以 JSON 写入，在基线上能编译）
- `crates/tower-supervisor/tests/evidence_scope.rs`：`rewording_a_human_criterion_needs_checking_it_again`

红色输出：

```
thread 'a_human_check_counts_only_for_the_contract_version_it_was_made_on' panicked at crates/tower-store/tests/evidence_scope.rs:146:5:
assertion `left == right` failed: H1 at version 2 is another judgement
  left: 1
 right: 0
thread 'rewording_a_human_criterion_needs_checking_it_again' panicked at crates/tower-supervisor/tests/evidence_scope.rs:218:5:
assertion `left == right` failed: H1 as reworded was never judged
  left: 1
 right: 0
```

修复：`HumanCheck` 增加可选的 `contract_version`（`#[serde(default, skip_serializing_if = "Option::is_none")]`、`#[ts(optional)]`）。`Supervisor::human_check` 与 `Store::set_human_check` 写入当时的合同版本，投影写入 `human_checks.contract_version`。这一列加进了尚未发布的迁移 26，没有新开迁移。勾选只在 pin 与合同版本都等于当前值时计数。规则与机器结果相同：任何修订都要求重新判断（ADR-242 不逐条比较的理由同样适用于人工判断，意图或范围的修改也可能改变判断）。

已有测试的调整（没有放宽）：
- `a_human_check_counts_only_on_the_snapshot_it_was_made_on` 的 JSON 事件补上 `contract_version: 1`，即现在 Tower 写的样子。基线忽略这个字段，仍然是红的。
- `a_criterion_added_after_verification_runs_before_accept_and_the_seal_names_the_contract` 在修订之后重新勾选 H1，这样验收仍然因为“C2 没运行”（verify again）被拒，测的还是原来那件事。

`apps/desktop/src/gen/EventKind.ts` 由 `cargo test -p tower-core` 重新生成：`human_check` 增加可选的 `contract_version?: number`，只改类型。

### 评审 3（minor）项目级的 `holdout_files`、`setup_command` 不在证据键里。有效，延期

核对：成立。`bench.rs` 用项目的 `holdout_files`；合同的 `setup` 为空时用项目的 `setup_command`，再退到检测出的命令。项目设置改了，`verified_pin`/`verified_version` 不变。

不在本轮修改的理由：这些属于“验证器 / 环境”这一层证据键。同一层还有不只这两项设置：held-out 文件本身的内容（在你的仓库里，人随时能改）、复制进验证目录的本地文件（`LocalFilesCopied`）、工具链版本、Tower 版本。ROADMAP C 行已把“工具链指纹、Tower 版本进入证据键”列为 DEFERRED。只对两项设置做摘要，held-out 文件内容和本地文件仍然没有进键，等于半个环境指纹。这种变化只能由人在项目设置里触发，Agent 改不了。完整的做法是在 `VerifyStarted`/`VerifyFinished` 上记一个覆盖全部验证器输入的环境摘要，验收时比较，适合与工具链指纹一起做。

需要集成者写进 ADR-242“后果”的一句（评审建议的第二种做法）：“证据键目前是 pin + 合同版本。项目级的验证输入（`holdout_files`、`setup_command`、held-out 文件内容、本地文件）与工具链、Tower 版本一样还不在键里：在项目设置里改了它们之后，已验证状态不会失效，需要人手动重新验证。与工具链指纹一起延期（ROADMAP C）。”

### 评审 4（minor）覆盖哨兵后，封存只写 `Tower-Verified`。有效，已修复

核对：成立。这是 F-010 所含 DOM-01 记录里的 “also” 一条。`summaries.rs` 的注释写着“the seal says so too”，实际封存信息并没有写。`docs/10` §10.6（ADR-109/112）定义了 `Tower-Override` 尾注，代码里没有实现。

红色测试：`crates/tower-supervisor/tests/evidence_scope.rs`：`the_seal_names_the_findings_a_human_overrode`。假 Pi 场景 `cheat` 产生 HIGH 的 `test_skipped`；人选“我已确认，进入评审”，然后验收。

红色输出：

```
thread 'the_seal_names_the_findings_a_human_overrode' panicked at crates/tower-supervisor/tests/evidence_scope.rs:183:5:
assertion `left == right` failed: create a file
  ...
  Tower-Goal: G-0001
  Tower-Contract: v1
  Tower-Verified: 73b9057ff49cc4f69c808d0e2ae99e8dfe4ae01b
  left: 0
 right: 1
```

修复（`actions.rs`）：验收时读最近一次验证的 HIGH 命中。只有人覆盖过，Goal 才会带着它们进入评审（理由同评审 1）。封存信息在 `Tower-Verified` 之后加一行 `Tower-Override: <哨兵编号>[, …]`，去重并保持顺序，只用 Tower 自己的哨兵编号，不含 Agent 的文字。`Tower-Verified` 照旧写：覆盖后的结论按 ADR-187 是“有保留的已验证”。`docs/10` 里的格式 `<detector> <路径>@<哈希>` 绑定的是路径类哨兵（`nested_repo`、`symlink_escape`），这些在本代码里还没有；现有哨兵都不绑路径，所以只写检测器名，与 ADR-109 的例子 `Tower-Override: nested_repo` 一致。

### 评审 5（minor）升级后，已验收 Goal 的已验证显示消失。有效，已修复

核对：成立。`GoalSummary.verified_pin`、进度和详情在所有状态下都按版本过滤。旧 Tower 已验收的 Goal（`Tower-Verified` 已经写进你的仓库）升级后失去封存章、绿色和已验证计数。ADR-242 只要求还没验收的 Goal 再次验证。

红色测试：`crates/tower-store/src/schema.rs` 内联：`a_goal_accepted_before_contract_versions_keeps_its_record`。按迁移测试的做法造一个 schema 25 的数据库，Goal 已验收，再打开。这是 WP3 自己带来的回归，基线上没有这个问题，所以红色只能对评审前的 HEAD 显示。

```
thread 'schema::tests::a_goal_accepted_before_contract_versions_keeps_its_record' panicked at crates/tower-store/src/schema.rs:675:9:
assertion `left == right` failed: accepted as verified
  left: None
 right: Some("p1")
```

修复（`goals.rs`、`summaries.rs`）：新增 `GoalRecord::of_this_contract(version)`。版本存在时要求等于当前版本；版本为空时，只在 Goal 处于 Accepted/Integrated、`verified_pin` 不为空且 `verified_version` 为空时成立，这个状态只有旧 Tower 会留下（现在验收要求有版本，修订会把两者一起清掉）。进度、详情的过期标记、`GoalSummary.verified_pin` 和人工勾选都改用它。不回填数据，验收闸不变（仍然是 `verified_version == contract.version`，而且验收只发生在 InReview）。退回（例如 CI 失败后再改）的 Goal 离开 Accepted，就和其他 Goal 一样需要再次验证。迁移测试 `a_goal_verified_before_contract_versions_is_verified_again`（InReview 的旧 Goal 不算已验证）不变，仍然通过。

### 评审 6（minor）F-013 之后，界面上两处文字不准确。有效，交集成者

核对：成立。设置页提示 “Marks pass-on-rerun as Flaky without consuming rework.” 对基线上就失败的标准不再成立，这类标准现在记为失败并消耗返工。失败的结果上会显示 “flaky: passed on rerun”：这句本身属实，只是没说明那次通过为什么不算。

不在本轮修改的理由：这是界面文案，要同时改 `en.later.ts`、`zh-CN.later.ts`，可能还有 `views/goal/ext.ts`。JS 预算各工作包共用，只剩 175 字节，集成者合并全部工作包之后才能跑打包与预算检查，在那里统一改更稳。评审的建议本身也写的是 “Integrator: …”。建议的改法：
- `settings.flakyRerunHint`：en “Marks pass-on-rerun as Flaky; it counts only if the base passed.”；zh-CN “重跑通过记为不稳定；基线上通过的标准才算数。”
- `views/goal/ext.ts:185`：`if (ver.flaky && ver.passed)` 只在通过的结果上显示不稳定提示；失败的结果已经显示为失败，输出里保留了两次尝试。或者改用已有的“基线上失败”文案。

### 评审 7（minor）PR 正文里，代码段中的 `<` 显示为 `&lt;`。有效（只影响外观），不改

核对：成立。CommonMark 在代码段和代码块里不识别实体，所以 `` `Vec<String>` `` 会显示成 `Vec&lt;String>`。

不改的理由：评审建议只转义后面跟字母、`/`、`!`、`?` 的 `<`，但这修不了评审自己举的例子：`Vec<String>` 里的 `<` 后面就是字母 `S`。要真正修好，转义函数得认出代码段与代码块（在里面原始 HTML 无效、`&lt;` 会原样显示），等于在安全路径上放一个 Markdown 解析器，换来的只是外观；反引号不成对之类的情况一旦判断错，又会让 `</blockquote>` 关掉引用。这里选择评审给出的另一种做法：接受外观上的代价。封存信息不受影响（`quote_claim(.., false)` 不转义）。

### 基线复核（按“复现方法”回退源码到 `41f6658`）

回退的源码清单与“复现方法”里的 `SRC` 相同，共 12 个文件，本轮没有新增需要回退的源码。本轮新增的 5 个 `tests/` 测试在基线上都能编译，也都失败，原因都对：

```
tower-store --test evidence_scope:
  a_human_check_counts_only_for_the_contract_version_it_was_made_on ... FAILED
  assertion `left == right` failed: H1 at version 2 is another judgement  left: 1  right: 0
tower-supervisor --test evidence_scope (test result: FAILED. 0 passed; 4 failed):
  rewording_a_human_criterion_needs_checking_it_again          left: 1  right: 0
  a_refused_tool_still_holds_the_snapshot_after_a_pause_and_resume      left: (InReview, None)  right: (Paused, Some(SentinelHigh))
  a_refused_tool_still_holds_the_snapshot_after_an_automatic_rework     left: (InReview, None)  right: (Paused, Some(SentinelHigh))
  the_seal_names_the_findings_a_human_overrode                left: 0  right: 1
```

两个内联测试（`events.rs` 的 `a_runs_own_findings_follow_its_work_until_the_goal_goes_to_review`、`schema.rs` 的 `a_goal_accepted_before_contract_versions_keeps_its_record`）随源码一起回退，无法按这种方式在基线上跑。前者调用的 API 是 WP3 新加的，后者测的是 WP3 自己带来的回归，所以它们的红色只能对评审前的 HEAD 显示（见上）。复核后已用 `git checkout HEAD -- …` 恢复源码，再跑一遍是绿色。

### 测试运行（评审轮，绿色，`CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3`）

| 命令 | 结果 |
|---|---|
| `cargo test -p tower-core` | lib 138 passed，其余目标通过（重新生成 `src/gen/EventKind.ts`） |
| `cargo test -p tower-store` | lib 38、evidence_scope 7、perf 2、wal_and_ops 2，全部通过 |
| `cargo test -p tower-supervisor --lib --test flow --test evidence --test evidence_scope --test demo --test adversarial --test isolation --no-fail-fast` | lib 160、adversarial 3（1 个需真实模型的 ignored）、demo 1、evidence 13、evidence_scope 10、flow 50、isolation 10，全部通过 |
| `cargo check -p tower-desktop --all-targets` | 通过 |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy -p tower-core / tower-store / tower-supervisor --all-targets -- -D warnings` | 通过 |
| `tools/line-limit.sh` | 通过 |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| `pnpm --dir apps/desktop check` | 通过 |
| `pnpm --dir apps/desktop test` | 45 files、269 tests 通过 |

本轮没有出现计时类失败。

### 前端（评审轮）

只有 `apps/desktop/src/gen/EventKind.ts` 变了（`human_check` 增加可选的 `contract_version`），由 `cargo test -p tower-core` 生成并已提交。只改类型，不进打包产物，没有新增界面字符串。

### 对前文的补充（集成时）

SECURITY.md 建议新增的行（测试 | 性质）：

| 性质 | 测试 |
|---|---|
| 运行期被拒的工具一直拦住此后每次验证，经过自动返工或暂停后继续也一样，直到人覆盖；人覆盖之后再验证同一快照不再拦 | flow（`tests/evidence_scope.rs`）`a_refused_tool_still_holds_the_snapshot_after_an_automatic_rework`、`a_refused_tool_still_holds_the_snapshot_after_a_pause_and_resume`；store（`src/events.rs`）`a_runs_own_findings_follow_its_work_until_the_goal_goes_to_review` |
| 人工勾选只对勾选时的合同版本有效；改写或换用同一编号的人工标准需要重新勾选 | store（`tests/evidence_scope.rs`）`a_human_check_counts_only_for_the_contract_version_it_was_made_on`；flow `rewording_a_human_criterion_needs_checking_it_again` |
| 人覆盖了被验收那次验证的哨兵 HIGH 后验收，封存提交用 `Tower-Override` 写明被覆盖的哨兵 | flow `the_seal_names_the_findings_a_human_overrode` |

前文表中 “人工勾选只在勾选时的快照上有效” 一行改为 “只在勾选时的快照与合同版本上有效”。

CHANGELOG `[Unreleased]` 补充 / 改写：
- 改写前文第 2 条：Fixed: a human criterion's check now holds only for the snapshot and the contract version it was made on (amending the contract, or rewording the criterion, needs it checked again), and cannot be made while the agent is running.
- 改写前文第 3 条：Fixed: a tool the agent was refused while it ran now holds every later verification, including after an automatic rework or a pause and resume, until you confirm it; verifying the same snapshot again no longer forgets the previous verification's high-severity findings.
- 新增：Fixed: when you confirm a sentinel finding and accept, the sealed commit names the overridden sentinels in a `Tower-Override:` trailer.
- 改写前文最后一条：Changed: goals verified, or human criteria checked, before this version need verifying (and checking) again before they can be accepted; goals already accepted keep showing as they were accepted.

docs/17 补充：
- 验证一节：运行期的哨兵命中（例如被信任闸门拒绝的工具）从 Goal 最近一次进入评审之后的所有运行收集，并入此后每次验证，直到人覆盖。
- 验收一节：人工勾选绑定快照与合同版本。封存尾注依次为 `Tower-Goal`、`Tower-Contract: v<n>`、`Tower-Verified`；覆盖过哨兵时再加 `Tower-Override: <哨兵编号>[, …]`。
- 已知局限：项目级的验证输入不在证据键里（评审 3）。

README 两版：如果写到了封存尾注，补上 `Tower-Override`；没写到就不用改。

### 本轮之后的已知局限

1. 评审 3：项目级的验证输入（`holdout_files`、`setup_command`、held-out 文件内容、本地文件）、工具链、Tower 版本都不在证据键里，延期（ROADMAP C）。
2. 评审 6：设置页的 flaky 提示，以及失败结果上的不稳定提示，交集成者处理，改法见上。
3. 评审 7：PR 正文代码段里的 `<` 显示为 `&lt;`，接受这个外观代价。
4. 运行期命中如果晚于验证的 `verify_started` 才写入（引擎在交付后仍在发事件的竞态），会被当成那次验证自己的命中：在那次验证里显示，但不带到下一次验证。正常流程里交付会先关停引擎，再开始验证。
5. `Tower-Override` 只写检测器名，不绑定路径与对象哈希（`docs/10` 的完整格式要求路径类哨兵，本代码里还没有）。
6. 前文局限 8 仍适用于升级前已验收、后来归档的 Goal。
7. 评审 1 与评审 4 的交互：人覆盖运行期 HIGH 之后，后面的验证不再带它（以进入评审为界）。所以覆盖之后只要再验证一次，那次验证就是干净的：进度变绿，验收时封存信息不会有 `Tower-Override`。修订合同后 ADR-242 要求的重新验证，以及覆盖后人手动重新验证，都会这样（评审 1 的流程测试断言了前一半：覆盖后再验证为 InReview、已验证 1）。覆盖记录仍在轨迹里（Tower 的备注与状态变化），但封存提交只反映被验收的那次验证。要在封存里保留，需要一个覆盖事件或证据键里的覆盖记录（DOM-01 提议的 `AcceptanceBasis`），本轮不做。
8. PR 正文是另一个出站位置，没有标出覆盖：覆盖后，通过的标准在 PR 正文里仍写 “✅ verified by Tower in a clean checkout”（`pr.rs` 只看 `passed && !stale`）。这句本身属实（标准确实在干净环境里通过），但没有说明这些通过曾被哨兵拦住、由人放行。要改就得给 PR 正文加新的文字，本工作包不加，交集成者（可以在 PR 正文里加一行列出被覆盖的哨兵编号，与封存尾注一致）。
