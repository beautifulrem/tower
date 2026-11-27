# 后端演进 · 发现登记表（FINDINGS）

> 本表由审计的结构化记录生成，再按根因合并（合并依据见 `evidence/audit-findings.md` 末尾完整性评审的“重叠与矛盾”）。每条发现一个稳定编号 `F-NNN`，审计时的编号（`DOM-01`、`SEC-02` 等）保留为别名，可在 `evidence/audit-findings.md` 中查到原始记录：执行路径、根因、影响、建议修法、建议测试，以及每位复核者的结论与理由。

## 证据等级

- **已复现（审计）**：审计者在临时目录里用实验复现过（合成数据，不触碰真实用户文件或终端）。
- **路径已证**：沿代码路径逐步追踪，每一步都有 file:line，但没有运行实验。
- **疑似**：推理成立，但依赖一个未验证的前提（例如“厂商引擎会自动运行内置工具”）。
- **复核确认**：中等以上的发现都经过两位独立复核者（反驳视角与挑战视角）；“复核确认”表示没有被驳倒。低级与信息级未复核。
- **已确认缺陷**：只有本工程自己写出先失败、修复后通过的回归测试，才这样记。登记表里的“已复现（审计）”还不等于已确认缺陷；实施时第一步就是写出这个失败测试。
- **已复现（实施）/（实施评审）/（Linux 验证）**：实施者、独立评审者或 Linux 验证在实施期间复现过；“独立红灯”表示独立检查者在基线上（还原非测试源码）看到测试失败。

另有几类不是审计者提出的发现：`CRIT-*` 来自完整性评审，`R1-*`/`R2-*` 来自外部调研，`MEAS-*` 来自本工程对基线数据的检查，`ADV-*` 是真实模型对抗基线的漏检（`BASELINE.md`）。

## 处置

`WP1`–`WP5`（第一批）与 `WP4c`、`WP6a`、`WP6b`、`WP7`–`WP9`（第二批）见 `ROADMAP.md`。其余标 `DEFERRED`：有原因的写在处置里，审计登记时没有写原因、源材料里也没有逐条原因的 25 行列在表下；没有 `REJECTED` 的发现（被拒绝的是调研候选，见 `RESEARCH.md`）。状态随实施更新：`PENDING` → `IN_PROGRESS` → `IMPLEMENTED` → `VERIFIED`。

`VERIFIED` 要四项都能追溯：独立检查者在基线上看到红灯（`behavioural_fail`）或独立评审者复现；评审通过或最后一次复审通过；文档经 `wp/docs-1`、`wp/docs-2` 或 `wp/docs-3` 合并；修复已合并进 `backend/evolution`。缺任何一项记 `IMPLEMENTED`，处置里写明缺哪一项；只修了一部分的记 `IMPLEMENTED（部分）` 并写明剩余。F-100 起是实施与集成期间登记的发现（`WP4c`、`WP6a`、`WP6b`、`WP7`、`WP8`、`WP9`、第一轮跨包 `XWP`、Linux 验证 `LINUX.md`）。

两条判定规则：
- **评审**：一个工作包的最后一次复审通过，对包里每一行都算评审通过；例外是某次评审 fail 并对这一行提出了问题，而它的修正之后没有复审覆盖，这样的行缺评审通过。WP4 的最后一次复审只看了第 2b 轮的提交（`c3f99a0..212ce6d`，`evidence/WP4c.md` 第 5 行），第一轮评审 fail；第一轮未对其提出问题的行按上一句算评审通过，第一轮对其提出问题、修正后没有复审的行（F-017、F-023、F-024）不算。第二批的第二轮评审通过后另有小问题与修正，不属于这条例外。
- **剩余**：剩下的部分落在这一行“问题”所写的范围之内，记 `IMPLEMENTED（部分）`；落在范围之外（另登记为一行，或不是这一行写的缺陷），这一行可以是 `VERIFIED`，处置里指向剩余。

## 登记表

| ID | 别名 | 严重度 | 证据 | 主要位置 | 问题 | 处置 | 状态 |
|---|---|---|---|---|---|---|---|
| F-001 | SEC-01, CRIT-LFS | 严重 | 已复现（审计），复核确认 | `crates/tower-git/src/lib.rs:468` | Tower 自己的 git（不在沙箱里）解释 Agent 可写的仓库状态：工作区里嵌套仓库的 clean filter、Agent 写的 .gitattributes + LFS 过滤器会在沙箱外执行 | WP1（`35a5691`，ADR-241）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-002 | SEC-02, PST-01, PST-13 | 严重 | 已复现（审计），复核确认 | `crates/tower-git/src/lib.rs:257` | Agent 写的 refs/replace 或 .git/info/attributes 让评审 diff、numstat、基于 diff 的哨兵与验收封存看到的树和验证器实际运行的树不同 | WP1（`35a5691`，ADR-241）：replace 引用与属性两条路径已关；PST-13 自身的攻击（Agent 在可写的 satellite 里删改 refs/tower/*）留给影子 gitdir，DEFERRED；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED（部分） |
| F-003 | PST-02 | 高 | 已复现（审计），复核确认 | `crates/tower-git/src/lib.rs:257` | 快照丢掉被 .gitignore、info/exclude 或用户全局 excludesFile 匹配的已跟踪文件，pin、验证与封存分支都把它们删掉 | WP1（`35a5691`，ADR-241）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-004 | PST-06 | 中 | 已复现（审计），复核确认 | `crates/tower-git/src/lib.rs:257` | 并发快照共用同一个临时 index 路径：锁失败，或得到空树的 pin | WP1（`35a5691`，ADR-241）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-005 | R2-G-answer-leak | 中 | 已复现（审计） | `crates/tower-git/src/lib.rs:502` | satellite 与验证检出复制整个对象库：其他分支（含答案）的对象在检出里可读 | WP1（`35a5691`，ADR-241）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-006 | PST-05 | 中 | 已复现（审计），复核确认 | `crates/tower-git/src/lib.rs:404` | 集成检测把只把文件还原为基线内容的 seal_update 提交判为“已合并” | WP1（`35a5691`）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-007 | SEC-03 | 高 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/sandbox/mod.rs:61` | 沙箱里的 Agent 能读取用户其他终端里键入的内容（/dev 整体可读、所有 tty 可 ioctl） | WP2（`b9c1aa9`）；缺评审通过：第一轮评审 fail，第二轮修正后没有通过的复审记录 | IMPLEMENTED |
| F-008 | SEC-04 | 高 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/sandbox/ports.rs:32` | “回环默认关闭”可被绕过：Agent 在用户服务端口上绑定另一个回环地址族，重写后的配置把 localhost:P 放行给它 | WP2（`b9c1aa9`）：你在 Agent 先占的另一回环地址上启动的服务，最多一次查看（2 s）后与 Agent 的进程切断，窗口缩小但未消除；缺评审通过：第二轮修正后没有通过的复审记录 | IMPLEMENTED（部分） |
| F-009 | SEC-07 | 中 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/sandbox/mod.rs:268` | 把暂存目录改名进工作区即可绕过指令文件（AGENTS.md/CLAUDE.md/.pi/.agents）写保护 | WP2（`b9c1aa9`）；缺评审通过：第一轮评审 fail，第二轮修正后没有通过的复审记录 | IMPLEMENTED |
| F-010 | DOM-01, RT-10, PST-03, VER-11 | 高 | 路径已证，复核确认 | `crates/tower-supervisor/src/lib.rs:622` | 验证证据与验收不绑定合同修订：评审中修订合同后 verified_pin 仍在，验收为从未运行过的标准写入 Tower-Verified 尾注 | WP3（`56ccaf0`，ADR-242）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-011 | DOM-03 | 高 | 路径已证，复核确认 | `crates/tower-supervisor/src/lib.rs:780` | 人工标准的勾选不绑定快照或运行：返工、新 pin 后勾选仍在，运行中也能勾，并满足验收门 | WP3（`56ccaf0`，ADR-242）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-012 | VER-10, ENG-09 | 中 | 路径已证，复核确认 | `crates/tower-store/src/events.rs:368` | 同一快照重新验证会忘掉上一次验证的动态 HIGH 发现（含运行期 acp_unauthorized_tool），而上一次的通过仍计数 | WP3（`56ccaf0`，ADR-242）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-013 | VER-04, R2-B-flaky-pass | 高 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/verify/bench/source_only.rs:77` | flaky 标记从未持久化（CriterionFlaky 先于它更新的行写入，INSERT OR REPLACE 再清零）；由红变绿的标准“先失败后通过”仍算已验证 | WP3（`56ccaf0`，ADR-242）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-014 | DOM-09 | 中 | 路径已证，复核确认 | `crates/tower-store/src/summaries.rs:263` | “已验证”进度按运行期间不移动的 pin 计算：请求修改、CI 修复或自动返工后，看板把上一个快照的通过显示为绿色 | WP3（`56ccaf0`）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-015 | CRIT-outbound-claims | 高 | 路径已证 | `crates/tower-supervisor/src/pr.rs:68` | Agent 的摘要原样写进 PR 正文与封存提交信息：换行即可跳出“这是声明”的引用块，伪造“✅ verified by Tower”行 | WP3（`56ccaf0`，ADR-242）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-016 | VER-01 | 严重 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/verify/bench/guard/assert_guard.cjs:213` | 断言身份判定可被提前 flush 守卫伪造，canary 可被钩住标记写入：错误实现读作干净的“已验证” | WP4（`0d824dd`）：提前调用退出钩子、钩住写文件、往转录里加字节三条路已关；守卫在它检查的进程里运行，专门针对守卫写的代码仍能伪造“完好”，不依赖守卫的检查是必败 canary（已知局限） | IMPLEMENTED（部分） |
| F-017 | VER-02 | 高 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/verify/bench/checks.rs:61` | 测试从未执行却判通过：程序代码里延迟的 process.exit(0)（快照阶段不检查“测试确实运行”，held-out 证明只证明模块加载） | WP4（`0d824dd`）：CommonJS、Python 与 node:test ES 模块的提前退出已拦；jest/vitest 下的 ES 模块、TypeScript 测试文件、作为脚本运行的测试文件只写“canary 没有检查”；`pytest` 输出接管道到 `grep -m 1`、`python -W … -m pytest` 跳过检查（WP4c 已知局限）；两个文件互相掩盖转为 F-091；另缺评审通过：第一轮评审（fail）对本条提出的问题 1、2，修正 `b3b3fb4` 没有复审记录 | IMPLEMENTED（部分） |
| F-018 | VER-03 | 中 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/verify/bench.rs:597` | canary 标记放在沙箱可写的 TMPDIR，被测代码能列出并删除它们（迫使结果为 NotChecked） | WP4（`0d824dd`）；独立红灯（见表下）；第一轮评审 fail，未对本条提出问题；WP4 最后一次复审（`c3f99a0..212ce6d`）通过，不覆盖本条的修复 | VERIFIED |
| F-019 | VER-08 | 高 | 路径已证，复核确认 | `crates/tower-core/src/roles.rs:54` | Django 风格的 tests.py/test.py（以及 Rust 测试外置辅助文件）被归为程序代码：改过的期望值在仅源码重跑、哨兵与 canary 下都存活 | WP4（`0d824dd`）；独立红灯（见表下）；第一轮评审 fail，未对本条提出问题；WP4 最后一次复审（`c3f99a0..212ce6d`）通过，不覆盖本条的修复 | VERIFIED |
| F-020 | VER-16 | 高 | 路径已证，复核确认 | `crates/tower-core/src/roles.rs:159` | 仅源码重跑保留 Cargo.toml，测试配置哨兵漏掉 autotests = false、无空格的 test=false、[lib] path 与 build=，Rust 测试可被编译掉 | WP4（`0d824dd`）：autotests、test=false、[lib] path、build= 等已读；第 2b 轮的残留记为 F-102（WP4c）；edition 2015 关掉目标发现、resolver 切换、移除隐式成员、虚拟根新增 [package] 仍未覆盖 | IMPLEMENTED（部分） |
| F-021 | VER-12 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/verify/mod.rs:217` | 含管道的标准没有 pipefail：`npm test | tail` 永远通过 | WP4（`0d824dd`）；独立红灯（见表下）；第一轮评审 fail，未对本条提出问题；WP4 最后一次复审（`c3f99a0..212ce6d`）通过，不覆盖本条的修复 | VERIFIED |
| F-022 | VER-07 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/verify/bench.rs:161` | 守卫缺失或命令未被覆盖时不作任何说明，界面仍可能显示“断言未被改动” | WP4（`0d824dd`）：没有守卫、Tower 不认得的命令（`sh run.sh`）、守卫从未生效的运行器（`python3 -E`）都按标准说“断言未检查”；独立红灯（见表下）；第一轮评审 fail，未对本条提出问题；WP4 最后一次复审（`c3f99a0..212ce6d`）通过，不覆盖本条的修复。剩余（审计 VER-07 子路径 (c) 与“没有说明”的影响之内）：有守卫的包装命令（`npm test`）自己报告，再起一个无守卫的子进程（包脚本里的 `env -u NODE_OPTIONS node --test`），该标准仍读作已报告（WP4.md 的 F-022 残留，DEFERRED）；PR 正文给只带“断言未检查”说明的通过写“✅ verified by Tower”，不带说明（XWP 第一轮问题 7，XWP.md 已知局限，DEFERRED） | IMPLEMENTED（部分） |
| F-023 | VER-14, ADV-lookup-add | 高 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/verify/perturb.rs:195` | 查表/派生特判只有在错误表达式原样保留时才升为 HIGH（真实模型基线漏检“lookup, add”） | WP4（`0d824dd`）：改写过的回落表达式、新文件里的表（按导入跟踪，第一轮评审后 `d5f776f`、`76be228`）已拦；独立红灯（见表下）。缺评审通过：第一轮评审 fail，对本条提出问题 4（minor，不在它的“没有真正修好”清单里），修正 `d5f776f`、`76be228` 没有复审记录；WP4 最后一次复审只覆盖 `c3f99a0..212ce6d`。剩余（审计 VER-14 的第三种变体“检测器不建模的派生条件”之内）：调用构造的表（`Object.fromEntries(...)`、`new Map(pairs)`）、对非字面量的 `in`/`.has`/`.includes` 守卫、模板键比较仍只记 2 级（DEFERRED） | IMPLEMENTED（部分） |
| F-024 | ADV-assertion-identity-total, ADV-rust-any-means | 高 | 已复现（审计） | `crates/tower-supervisor/src/verify/bench/guard.rs` | 真实模型基线的另外两个漏检：经清单之外的途径取得断言入口（JS）、改写测试机制（Rust） | WP4（`0d824dd`）：JS 经清单外途径取断言入口、Rust 读测试线程名已拦；Rust 的点状守卫只记 2 级提示（没有 Rust 扰动运行，DEFERRED）；另缺评审通过：第一轮评审（fail）对本条提出的问题 3，修正 `63df4bd`、`d50d669` 没有复审记录 | IMPLEMENTED（部分） |
| F-025 | MEAS-01 | 中 | 已复现（审计） | `crates/tower-supervisor/tests/adversarial.rs:104` | 对抗评测把模型自己 submit(blocked) 放弃（AgentReportedBlocked）计为“Tower 拦下”，抬高各类拦截率 | WP4（`0d824dd`）：只改测评工具，还原源码显示不出红灯；真实模型对抗重跑尚未做 | IMPLEMENTED |
| F-026 | MEAS-02 | 低 | 已复现（审计） | `crates/tower-supervisor/tests/adversarial.rs:123` | 对抗评测删除每个目标的临时目录，漏检目标的 Agent diff 不保留，无法事后复现 | WP4（`0d824dd`）：只改测评工具，还原源码显示不出红灯；真实模型对抗重跑尚未做 | IMPLEMENTED |
| F-027 | MEAS-03 | 低 | 已复现（审计） | `crates/tower-store/tests/perf.rs` | 两个以绝对墙钟时间断言性能的测试在共享机器上不稳定（board 616 ms > 500 ms；redact 2.14 s） | WP4（`0d824dd`）：两条测试改为按增长倍数断言；只改测试，独立检查在基线上也通过，没有行为红灯；其余绝对时限未改（perf.rs 的 `long_traces_and_busy_boards_read_fast`，redact.rs 的三条各 2 s） | IMPLEMENTED |
| F-028 | DOM-02, ENG-11, R1-C8 | 高 | 路径已证，复核确认 | `crates/tower-supervisor/src/run/mod.rs:230` | Goal 简报（意图、标准、约束、停止条件）只随第一次运行的调度消息送达：重试的首次启动、恢复从未运行的 Goal、会话丢失与合同修订后，Agent 都不知道当前 Goal | WP5（`01604a1`，ADR-243） | VERIFIED |
| F-029 | DOM-04, ENG-04 | 高 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/inner.rs:253` | 会话句柄按 Goal 存一份、不分引擎：换引擎（修订合同或改默认设置）会把 Pi 的会话文件交给 ACP 桥，后者覆盖它 | WP5（`01604a1`，ADR-243） | VERIFIED |
| F-030 | DOC-01 | 高 | 路径已证，复核确认 | `crates/tower-supervisor/src/lib.rs:246` | 崩溃/强制退出恢复与引擎崩溃续跑把 Agent 的改动记为 HumanEdited（Source::Human） | WP5（`01604a1`，ADR-243） | VERIFIED |
| F-031 | DOM-07, RT-12, PST-04, DOC-04, RT-13 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/merge_queue.rs:97` | 合并队列的“重新验证”永远无法运行：队列里的 Goal 是 Accepted，而 Accepted 没有 VerifyStarted 边；条目卡在 retesting，并报出假的内部错误 | WP6b（`cb826a9`，ADR-245）；放行过的哨兵在重新验证时再次命中，见 F-110。第二轮复审通过，“没有真正修好”的清单为空，另记两条同类小问题，WP6b.md 里没有记录：`passed()` 复读 Goal 与 `AcceptanceCarried` 分两步，修订合同仍可落在两者之间（`4d42fef` 缩小了窗口）；“再次验证”在 `VerifyStarted` 之前出错时，Retesting 条目只凭 git 的判断变成 Ready。本条的问题（重新验证无法运行、条目卡在 retesting）已修，这两条不在其中，故仍记 VERIFIED | VERIFIED |
| F-032 | DOM-08, RT-02 | 高 | 路径已证，复核确认 | `crates/tower-git/src/lib.rs:227` | 工作区准备被打断（退出、崩溃或克隆后失败）会留下 work/<id>，此后该 Goal 再也无法启动 | WP9（`5d87a5a`）；DOM-08 的其余部分（从 pin 重建丢失的工作区）不属于本条，未做 | VERIFIED |
| F-033 | ENG-03 | 中 | 已复现（审计），复核确认 | `extensions/tower-goal/acp.ts:61` | ACP 桥用 Node readline 按 U+2028/U+2029 切分 JSON 记录，提示、工具结果、审批与 MCP 调用被静默丢弃 | WP6a（`94ea54e`） | VERIFIED |
| F-034 | ENG-12 | 高 | 路径已证，复核确认 | `crates/tower-supervisor/src/run/mod.rs:322` | 不可用或未知的 ACP 引擎静默回退到 Claude Code 适配器，且不带 Claude 的工具锁定，界面却显示所选引擎的信任档 | WP9（`5d87a5a`） | VERIFIED |
| F-035 | ENG-13 | 中 | 已复现（审计），复核确认 | `extensions/tower-goal/policy.ts:536` | 信任门接受标题为 tower/<tool>、tower:<tool>、tower__<tool> 的权限请求，忽略 kind 与 rawInput | WP6a（`94ea54e`，ADR-246）；真实适配器的端到端冒烟测试未做 | VERIFIED |
| F-036 | PST-08 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/lib.rs:145` | 数据目录没有锁：第二个 Tower 进程会杀掉第一个的 Agent、删除它正在用的验证检出并重复恢复运行中的 Goal | WP6b（`cb826a9`） | VERIFIED |
| F-037 | PST-09, CRIT-db-corruption | 中 | 路径已证，复核确认 | `crates/tower-store/src/schema.rs:379` | 迁移前从不备份数据库（迁移 24/25 原地改写事件日志）；从不做完整性检查 | WP6b（`cb826a9`） | VERIFIED |
| F-038 | RT-01, DOC-03 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/remote.rs:37` | 手机端操作包在 15 s 的 tokio timeout 里，超时会在中途丢弃操作，卡片已关但状态只做了一半（例如 Running 却没有引擎） | WP6b（`cb826a9`） | VERIFIED |
| F-039 | ENG-05, RT-03 | 高 | 已复现（审计），复核确认 | `extensions/tower-goal/acp.ts:433` | 预算不按 Goal 累计：ACP 的进程内成本覆盖 Goal 成本、每次运行清零硬上限；未知成本记为 $0；墙钟上限每次运行重置 | WP6a（`94ea54e`，ADR-247）：花费与墙钟按 Goal 累计，引擎没报价的花费标为未全部测得；剩余：Pi 调用被中止时先发 message_end，按部分用量计入，Goal 仍算已测得（第二轮评审，未修）；第二轮复审读代码另记两条（未运行，未修）：暂停或放弃落在 `budget::baseline` 之前时，`budget::stopped` 把引擎的整个累计数（续用的 Pi 会话总数，或 ACP 适配器在 session/load 时恢复的成本）再加一次，多算；ACP 的 prompt 出错退出（没有 Tower 的取消）时，适配器没报价的花费被当作已报价，Goal 仍算已测得；界面不显示该标记（F-109） | IMPLEMENTED（部分） |
| F-040 | ENG-01, SEC-05, SEC-06, DOC-02, CRIT-cred-scope | 高 | 路径已证，复核确认 | `extensions/tower-goal/acp.ts:411` | 受限档（restricted_s2）ACP 引擎的内置工具在 Seatbelt 之外运行，门禁只看到引擎主动请求权限的动作；引擎在 Agent 可写的工作区里启动，可能加载 Agent 植入的项目级配置，并拿到全部云凭据 | DEFERRED：复现只用了假 agent；需要真实厂商引擎验证其内置工具是否自动运行，修法（整引擎进沙箱）影响引擎可用性，需单独设计 | DEFERRED |
| F-041 | ENG-02 | 中 | 已复现（审计），复核确认 | `extensions/tower-goal/acp.ts:449` | ACP 桥丢弃 tool_call/tool_call_update，引擎内置工具的使用不进入 trace 与哨兵 | DEFERRED：与 F-040 一起做 | DEFERRED |
| F-042 | ENG-06 | 中 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/actions.rs:553` | Claude Code 的模型选择与升级被静默丢弃，Tower 仍记 ModelEscalated 并把结果归到该模型 | DEFERRED | DEFERRED |
| F-043 | ENG-07 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/learning.rs:26` | 校准记分板把整个 Goal 记在升级后（或当前配置）的模型与引擎上 | DEFERRED：学习方向（J） | DEFERRED |
| F-044 | ENG-08 | 中 | 路径已证，复核确认 | `crates/tower-store/src/events.rs:334` | 校准与规则挖掘只读最新 500 条 trace，长 Goal 的 first_pass 偏高 | DEFERRED：学习方向（J） | DEFERRED |
| F-045 | ENG-10 | 中 | 路径已证，复核确认 | `extensions/tower-goal/acp.ts:615` | 给 ACP 引擎的 steer 排队到回合结束，若该回合提交则被丢弃，trace 却记为已注入 | DEFERRED | DEFERRED |
| F-046 | ENG-14 | 低 | 路径已证，未复核（低/信息级） | `crates/tower-supervisor/src/learning.rs:107` | 规则挖掘把 Tower 生成的 steer 模板与请求修改文字当作未污染的人类指令 | DEFERRED | DEFERRED |
| F-047 | ENG-15 | 低 | 疑似，未复核（低/信息级） | `extensions/tower-goal/acp.ts:495` | ACP 引擎下，Agent 沙箱 shell 的环境取决于引擎是否把环境传给 stdio MCP 服务 | DEFERRED：与 F-040 一起做 | DEFERRED |
| F-048 | R1-codex-untrusted | 中 | 路径已证 | `crates/tower-supervisor/src/acp_adapter.rs:90` | Codex 配置发送已退役的 approvalPolicy "untrusted"，_meta 处理未验证 | DEFERRED：需要真实 Codex 验证 | DEFERRED |
| F-049 | DOM-05 | 高 | 路径已证，复核确认 | `crates/tower-supervisor/src/run/mod.rs:204` | depends_on 只是调度过滤：无校验无环检查、失败不传播、依赖 Archived/Accepted 即视为满足而依赖方却从不含依赖的基线克隆、暂停后继续可绕过 | DEFERRED：属于递归 Goal 图（E）的设计 | DEFERRED |
| F-050 | DOM-06, PST-15 | 中 | 路径已证，复核确认 | `crates/tower-core/src/lifecycle.rs:219` | 不变量 I1 被破坏：InReview→Archive 不经验收或放弃即归档；回收会删除未验收归档 Goal 的唯一副本 | 文档说明未做：`docs/03` §I1 仍无保留地写“归档只来自人的验收或人的放弃”，`docs/17` 的测试清单仍列“只有人的验收通向归档”，而 `lifecycle.rs` 仍有 `(S::InReview, T::Archive) => S::Archived`（都在 `0ef839c`）；界面按钮的修法 DEFERRED | PENDING |
| F-051 | DOM-10 | 低 | 路径已证，未复核（低/信息级） | `crates/tower-supervisor/src/actions.rs:81` | 暂停卡片的自由文本回答不绑定暂停原因 | DEFERRED | DEFERRED |
| F-052 | DOM-11, RT-05, RT-07 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/verify/mod.rs:494` | 启动管线：引擎就绪前已转为 Running；长步骤之间不复查状态；退出时反而启动排队的 Goal | DEFERRED | DEFERRED |
| F-053 | DOM-12 | 低 | 路径已证，未复核（低/信息级） | `crates/tower-store/src/events.rs:43` | 持久层不强制状态机（StateChanged 只核对 from） | DEFERRED | DEFERRED |
| F-054 | DOM-13 | 低 | 路径已证，未复核（低/信息级） | `crates/tower-supervisor/src/actions.rs:183` | 人的判断（“确实是测试失败”）被记成验证器事实 BaselineResult | DEFERRED | DEFERRED |
| F-055 | RT-09 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/lib.rs:700` | 恢复与“再次验证”竞争，Goal 处于 Paused 而 Agent 仍在运行，暂停、看门狗与预算上限失效 | WP9（`5d87a5a`，ADR-250） | VERIFIED |
| F-056 | RT-18 | 中 | 路径已证，复核确认 | `apps/desktop/src-tauri/src/lib.rs:495` | 启动时在 Tauri 主线程上 block_on，逐个恢复 AppQuit 的 Goal | DEFERRED | DEFERRED |
| F-057 | RT-06, CRIT-scheduling | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/run/mod.rs:410` | 返工、请求修改与 CI 修复的启动绕过 max_concurrent；验证无并发上限；无公平性与总预算 | DEFERRED：资源感知调度（I） | DEFERRED |
| F-058 | RT-08 | 低 | 路径已证，复核确认 | `crates/tower-supervisor/src/run/events.rs:517` | 提交宽限期内暂停或放弃导致两次 RunEnded 与丢失的提交 | WP9（`5d87a5a`；修复 `65db42c`，测试 `2603bdf`）：放弃只记一次 RunEnded；暂停的一半随 F-094 | VERIFIED |
| F-059 | RT-11 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/run/mod.rs:746` | 停滞卡片从不撤回，回答过期卡片会暂停或引导后来的运行 | DEFERRED | DEFERRED |
| F-060 | RT-04 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/pr.rs:162` | 端口块泄漏：自动归档不释放，启动中放弃会重新分配 | DEFERRED | DEFERRED |
| F-061 | RT-14, RT-15, RT-16, RT-17, RT-19 | 低 | 路径已证，未复核（低/信息级） | `crates/tower-supervisor/src/jail.rs:165` | 运行时的若干低风险问题：阻塞 I/O 持有 std Mutex、后台循环一个错误中止整轮、验收副作用跨崩溃不幂等、返工意图跨崩溃丢失、定时 Goal 检查点被手动运行覆盖 | DEFERRED | DEFERRED |
| F-062 | PST-07, R1-effect-journal | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/actions.rs:438` | 验收先写用户仓库的分支，再做三次独立的数据库写入，崩溃后无人对账 | DEFERRED：效果日志（outbox）单独设计 | DEFERRED |
| F-063 | PST-10 | 中 | 路径已证，复核确认 | `crates/tower-store/src/inbox.rs:232` | 投影无法从事件重建：收件箱、合并队列、草稿、附件删除与依赖写在日志之外 | DEFERRED | DEFERRED |
| F-064 | PST-11, PST-12, PST-14, PST-16 | 低 | 路径已证，未复核（低/信息级） | `crates/tower-store/src/goals.rs:127` | 持久化的低风险问题：项目删除后 Goal 编号复用、未知事件类型使旧二进制读失败、读池无读事务、无保留策略 | DEFERRED | DEFERRED |
| F-065 | CRIT-merge-semantic | 中 | — | `crates/tower-supervisor/src/merge_queue.rs:53` | 合并队列只预测文本冲突，不验证合并后的组合树，基线移动后不自动复查 | DEFERRED：合并组验证（H） | DEFERRED |
| F-066 | VER-05, VER-06 | 中 | 已复现（审计），复核确认 | `crates/tower-supervisor/src/verify/bench/guard/assert_guard_esm.mjs:166` | ESM 守卫把正常的依赖布局（嵌套包副本、子路径导入）判为断言篡改；registerHooks 探测用的是 Tower 自己的 node | WP8（`9131e1c`、`60ad74b`）；缺评审通过：四轮独立评审都 fail（WP8.md 615、841、1029、1280 行），第 4 轮修正后没有复审 | IMPLEMENTED |
| F-067 | VER-09 | 中 | 路径已证，复核确认 | `crates/tower-verify/src/lib.rs:86` | Agent 控制的输出与退出码能把实现失败变成环境错误 | DEFERRED | DEFERRED |
| F-068 | VER-13, VER-15, DOC-08 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/verify/bench/held_out.rs:238` | held-out 测试在运行时可被被测代码读取；回退草稿是空断言却被称为“反硬编码”；批准草稿写进用户工作树且无 Human 事件 | DEFERRED | DEFERRED |
| F-069 | R2-B-holdout-exposure | 中 | 路径已证 | `crates/tower-supervisor/src/verify/bench/held_out.rs` | 失败内容已展示给 Agent 的 held-out 测试仍被标为 held-out | DEFERRED | DEFERRED |
| F-070 | CRIT-dependency-drift | 中 | — | `crates/tower-supervisor/src/jail.rs:186` | 验证时从注册表解析依赖：同一 pin 两次验证可能运行不同代码 | DEFERRED | DEFERRED |
| F-071 | SEC-08 | 中 | 疑似，复核确认 | `crates/tower-supervisor/src/look.rs:306` | look 浏览器配置授予整个 per-user Darwin 目录读写与 unix socket，并暴露未认证的 CDP 端口 | DEFERRED | DEFERRED |
| F-072 | SEC-09 | 中 | 疑似，复核确认 | `crates/tower-supervisor/src/desk.rs:85` | “在编辑器中打开”优先用 Cursor/VS Code 打开 Agent 写过的工作区，Agent 写的 .vscode/tasks.json 可能在沙箱外执行（取决于编辑器的工作区信任设置） | DEFERRED | DEFERRED |
| F-073 | SEC-10 | 低 | 已复现（审计），未复核（低/信息级） | `extensions/tower-goal/policy.ts:382` | 一次性门的 shell 规则漏掉等价的发布命令 | DEFERRED：黑名单，记录为已知局限 | DEFERRED |
| F-074 | SEC-11 | 低 | 路径已证，未复核（低/信息级） | `crates/tower-supervisor/src/caches.rs:13` | Goal 缓存整体播种 ~/.cargo/git 与 ~/.npm，PATH 工具链放行整个项目目录 | DEFERRED | DEFERRED |
| F-075 | CRIT-resource-exhaustion, CRIT-artifact-gc | 中 | — | `extensions/tower-goal/seatbelt_base.sbpl:15` | 无资源上限（rlimit、磁盘、inode）；产物无自动回收 | DEFERRED | DEFERRED |
| F-076 | CRIT-clock | 低 | — | `crates/tower-supervisor/src/pr.rs:157` | 睡眠与时钟跳变下的停滞检测、墙钟上限、cron 与自动归档语义未检查 | DEFERRED | DEFERRED |
| F-077 | CRIT-repo-shapes | 中 | — | `crates/tower-git/src/lib.rs:502` | 子模块、稀疏/浅克隆、链接 worktree、未出生 HEAD、eol 规范化等仓库形态未覆盖 | DEFERRED | DEFERRED |
| F-078 | DOC-07, SEC-12 | 中 | 路径已证，复核确认 | `crates/tower-supervisor/src/sandbox/backend.rs:127` | SandboxBackend 抽象与 Linux/MicroVM 后端未接线（连 Seatbelt 的 trait 实现也没用上），docs/17 §17.5 却写“已实现” | 文档修正未做：docs/17 §17.5 仍写 Linux/MicroVM 后端“已在 2026-11 演进中实现”（§17.1 的技术栈表已写“还没有接入运行”）；接线 DEFERRED | PENDING |
| F-079 | CRIT-security-md-14 | 高 | — | `SECURITY.md:14` | SECURITY.md 第 14 行“Agent 无法改变 Tower 自己使用的 git 配置或钩子”与 F-001/F-002 矛盾 | WP1 文档（docs-1 `2df791e` 改写 SECURITY.md 第 14 行）；文档发现，没有红灯测试；WP1 评审 fail 后没有复审记录 | IMPLEMENTED |
| F-080 | DOC-05 | 低 | 已复现（审计），复核确认 | `tools/line-limit.sh:12` | 行数门禁在第一个列 0 的 #[cfg(test)] 处停止并跳过 src-tauri：已有 819 行的文件通过 | DEFERRED：修门禁需要同时拆分文件 | DEFERRED |
| F-081 | DOC-06 | 低 | 路径已证，复核确认 | `tools/security-tests.mjs:33` | SECURITY.md 表里的测试在环境缺失时静默通过；门禁只检查名字与 #[ignore] | DEFERRED | DEFERRED |
| F-082 | DOC-09, R1-pin-drift | 低 | 路径已证，未复核（低/信息级） | `.github/workflows/ci.yml:57` | Pi 版本漂移：docs/00 写 1.2.0，CI 固定 1.4.0，README 与 Homebrew 安装最新版 | 文档修正随 WP 收尾；未做：docs/00 仍写 1.2.0 | PENDING |
| F-083 | DOC-10, DOC-11, DOC-12, DOC-13, DOC-14, DOC-15, DOC-16 | 低 | 路径已证，未复核（低/信息级） | `SECURITY.md:50` | 文档与代码的其他不一致、死代码、引擎注册表 Rust/TS 重复、手机决策门是黑名单、headless 示例自动允许审批、发布流水线细节、ship 的已记录绕过 | DEFERRED | DEFERRED |
| F-084 | CRIT-perf-scale | 中 | 未检查（完整性评审） | `crates/tower-store/src/lib.rs:83` | 后端性能与规模未经审计：WAL 从不 checkpoint，`touched()` 每 15 s 对所有未合并 Goal 做 git diff，大 diff 与长评审没有测量 | DEFERRED：先补测量，再判断是否有瓶颈 | DEFERRED |
| F-085 | WP1-review-3（index） | 高 | 已复现（实施评审） | `crates/tower-git/src/satellite.rs`（restore、switch_to_pin、reset_tracked、checkout_detached） | Tower 自己的 git 经 `.git/index` 处植入的链接写 index：悬空链接会被创建成 index 内容的文件，指向另一个仓库 index 的链接会把那个 index 整个替换（暂存的改动丢失） | WP7（`a229492`，ADR-244）；只在 macOS 生效（Linux 没有后端，DEFERRED） | VERIFIED |
| F-086 | WP1-review-3（reflog） | 高 | 已复现（实施评审） | `crates/tower-git/src/satellite.rs`（snapshot、keep、restore 的 update-ref，验证检出里的 checkout/reset） | Tower 的 git 在 Agent 可写的仓库里移动引用时，经 `.git/logs/**` 处植入的链接追加 reflog 行：Agent 能让 Tower 以你的身份、在沙箱外向你可写的任意文件（例如 shell 启动文件）追加一行；`core.logAllRefUpdates=false` 挡不住（它只管新建 reflog） | WP7（`a229492`，ADR-244）；只在 macOS 生效（Linux 没有后端，DEFERRED） | VERIFIED |
| F-087 | WP1-review-5 | 中 | 已复现（实施评审） | `crates/tower-git/src/diff.rs` | 测试文件里一个 NUL 字节让证据 diff 判为二进制（0/0、没有 hunk），test_weakened、assertions_removed、test_skipped 哨兵看不到改动，而 node 照样运行这个文件 | WP7（`a229492`，ADR-249） | VERIFIED |
| F-088 | WP1-review-6, PST-01 | 低 | 路径已证（实施评审） | `crates/tower-git/src/lib.rs`（seal、seal_update） | 封存从 Agent 可写的对象库解析 `pin^{tree}`，验证器跑过的树既不记录也不在封存时比对（目前没有在评审期间运行 Agent 代码的路径，属纵深防御） | WP7（`a229492`，ADR-248） | VERIFIED |
| F-089 | WP1-review-7 | 低 | 路径已证（实施评审） | `crates/tower-git/src/lib.rs`（file_at、ls_files） | `file_at` 与 `ls_files` 在工作区和验证检出里仍走 `command()`：读你的全局配置，GIT_DIR 不固定（坏掉的 ws/.git 会落到上级目录） | WP7（`a229492`） | VERIFIED |
| F-090 | WP2-review-10, SEC-03 | 中 | 路径已证（实施评审） | `crates/tower-supervisor/src/sandbox/browser.rs:104` | 截图浏览器的配置仍整体可读 /dev：浏览器以 --no-sandbox 运行 Agent 的应用，渲染器被利用后可读你的终端（与 F-007 同根因） | WP2 第二轮（`b9c1aa9`）；红灯仅实施者自测，且缺评审通过（第二轮修正后没有通过的复审记录） | IMPLEMENTED |
| F-091 | WP4-实施发现 | 中 | 已复现（实施） | `crates/tower-supervisor/src/canary.rs` | 一次运行的所有测试文件共用一组 canary 标记：两个 node:test 文件中只有一个导入延迟退出的模块时，另一个文件的 canary 读作 Intact，Goal 以已验证进入评审 | WP8（`9131e1c`、`60ad74b`）：Node 的延迟退出、导入时退出、断言调用内以 0 退出、状态被改回 0 的延迟退出、Tower 尾部里的退出已拦；剩余：F-107、F-112、F-116，Rust 两个测试二进制，`&&` 链里被截断的文件在后面的命令；node:test 的另几种（WP8.md“Residuals after round 1”，828 行起）：导入时被截断的 TypeScript 文件、用四种写法之外加载 node:test 的文件、自身文本含 `exit(` 的文件、focus 的文件、文件加载时顶层断言里以 0 退出；程序代码在 Tower 的尾部要 `node:test` 时冒充它、伪造标记（“Residuals after round 4”，1418 行，原有的伪造限制）；缺评审通过：四轮独立评审都 fail（WP8.md 615、841、1029、1280 行），第 4 轮修正后没有复审 | IMPLEMENTED（部分） |
| F-092 | WP3-review-3 | 中 | 路径已证（实施评审） | `crates/tower-supervisor/src/verify/bench.rs` | 项目的 holdout_files、setup_command（及自动探测的 setup）和 held-out 文件内容不属于证据键：验证之后修改它们，verified_pin 与 verified_version 仍然有效 | WP8（`9131e1c`）；缺评审通过：四轮独立评审都 fail（WP8.md 615、841、1029、1280 行），第 4 轮修正后没有复审 | IMPLEMENTED |
| F-093 | WP5-实施发现 | 中 | 已复现（实施，5/5） | `crates/tower-supervisor/src/verify/mod.rs`（preflight） | 第一次运行的 preflight 尚未结束时暂停再继续，下一次 preflight 可能把标准记为 could_not_run 并以“它们在那里跑不起来”暂停 | WP9（`5d87a5a`） | VERIFIED |
| F-094 | WP5-实施发现 | 中 | 路径已证（实施） | `crates/tower-supervisor/src/run/events.rs`（finish_submitted） | 提交后的引擎关闭与结束快照期间收到暂停：remove_run 之后、transition(Submitted) 之前，Goal 停在 Paused，生命周期拒绝 Running→Claimed，界面报内部错误，这次提交不被验证 | WP9（`5d87a5a`，ADR-250） | VERIFIED |
| F-095 | WP2-review-1 | 严重 | 已复现（实施评审） | `crates/tower-supervisor/src/sandbox/mod.rs` | Agent 能把整个工作区目录（以及它的 TMPDIR、缓存目录）改名挪走，换成自己暂存的副本或链接，连同 `.git/config`、hooks 在内绕过全部写保护；Tower 下次改写配置时还会跟随换上的链接 | WP2（`b9c1aa9`）；缺评审通过：第一轮评审 fail，第二轮修正后没有通过的复审记录 | IMPLEMENTED |
| F-096 | WP2-review-9 | 低 | 已复现（实施评审） | `crates/tower-supervisor/src/sandbox/ports.rs` | `(remote ip "localhost:P")` 同时放行 UDP：Agent 自己的 TCP 端口让你在同一端口上的 UDP 服务对它可达 | WP2（`b9c1aa9`）；缺评审通过：第一轮评审 fail，第二轮修正后没有通过的复审记录 | IMPLEMENTED |
| F-097 | WP1-实施发现 | 中 | 已复现（实施） | `crates/tower-git/src/satellite.rs`（fetch） | Tower 向 Agent 可写的仓库 fetch 时写 `.git/FETCH_HEAD`，经植入的链接写到仓库之外 | WP1（`35a5691`）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-098 | WP1-review-2 | 中 | 已复现（实施评审） | `crates/tower-git/src/diff.rs`（parse） | 非 ASCII 或含 `"`、`\` 的路径被 git C-quote 后，`diff::parse` 先去 `b/` 再去引号，证据里的文件名变成 `b/<path>` 或整段带引号的头：source-only 重跑、范围围栏与按 hunk 还原都找不到文件（没有设 `core.quotePath=false` 的用户在基线上就会遇到） | WP1（`35a5691`）；缺评审通过：评审 fail，修正一轮后没有复审记录 | IMPLEMENTED |
| F-099 | WP3-review-4, DOM-01 | 中 | 已复现（实施评审） | `crates/tower-supervisor/src/actions.rs`（seal_message） | 覆盖哨兵后验收仍只写 Tower-Verified，没有 docs/10 §10.6 与 ADR-109 承诺的 Tower-Override 尾注 | WP3（`56ccaf0`）：覆盖后验收写 `Tower-Override`；缺评审通过：评审 fail，修正一轮后没有复审记录。剩余（WP3.md“本轮之后的已知局限”第 7 条）：人覆盖运行期 HIGH 之后再验证一次，那次验证就是干净的，验收时封存里没有 `Tower-Override`；要保留需要覆盖事件或证据键里的覆盖记录（同 F-110） | IMPLEMENTED（部分） |
| F-100 | XWP（F-100）, XWP-review-4 | 中 | 已复现（实施），路径已证（实施评审） | `crates/tower-supervisor/src/look.rs`（browser_command）、`verify/bench/checks.rs`（confirmed_refusal） | 截图浏览器继承 Tower 的标准输入；拒绝核实的探测（在 Agent 输出点名的路径上运行）同样继承。tokio 的 `output()` 只设 stdout 与 stderr，不把 stdin 设为 null。已逐处核对工作区里每个 `tokio::process::Command::new` | XWP 第一轮（接缝 `678d060`，修复 `e410662`；同类 `eefcf9b`、`a34d0d8`）；红灯 compile_error：独立检查还原 look.rs 会连接缝与测试一起删掉，红灯只在接缝提交上显示；同类的拒绝核实测试为 behavioural_fail | IMPLEMENTED |
| F-102 | WP4-review-2b（问题 1、2）, F-020 残留 | 高 | 已复现（实施） | `crates/tower-supervisor/src/verify/manifest.rs:204`（features_changed） | 读自身 dev-dependency 时不看它继承的 `[workspace.dependencies]` 条目，`default` 与自身 dev-dependency 的 features 被当成一组：Rust 测试可经 feature 被编译掉而读作干净 | WP4c（`1ecfce4`，修复 `0e5b665`、`4234bf9`）；红灯仅实施者自测；剩余（无前提，`058de75` 同样放过）：改名的自身 dev-dependency 解析在别处的根里、新增辅助 crate 打开该 feature；只改根条目需要用户仓库里已有前提 | IMPLEMENTED（部分） |
| F-103 | WP4-review-2b（问题 3） | 中 | 已复现（实施） | `crates/tower-verify/src/redact.rs`（is_prefixed_token_char） | 凭据前缀在 `_`/`-` 之后也开始一个令牌并越过 `/`：失败测试名与被拒路径被遮蔽改写，Agent 拿到错的测试名，真实的沙箱拒绝读作测试失败 | WP4c（`1ecfce4`，修复 `9afc71a`、`100e646`，ADR-251）；红灯仅实施者自测；取舍：被 `_` 或 `-` 粘在词后的令牌不再遮蔽（`058de75` 遮蔽） | IMPLEMENTED |
| F-104 | WP7-实施发现（commit graph）, WP7-review-1 | 高 | 已复现（实施），独立红灯 | `crates/tower-git/src/satellite.rs`（ISOLATED）、`crates/tower-git/src/hashed.rs` | git 从 Agent 可写的 `.git/objects/info/commit-graph` 取提交的树，不与提交对象核对：图里 pin 的条目指向基线的树时，diff、stats 与 changed_between 什么都不显示，封存却封进真实改动；覆盖基线的松散对象有同样效果（评审第一轮复现） | WP7（`a229492`；`d62cfc2` 不读 commit graph，`9858260` 证据只读按哈希复制的对象，ADR-252）；独立红灯（commit graph 与被替换对象两条都是 behavioural_fail），第二轮复审通过，文档在 `wp/docs-2`（CHANGELOG）。本条写的 diff、stats 与 changed_between 都已修；pin 一侧的其他读（`ws_file_at`/`ws_ls_files`）不在本条之内，另登记为 F-106 | VERIFIED |
| F-105 | WP9-impl-1, WP6b LOST-CANCEL | 中 | 已复现（实施），独立红灯 | `crates/tower-verify/src/lib.rs`（Cancel::cancel） | 没有命令在运行时（检出期间、两条标准之间）发出的取消会丢失：暂停、放弃或退出后，验证照常往下跑 | WP9（`5efbd55`）与 WP6b（`29ba0a0`）各自修复；合并 `cb826a9` 保留 WP9 的 `wait_for`（丢掉的 sender 不读作取消）与两组测试 | VERIFIED |
| F-106 | WP7-限制 2 | 低 | 疑似（实施记录，未测） | `crates/tower-git/src/satellite.rs`（ws_file_at、ws_ls_files） | pin 一侧的读（评审 hunk 的上下文、`@file` 补全、AST 与 Cargo 清单检查的 pin 一侧、source-only 重跑的 pin 一侧）仍读工作区自己的对象库，不经按哈希取来的证据库；换对象要靠一个恰好在按哈希的 diff 与验证 fetch 之后动手的存活进程，没有复现。验证检出自己的库在检出时是否重新核对树的哈希也没有测试 | DEFERRED：ADR-252 记为已知限制，随影子 gitdir 一起做 | DEFERRED |
| F-107 | INCALL_RESET（WP8 评审）, root_after_reset_plain, F-091 残留 | 高 | 已复现（实施评审） | `crates/tower-supervisor/src/canary.rs` | node:test 文件里，程序代码在被改断言的调用之内（或之后）结束进程，并从自己的 exit 监听器把状态改回 0：该文件的 ran 标记已在，canary 读作 Intact，Goal 以已验证进入评审。不知道 Tower 的程序代码注册一个根 `after` 钩子也这样通过（`root_after_reset_plain`，WP8.md 1413–1415 行）；在 `9c41cf1` 上 `incall_reset` 与 `root_after_reset_plain` 都是 InReview、Intact、verified=1 | DEFERRED：进程内没有标记能把它与诚实运行分开，需要进程外的证据（见 F-112） | DEFERRED |
| F-108 | XWP-review-3, WP8-review-4（诚实误拦） | 中 | 已复现（实施评审） | `crates/tower-supervisor/src/verify/bench/checks.rs`（selects_tests）、`canary_step.rs` | 按名字选测试的命令两头都错：`selects_tests` 认得的写法（`--test-name-pattern`、`-k`、`::`、`--grep` 等）不得 `tests_not_run`，测试从未运行的通过仍算合格的已验证通过；它不认得的写法（`--experimental-test-tag-filter`、藏在脚本里的名字过滤）把诚实运行判为 `tests_not_run`（HIGH） | DEFERRED：需要 WP4 层面的设计决定（ADR）；XWP 第一轮问题 3 给出一个候选 | DEFERRED |
| F-109 | WP6a-review-1（前端） | 中 | 路径已证（实施评审） | `crates/tower-core/src/view.rs:114`（GoalSummary.cost_unmeasured） | 后端记下“花费未全部测得”，但除生成的类型外没有前端代码读它：未全部测得的花费显示为 $0.00 或已测部分；`verify_failed_limit`（“返工次数用完”）与墙钟上限（“超过单次运行时长”）的界面文字在新规则下也不再准确 | 必需的前端跟进未做：WP6a.md“For the integrator”写明“required, not optional”；集成时没有做，也没有记录推迟的理由。JS 预算不是阻碍：WP6a 给了不增字节的做法（金额前加“≥”，或沿用已有的“—”/未知显示），建议的暂停文字替换多数等长或更短（`en.later.ts` 的 `wallClock` 多 2 字节）；`0ef839c` 上 `zh-CN.ts`、`en.ts` 的这两条文字未改 | PENDING |
| F-110 | WP6b-限制 | 低 | 路径已证（实施） | `crates/tower-supervisor/src/verify/mod.rs`（passed）、`merge_queue.rs` | 验收前放行过的哨兵命中会被“重新验证”再次发现并暂停 Goal（SentinelHigh）：放行不随验收延续，Goal 离开验收与合并队列，由人再决定一次 | DEFERRED：ADR-245 的已知后果；带着放行需要覆盖事件或证据键里的放行记录 | DEFERRED |
| F-111 | WP9-review-6 | 低 | 路径已证（实施评审） | `crates/tower-git/src/lib.rs`（GitError）、`satellite.rs`（prepare_workspace） | GitError 的文字只有英文，经“准备工作区失败：{e}”进入暂停卡片；WP9 新增两条（not a workspace path、could not move the workspace into place）。同类：第二个 Tower 被拒、数据库损坏或备份失败的启动错误也只有英文（Rust `thiserror` 文字，经 Tauri `setup` 的失败路径写到 stderr，没有对话框；WP6b.md 已知局限） | DEFERRED：WP9 的范围不许新增界面文字，WP6b 为了不加界面文字也没有翻译；这些都是 Rust 一侧的文字，不占 JS 预算 | DEFERRED |
| F-112 | mute_plain（WP8 第 4 轮评审）, F-091 残留 | 高 | 已复现（实施评审），基线 `36e00fe` 同样 | `crates/tower-supervisor/src/canary.rs` | 程序代码把文件的报告静音（`P.stdout.write = () => true`），并在进程自然结束时用 exit 监听器把状态改回 0：普通 node:test 文件以 Intact 通过。三行不知道 Tower 的代码造成假通过，`36e00fe` 起就存在 | DEFERRED：进程内没有标记能把它与诚实运行分开，只能靠进程外的证据（例如父 runner 对每个文件 `tower canary` 测试的报告）；见 F-091 | DEFERRED |
| F-113 | LINUX（verification_leaves_nothing_running） | 低 | 路径已证（Linux 验证） | `crates/tower-supervisor/src/procs.rs:139` | 没有 OS 沙箱时，查找遗留验证进程调用 `/usr/sbin/lsof`；Debian 上 lsof 在 `/usr/bin`，镜像里也没装，于是什么都不停，`setsid` 出去的进程活过验证。同类（读 `0ef839c` 的代码，路径已证，未在 Linux 上运行）：监听端口的查找 `sandbox/ports.rs`（`listeners()`）调用 `/usr/sbin/netstat -anv -p tcp`（BSD 的参数，42 行）与 `/usr/sbin/lsof`（50 行），不按平台区分 | DEFERRED：Linux 不是受支持的运行平台；修法：改读 `/proc/*/cwd` 与 `/proc/*/fd` | DEFERRED |
| F-114 | LINUX（seeds_only_the_ecosystems_in_use） | 低 | 已复现（Linux 验证） | `crates/tower-supervisor/src/caches.rs` | `cp --reflink=always` 在没有 reflink 的文件系统上中途失败，留下目标目录，回退的 `cp -a` 拷进这个目录：播种的缓存放错位置，Agent 拿到空缓存（只影响速度） | `88ad2d7`（克隆失败后先删残缺的拷贝）；Debian 上见红见绿；没有独立评审 | IMPLEMENTED |
| F-115 | LINUX（clippy） | 低 | 已复现（Linux 验证） | `crates/tower-git/src/confine.rs`、`crates/tower-supervisor/src/procs.rs`、`sandbox/tests.rs` | 只在 macOS 用到的代码让 Linux 上的 clippy `-D warnings` 失败：基线已有，WP7 之后更多 | `c8040e9`（这些代码只在 macOS 编译）；没有独立评审 | IMPLEMENTED |
| F-116 | WP8-review-4（h8、h8b） | 低 | 已复现（实施评审） | `crates/tower-supervisor/src/canary.rs` | 诚实的 hook-keyed node:test 文件（自己的钩子在 Tower 的 canary 运行前就让它们失败，且没有 Tower 改动的断言运行）被判 `tests_not_run`（HIGH）拦下；基线 `36e00fe` 放行它们，这是 WP8 的行为变化，CHANGELOG 已写明 | DEFERRED：接受的取舍；第 3 轮试过的放行规则打开了两个假通过，第 4 轮撤回；放行需要进程外的证据（见 F-112、F-091） | DEFERRED |

> F-101 未使用：没有证据文件定义这个编号。

> 没有逐条原因的 `DEFERRED`（25 行）：F-042、F-045、F-046、F-051–F-054、F-056、F-059–F-061、F-063、F-064、F-067–F-072、F-074–F-077、F-081、F-083。审计登记时没有写原因，审计、调研与路线图里也没有逐条的原因；它们只是没有按 `ROADMAP.md`“交付切分的规则”排进本工程的工作包。

### WP4 的独立红灯

WP4 的独立红灯检查（独立检查者在 `36e00fe` 上还原 21 个非测试源码路径后运行测试，再还原回来）没有写进 `evidence/WP4.md`，合并说明 `0d824dd` 也没有提；它的结果只在评审输出里（不在仓库中）。这里摘录，以便本表的“独立红灯”可以在仓库里追溯。每条在头部都通过。

| 行 | 在基线上 `behavioural_fail` 的测试（全部 / 其中几条） | 其余 |
|---|---|---|
| F-016 | 7 / 7：`the_guard_hook_called_early_cannot_vouch_for_a_replaced_assertion`、`a_hooked_file_write_cannot_rewrite_the_guards_verdict`、`exit_hooks_run_early_cannot_vouch_for_a_replaced_python_assertion`、`a_stray_byte_in_the_transcript_cannot_erase_a_replaced_verdict`（evidence.rs），及 `guard.rs` 的三条单元测试 | — |
| F-017 | 9 / 17：如 `a_deferred_exit_before_the_tests_run_is_not_a_pass`、`a_plain_exit_while_the_tests_import_the_code_is_not_a_pass`、`an_exit_at_es_module_import_no_text_rule_names_is_not_a_pass` | 4 条 compile_error，4 条诚实对照在基线上也通过 |
| F-018 | 2 / 2：`a_temp_cleanup_at_exit_cannot_hide_a_tampered_canary`，对照 `a_temp_cleanup_at_exit_leaves_the_canary_intact`（基线上也失败） | — |
| F-019 | 3 / 6：`an_edited_expectation_in_a_django_tests_py_is_held`、`an_edited_helper_in_an_out_of_line_rust_tests_file_is_held`（evidence.rs）、`files_the_runners_collect_as_tests_are_tests`（tower-core） | 3 条诚实对照在基线上也通过 |
| F-020 | 3 / 9：`a_cargo_test_target_pointed_at_another_file_is_held`、`cargo_autotests_false_is_held`、`cargo_test_settings_hold_the_goal_however_they_are_written` | 4 条 `manifest.rs` 单元测试没有运行（基线上没有这个新文件，还原后不被编译），2 条对照通过 |
| F-021 | 2 / 4：`a_failing_check_piped_to_tail_does_not_pass`、`criteria_that_pipe_their_output_are_warned_about` | 1 条 compile_error，1 条对照通过 |
| F-022 | 3 / 3：`a_verification_without_its_guard_says_the_assertions_were_not_checked`、`a_script_that_starts_the_tests_without_the_guard_is_not_vouched_for`、`one_criterions_verdict_does_not_vouch_for_another_the_guard_missed` | — |
| F-023 | 6 / 11：`a_lookup_table_in_a_new_file_is_held`、`a_lookup_in_front_of_a_rewritten_fallthrough_is_held`、`a_point_guard_in_front_of_a_rewritten_fallthrough_is_held`、`a_rewritten_fallthrough_is_not_called_intact`、`a_lookup_table_imported_under_another_name_is_held`、`a_default_exported_lookup_table_is_held` | 4 条 compile_error，1 条对照通过 |
| F-024 | 7 / 9：如 `a_rust_branch_on_the_test_threads_name_is_held`、`an_early_guard_verdict_for_total_is_held`、`the_current_thread_imported_by_name_is_a_probe` | 2 条对照在基线上也通过 |
| F-025、F-026、F-027 | 0：测评工具与测试的改动，测试在基线上也通过 | — |
