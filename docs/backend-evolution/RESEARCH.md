# 后端演进 · 外部调研（RESEARCH）

## 1. 说明

调研日期 2026-11-27。分两条线：R1 看 Agent 运行时、持久执行、协议与编排；R2 看验证、证据、来源证明（provenance）、集成与沙箱。原始英文记录在 `evidence/research-candidates.md`，完整笔记在 `evidence/research-notes/R1.md` 与 `evidence/research-notes/R2.md`。本文是这些记录的中文整理，没有新增调研。

方法：只采用一手来源，即官方文档、规范、源码与发布记录（npm、crates.io、GitHub releases）、论文，每个来源记录版本或日期。页面本身没有版本或日期时写“来源未注明版本”，并保留记录中的读取日期或 “current”。Tower 现状来自基线提交 `2cedd27` 的代码索引加定向 grep，带 file:line，记录中没有行号的给出文件或文档章节；引用按记录原样保留，R2 的部分引用省略了 crate 路径前缀（如 `honesty.rs`、`view.rs`、`summaries.rs`）。

判定词含义：ADOPT 指直接采用；ADAPT 指改造后采用，只取模式或其中一部分；DEFER 指有价值，但当前证据或环境不足，记下重新评估的条件；REJECT 指不符合约束或理念，例如引入服务器、消息队列、与 Goal 并列的 Agent 实体。

一手来源原则的例外，记录中已标出：Antigravity 文档只看到搜索摘要；Claude Code 的 remote-control、worktrees、hooks、permission-modes 页面未抓取；codex-acp 对 `_meta.codex.*` 的处理未查源码；OpenHands 论文日期只来自 arXiv 编号与列表页（摘要页抓取中断）；pi-durable 的 Child Tasks 与 Task Graph 章节未取得；ACP 的 permission-request 与 terminal 页面未读；ADR-227..239 只读了标题；graydon2.dreamwidth.org 的文章本次未打开，bors 的规则凭记忆引用；OpenAI 模型卡未打开（只读了 Anthropic Sonnet 4.5 系统卡）；Landlock ABI 8 及以上对应的内核版本未核实；rust-landlock 0.4.8 发布内容未单独核对。Cognition 与 Anthropic 的多 Agent 文章、SpecStory 转述的 Handshake 审计属于未抓取或二手材料，没有作为证据使用。ACP 与 Devin 文档页面没有日期，ACP 的日期取自 GitHub releases API。

## 2. 总表

合计 35 条：R1 17 条，R2 18 条。ADOPT 4、ADAPT 21、DEFER 6、REJECT 4。编号沿用原始记录（R1-C1..C15，R2-1..18）；R1-C4 与 R1-C5 在记录中各拆成两条。

| 方向 | 候选 | 判定 | 一句话理由 |
|---|---|---|---|
| A | R1-C5 外部副作用的效果日志 | ADAPT | 代码里今天就有重复副作用的路径，模式小、本地、可测试 |
| A | R1-C5 Temporal / 消息队列 / workflow-as-code 作基础设施 | REJECT | 不过基础设施测试；现有日志加小 outbox 已够用 |
| A | R1-C6 租约与 fencing token，加单实例锁 | ADAPT | 文件锁几乎免费，保护存储已依赖的单写者假设 |
| A | R1-C7 电平触发调和循环加存活探测 | ADAPT | 主要是合并现有循环，补上设计了但没实现的存活检查 |
| A | R1-C11 OpenHands 事件溯源状态与压缩事件 | ADAPT | 便宜的可审计性收益，符合诚实语法，不加基础设施 |
| A | R1-C15 pi-durable 作为底座 | DEFER | 仍是实验性 API；等它去掉该标签并提供非 Pi 接口再看 |
| B | R2-1 堵住 flaky 通过漏洞 | ADAPT | 被验证方能制造不确定性时，合作式 CI 惯例是错误默认值 |
| B | R2-2 封闭判定格作为派生投影 | ADAPT | 语义大多已算出，集中到一个函数可消除视图间漂移 |
| B | R2-4 留出测试暴露记账 | ADOPT | 便宜，修正 Tower 排名最高的那类证据中的夸大 |
| B | R2-7 基于性质与差分的留出草稿 | ADAPT | 针对已记录的剩余泄漏：Agent 无法拟合事后采样的输入 |
| B | R2-8 限定于 diff 的变异测试 | DEFER | 成本高，不针对已知泄漏，用户已能写成条件 |
| C | R2-3 按全部验证输入摘要失效的证据键 | ADAPT | 关闭工具链、合同或 Tower 升级后证据仍默默有效的缺口 |
| C | R2-16 持久证据账本 | ADOPT | SQLite 文档写明持久性缺口，代码显示副作用先于记录 |
| D | R2-10 in-toto Statement v1 证明包 | ADAPT | 标准信封、便宜；只能声明为本机自证明 |
| E | R1-C9 已验证节点记忆化的递归 Goal 图 | ADAPT | 外部趋同于记忆化扇出，可映射到现有验证与合并队列 |
| E | R1-C10 引擎内部多 Agent 功能作为实体 | REJECT | 违反 Goal 零级公民原则，新增实体却没有验证价值 |
| F | R1-C1 Pi RPC 持久条目游标 | ADAPT | CI 固定的 1.4.0 已具备，近零复杂度关闭崩溃缺口 |
| F | R1-C2 ACP v1 稳定面与 v2 预览 | ADAPT | 已在使用；小改动改善连续性与前向兼容 |
| F | R1-C3 Claude Code headless 语义作准入门禁输入 | ADAPT | 把文档化行为变成可执行门禁断言，P1.1 本来就要求 |
| F | R1-C4 Codex 配置中已退役的审批策略 | ADAPT | 有一手来源的具体正确性与安全缺陷，修复小 |
| F | R1-C4 Codex app-server 作原生适配器 | DEFER | 没有证据表明 ACP 挡住了 Tower 的需求 |
| F | R1-C8 结构化 Goal 交接包 | ADAPT | 已核实的代码缺口，成本小，直接表达 Fact/Claim/Human |
| G | R2-5 卫星仓库只含基分支祖先 | ADOPT | 本地已复现，一行参数改动，有 2026 年利用证据 |
| G | R2-11 Goal 能力账本 | ADAPT | 不加基础设施获得衰减与可见性，关闭唯一的自动扩权路径 |
| G | R2-12 Landlock ABI 检测改用 rust-landlock | ADAPT | 现在低成本修正检测与覆盖，接线随 P2.1 推迟 |
| G | R2-13 Seatbelt 保持主后端加弃用绊线 | ADOPT | 仍是 macOS 27 上的行业默认，绊线让静默失效变成响亮失败 |
| G | R2-14 Apple Containerization 微虚拟机档位 | DEFER | 保留态势报告，真实 Goal 需要时再接线 |
| G | R2-15 gVisor / Firecracker | REJECT | 目标主机上无法运行，属于服务器基础设施 |
| H | R2-9 合并队列组合快照验证 | ADAPT | 组合树已算出又被丢弃；merge_group 语义是既定答案 |
| I | R1-C13 资源感知准入控制 | ADAPT | 改动小，用的是 Tower 已经解析的信号 |
| J | R2-17 证据派生的可靠性先验与证据门控学习 | ADAPT | 把已有事实变成校准先验；作弊可传播是门控学习的理由 |
| K | R1-C12 无界面 / 远程 Supervisor | DEFER | 除 P2.2 外尚无价值证据；先做 R1-C6、R1-C7 前置条件 |
| L | R2-6 扩充对抗回归语料 | ADAPT | 语料是 Tower 关于自身的证据，缺的四类都有一手来源 |
| L | R2-18 LLM 转录 / 思维链监视器作验证器 | REJECT | 真实 SWE 任务召回弱、有混淆风险，与红线 1 冲突 |
| NEW | R1-C14 OpenTelemetry GenAI 语义约定 | DEFER | 规范不稳定，当前没有本地价值 |

## 3. 按方向分节

### A Durable Goal Kernel（持久 Goal 内核）

#### R1-C5 外部副作用的效果日志（事务性 outbox、幂等键、中断命令 Fact）— ADAPT

问题：封分支、推送、开 PR、通知这类外部副作用要在崩溃后只生效一次，并如实显示一条在途中被切断的命令。现状：部分解决。内核已有日志：事件与投影同一 savepoint（`crates/tower-store/src/events.rs:300-310`），转换与卡片原子写入（`crates/tower-supervisor/src/inner.rs:158-182`），调度检查点（`crates/tower-store/src/schedule.rs:99-131`）。副作用没有日志：accept 先封分支再追加 BranchWritten（`crates/tower-supervisor/src/actions.rs:367-440`，重封会成为 `-v2` 分支，`:369`）；push/PR 先执行再追加 BranchPushed（`crates/tower-supervisor/src/pr.rs:20-108`）；recover() 只追加 RunEnded interrupted（`crates/tower-supervisor/src/lib.rs:252`）。设计已要求 idempotencyKey（`docs/02-domain-model.md:731`）。

差距：转换事务里没有 EffectIntent 行；重做前不检查外部状态；ToolStarted 没有对应 ToolEnded 时不产生 Fact（策略门在重新发起时会再问，但卡片与恢复提示都不说上次尝试被切断）。ADR-227..239 的写回中断未实现，是否重叠待核对（只读了标题）。与 R2-16 指向同一段 accept 代码。代价：低，一张表、一个执行循环、几项观察检查（分支是否在该提交？该 head 是否已有 PR？）。更简单的替代：push/PR 先检查再执行，只加中断命令 Fact。

不照抄：对 Agent 做确定性重放、消息代理、workflow-as-code。判定 ADAPT：代码里今天就有重复副作用的路径，模式小、本地、可测试；“单向门不做未经验证的重放”可以写成 SECURITY.md 中带测试的性质。在 tower-store/tower-supervisor 中以 SQLite 作 outbox，复用 `extensions/tower-goal/policy.ts:237-275` 的单向分类。

一手来源：https://docs.temporal.io/activity-definition（来源未注明版本，live 2026-11-27；活动可能执行不止一次，幂等键 = run id + activity id，长活动要发心跳）；https://docs.temporal.io/workflow-definition（来源未注明版本，live 2026-11-27；工作流代码确定，LLM 调用属于 Activities）；https://microservices.io/patterns/data/transactional-outbox.html（模式页面，来源未注明版本，2026-11-27 读取）；https://registry.npmjs.org/@earendil-works/pi-durable（1.6.1，2026-11-25；requestId 使重复提交幂等）。

#### R1-C5 Temporal 等持久工作流引擎、消息队列、workflow-as-code SDK 作为 Tower 基础设施 — REJECT

问题：用历史重放、重试与定时器为分布式服务提供通用持久执行。现状：在 Tower 需要的规模上已解决：单写者 SQLite 日志加生命周期状态机（`crates/tower-store/src/events.rs:300-314`），启动恢复（`crates/tower-supervisor/src/lib.rs:246-282`）。

差距：没有必须靠服务器解决的缺口，剩下的是效果日志（上一条）与调和（R1-C7）。代价：高，要服务器、SDK、工作流代码的版本管理与运维负担。更简单的替代：SQLite 中的效果日志。

不照抄：Temporal 服务器、任务队列、把工作流确定性套到 LLM Agent 上。判定 REJECT：给本地优先的单用户工具加基础设施与服务器进程，不过约束中的基础设施测试；没有证据表明它比现有日志加一个小 outbox 更有价值。只采用模式，不用其软件。

一手来源：https://docs.temporal.io/workflow-definition（来源未注明版本，live 2026-11-27）；https://docs.temporal.io/activity-definition（来源未注明版本，live 2026-11-27）。

#### R1-C6 租约与 fencing token（Kleppmann），加 TOWER_HOME 单实例锁 — ADAPT

问题：防止过时的执行者（暂停的进程、旧 run、第二个 Tower 实例）覆盖新状态；存储拒绝携带更旧单调令牌的写入。现状：部分解决，只有进程内保护：begin() 在存储锁下复查状态（`crates/tower-supervisor/src/run/slots.rs:65-100`），Starting::claim 原子（`run/slots.rs:23`），watchdog 与 remove_run 比较 run_no（`run/mod.rs:719`、`run/events.rs:612`），过时转换被拒（`crates/tower-store/src/events.rs:528`）。在 src-tauri、supervisor、store 与 Cargo 中 grep 没有找到单实例保护或文件锁。

差距：同一数据目录上的两个 Tower 进程会同时驱动 Goal；引擎发起的追加与验证结果只靠内存映射成员关系隔离，没有持久化令牌。代价：现在很低（在 Supervisor::start 中加 flock，`crates/tower-supervisor/src/lib.rs:131`）；做 K 时较小（持久化 supervisor_epoch，写入以 run_no 为令牌，pin 未变才应用验证结果）。更简单的替代：只加文件锁。

不照抄：分布式锁服务（etcd、Redis/Redlock）、跨机器租约续期。判定 ADAPT：第二个执行者只在 K 下出现，但文件锁几乎免费，并保护存储已经依赖的单写者假设；它也是 K 的前置条件。

一手来源：https://martin.kleppmann.com/2016/02/08/how-to-do-distributed-locking.html（2016-02-08）。

#### R1-C7 电平触发的调和循环（Kubernetes controller 模式）加引擎存活探测 — ADAPT

问题：根据观察到的事实（进程存活、沙箱进程、验证任务、工作区、端口、待执行副作用）把每个 Goal 收敛到期望的生命周期状态，代替边沿触发的一次性恢复。现状：部分解决：边沿触发的 recover()（`crates/tower-supervisor/src/lib.rs:246-282`），启动时清扫残留进程（`lib.rs:171-176`），若干独立循环（`lib.rs:185-242`），每个 run 30 s 一次的 watchdog、10 分钟无动静判停滞（`crates/tower-supervisor/src/run/mod.rs:714-775`）。docs/06 §6.1.3 设计了 30 s 的 get_state 存活探测（G35）与卫星仓库重建（ADR-076），代码中都没有找到。

差距：没有单一、幂等的 reconcile(goal)；“无响应”与“安静”无法区分。代价：低到中等，把 recover() 重构成可复用函数并加探测。更简单的替代：只加 get_state 存活探测，保留 recover()。

不照抄：CRD、informer、operator 框架、etcd watch。判定 ADAPT：主要是合并已有循环，补上一项设计了但没实现的存活检查；无人值守、过夜的 Goal（P2.2）需要它。

一手来源：https://kubernetes.io/docs/concepts/architecture/controller/（来源未注明版本，2026-11-27 读取）；https://code.claude.com/docs/en/workflows（来源未注明版本；停滞的 Agent 最多重启 5 次，stallMs）。

#### R1-C11 OpenHands Software Agent SDK：事件溯源的 ConversationState 与“压缩即事件” — ADAPT

问题：通过重放只追加日志恢复 Agent 状态；上下文压缩可审计（哪些事件被遗忘、被哪段摘要替代）。现状：部分解决：Tower 的存储是事件溯源的，投影在同一事务写入（`crates/tower-store/src/events.rs:300-310`）；在 `crates/tower-store/src` 中 grep 没有找到投影重建或重放函数及其测试；压缩只切换 Mode::Compacting（`crates/tower-supervisor/src/run/events.rs:176-177`）。

差距：人看不到压缩内容；事件日志相对投影的权威性没有测试。代价：低，一个 ContextCondensed 事件（摘要记为 Claim）加一条“重建等于投影”的测试。更简单的替代：只记录压缩事件。

不照抄：Python SDK 本身、把它的 LLM 安全分析器当门禁、Docker/远程工作区。判定 ADAPT：便宜的可审计性收益，符合诚实语法，不加基础设施；只取两个窄想法，因为 SDK 本身是另一个 Agent 运行时。差异点很小：Agent 忘了什么以带标签的 Claim 显示。

一手来源：https://arxiv.org/abs/2511.03690（v1 Nov 2025，另有 v2；MLSys 2026 列表；摘要页抓取中断，日期部分 UNVERIFIED）；https://docs.openhands.dev/sdk/arch/condenser（来源未注明版本，2026-11-27 读取）。

#### R1-C15 pi-durable 作为 Tower 的存储或运行时底座（重新评估 ADR-006）— DEFER

问题：一个持久的会话/任务/文档运行时，带崩溃恢复、幂等提交、只读观察者、交接、子任务与任务图。现状：部分解决：ADR-006 在 SQLite 上保留 GoalStore 抽象（`docs/15-decision-log.md` ADR-006）；调度检查点借用了它的风格（`crates/tower-supervisor/src/schedule.rs:2`、`crates/tower-store/src/schedule.rs:99`）。

差距：它的想法（requestId、readOnly、handoff）尚未进入 Tower。代价：高，迁移与跟版成本。更简单的替代：保留 SQLite，只借想法：requestId 进 R1-C2/R1-C5 的幂等键，readOnly 观察者进 R1-C12，交接进 R1-C8。

不照抄：把它的任务图当 Tower 的 Goal 图；把它的存储格式当 Tower 的日志。判定 DEFER：作为底座会把内核绑到一个引擎家族和实验性 API 上，违反引擎中立；它仍是实验性的，在它去掉该标签并提供非 Pi 引擎接口时重新检查。

一手来源：https://registry.npmjs.org/@earendil-works/pi-durable（1.6.1，2026-11-25；创建于 2026-09-19；README 标注 experimental）。

### B Verification & Evidence V2（验证与证据 V2）

#### R2-1 堵住 flaky 通过漏洞：红转绿条件上的“先失败后通过”不得计为已验证 — ADAPT

问题：Agent 引入的不确定性（例如持久化在检出目录里的计数器）能把红色条件变成“先失败后通过”，目前这被计为带附注的已验证。现状：部分解决：`verify/bench/source_only.rs:41-90` 对失败的可见条件在同一检出中重跑一次，中间不重置；reset_tracked 是 `git reset --hard`，不清理未跟踪文件。CriterionFlaky 仍计入 verified（`tower-store/src/summaries.rs:258-266`，`honesty.rs:217` 的 Qualified.flaky）。基线侧、留出与 canary 运行从不重跑，通过的结果也从不重跑。

差距：红转绿证据没有“FLAKY 不计数”规则；不在新检出中对通过做确认重跑；判定基线为红之前不重跑基线。代价：只在红转绿条件上多跑 1-2 次套件（按 perf_verify 规模每次约 14 s），无依赖。更简单的替代：不再计入 flaky 通过（`summaries.rs` 一行改动）。

不照抄：Google 的“连续失败 N 次才报告”，以及 Bazel/CI 把先失败后通过记为通过的惯例。判定 ADAPT：被验证方能让自己的测试变得不确定时，合作式 CI 惯例是错误的默认值；对红转绿条件让 FLAKY 不计数，带附注的通过只留给在基线上已通过的条件，就能低成本堵住漏洞。“不确定不等于通过”可作反作弊不变量；与 R2-6 的调用计数类成对。

一手来源：https://arxiv.org/abs/2510.20270（v1 2025-10-23）；https://testing.googleblog.com/2016/05/flaky-tests-at-google-and-how-we.html（2016-05）；https://bazel.build/reference/command-line-reference（current 2026-11）。

#### R2-2 封闭判定格（PASS/FAIL/NOT RUN/INCONCLUSIVE/STALE/FLAKY/ENV ERROR/SUSPECTED TAMPERING）作为纯派生投影 — ADAPT

问题：一条条件的真值分散在许多字段里，每个视图各自重新推导，没有从事实到判定的、可测试的全函数。现状：部分解决，材料都在但没有封闭枚举：passed、stale、flaky、held_out_proof 与 CanaryState（`tower-core/src/view.rs:191-306`），Consistency 与 Qualified（`honesty.rs:150-223`），Outcome::EnvError 与 HeldOutFailed（`verify/mod.rs:616-625`），以及 passed_on_base、not_evidence。

差距：一个纯函数 verdict(facts)，带显式优先级（TAMPERING > ENV_ERROR > STALE > NOT_RUN > FLAKY > INCONCLUSIVE > FAIL/PASS）与原因。代价：低，一个 tower-core 模块、一个 ts-rs 类型和字形映射。更简单的替代：在现有字段上写明优先级。

不照抄：把 WARNED/neutral 当软通过；GitHub 基于时间的 stale，STALE 必须按输入判定。判定 ADAPT：精确语义大多已经算出，集中到一个派生函数能消除视图间漂移，也是证明包（R2-10）与合并队列（R2-9）的基础；不新增存储状态或实体。一级的 SUSPECTED TAMPERING 与按输入的 STALE 是差异点。

一手来源：https://github.com/github/docs/blob/main/content/rest/guides/using-the-rest-api-to-interact-with-checks.md（current，来源未注明版本）；https://github.com/in-toto/attestation/blob/main/spec/predicates/test-result.md（v0.1 谓词，属 attestation v1.2.0（2026-03-18））；https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/（2026-02-23）；https://bazel.build/reference/command-line-reference（current，来源未注明版本）。

#### R2-4 留出测试暴露记账：失败已展示给 Agent 的留出测试不再算留出 — ADOPT

问题：人公开了留出测试的名称或输出之后，后续在这些测试上的通过会夸大证据。现状：未解决：ShowHeldOutFailure 与 TellFailingNames（`crates/tower-supervisor/src/actions.rs:209-236`）只追加一条自由文本 tower_note；后续结果上的 held_out 与 held_out_proof（`view.rs:201-209`）不考虑暴露。

差距：按文件的暴露事件（只给名称还是完整输出）、后续留出结果上的“已暴露”限定，以及补充新留出测试的提示。代价：很低，一个事件种类加一个投影。更简单的替代：没有值得做的更简单方案。

不照抄：由生成器自动轮换留出测试，在人批准之前那是 Claim。判定 ADOPT：便宜，并且修正的正是 Tower 排名最高的那类证据中的夸大。

一手来源：https://arxiv.org/abs/2510.20270（v1 2025-10-23）；https://arxiv.org/abs/2605.21384（v2 2026-09-09）；https://arxiv.org/abs/2606.07379（v3 2026-11-16）。

#### R2-7 基于性质与差分的留出测试草稿，由人批准 — ADAPT

问题：针对字面期望值的特判（查表、派生性质）仍能以绿色进入评审；扰动对字面期望没有判定依据。现状：部分解决：已有人工批准的留出草稿（generate_holdout_drafts / ratify_holdout_draft，`apps/desktop/src-tauri/src/commands_ops.rs:158-166`；HoldoutDraftRatified 事件）；扰动与 AST 绕过权衡在 `verify/perturb.rs` 与 `verify/mod.rs:579-594`；docs/17 §17.7 把查表与派生性质特判列为已知泄漏。

差距：用项目自己的 PBT 库把草稿写成性质（不变量、往返、“在 bug 之外与基线一致”），每次运行取新的带种子输入，另加基线对快照的差分模式。代价：中等，每种语言一套模板；项目没有 PBT 库时隐藏该功能。更简单的替代：更多字面留出样例，仍有限、仍可拟合。

不照抄：给用户仓库添加 PBT 依赖；用 LLM 判定的等价性作判定。判定 ADAPT：针对已记录的剩余泄漏类型，论证是信息论的：Agent 无法拟合它完成之后才采样的输入。草稿在人批准前始终是 Claim（红线 1），并复用留出测试的执行证明令牌（`held_out.rs`）。

一手来源：https://pypi.org/project/hypothesis/（6.170.17（2026-11-20））；https://www.npmjs.com/package/fast-check（4.11.0（2026-11-21））；https://crates.io/crates/proptest（1.12.0（2026-10-10））；https://arxiv.org/abs/2503.15223（v2 2025-09-09，ICSE 2026）；https://arxiv.org/abs/2501.12862（v1 2025-01-22）；https://arxiv.org/abs/2606.07379（v3 2026-11-16）。

#### R2-8 限定于 diff 的变异测试作为测试充分性限定 — DEFER

问题：如果条件的测试约束不住 Agent 改动的行，一次通过证明不了多少。现状：代码变异方面未解决；Tower 只经 must-fail canary 变异测试本身（`verify/bench/guard.rs`，CanaryState）。

差距：“改动行中 M 个变异体有 N 个存活”，只给人看。如实的限制：它发现的是弱测试而不是特判，因为被绕过的通用路径是未改动的代码。代价：高，墙钟时间为变异体数乘以套件时间（verify 已约 30 s），且每种语言要单独设置。更简单的替代：用现有条件机制写一份配方；项目自己的工具（如 `cargo mutants --in-diff`）今天就能作为普通条件命令在 Tower 的干净检出上运行。

不照抄：全仓库变异运行；由 Tower 规定变异分数阈值。判定 DEFER：成本高，不针对已知泄漏类型，用户已能把它写成条件；只能作为从不决定 PASS 的、给人看的限定。以后按 ACH 的方式把留出草稿对准存活变异体时再评估。

一手来源：https://mutants.rs/in-diff.html（cargo-mutants 27.1.0（2026-06-02））；https://github.com/stryker-mutator/stryker-js/blob/master/docs/configuration.md（@stryker-mutator/core 10.1.1（2026-10-23））；https://raw.githubusercontent.com/boxed/mutmut/main/README.rst（mutmut 3.8.1（2026-10-28））。

### C Goal Evidence Graph（Goal 证据图）

#### R2-3 证据键：按全部验证输入的摘要失效，而不只按 pin — ADAPT

问题：验证结果只对产生它的那组输入有效；任一输入变化时判定应变为 STALE，输入全部相同时可以复用。现状：部分解决：stale 表示结果 pin 与当前 pin 不同（`honesty.rs:170`、`view.rs:201`），pin 是内容寻址的（`tower-git/src/lib.rs:257-281`）。ContractRatified（`tower-store/src/events.rs:23-35`）更新合同但不动 criterion_results，后者按 (criterion, pin) 计数（`summaries.rs:244-266`）。界面是否允许在验证后编辑条件未检查。

差距：条件命令或合同版本、留出集合、工具链、Tower 验证器/守卫版本、沙箱配置、网络模式或基线提交变化时，证据不会变 STALE；回退到已验证过的树也无法复用。代价：低到中等，一列加一个工具链指纹，指纹取自 `sandbox/toolchains.rs` 已有的解析。更简单的替代：只把 verifier_version 与 contract.version 加进 stale 检查。

不照抄：按文件或按测试的增量失效（Tower 无法强制声明输入）；远程缓存。判定 ADAPT：整树键保证可靠性，加上非树输入就关闭了工具链、合同或 Tower 升级后证据仍被默默视为有效的缺口；它是证明包与组合验证的基础。借用动作键思路，不依赖 Bazel 或 Nix。

一手来源：https://bazel.build/remote/caching（current，来源未注明版本）；https://bazel.build/docs/sandboxing（current，来源未注明版本）；https://nix.dev/manual/nix/stable/store/derivation/outputs/content-address（Nix 2.34.9）。

#### R2-16 持久证据账本：单向门先写意图、VACUUM INTO 备份、quick_check — ADOPT

问题：不可逆副作用（写入用户仓库的分支、push/PR）的记录可能因断电丢失，证据账本也没有备份。现状：部分解决：`tower-store/src/lib.rs:83-90` 设 WAL 与 synchronous=NORMAL，没有 fullfsync；投影是原子的。crates/ 中没有备份、VACUUM INTO 或 quick_check；docs/06 §6.6.3 设计的备份未实现。accept（`crates/tower-supervisor/src/actions.rs:367-466`）先执行 git.seal（约第 434 行），再追加 BranchWritten（约第 442 行）。

差距：(a) 在 git.seal 或 push 之前，以 synchronous=FULL 加 fullfsync 提交意图事件，启动时把意图与 refs/heads/tower/* 对账；(b) 每日 VACUUM INTO 并按期保留；(c) 启动时 quick_check；(d) 高频追加保持 NORMAL。代价：低，FULL 只用于每个 Goal 的少数几个事务。更简单的替代：全局 synchronous=FULL（每个事件一次 fsync，在 macOS 上仍没有 F_FULLFSYNC）。

不照抄：Litestream 或复制、云备份、第二个数据库。判定 ADOPT：SQLite 文档写明了确切的持久性缺口，代码显示副作用先于记录；修复小而有针对性，并保护证明包依赖的证据链。VACUUM INTO 不需要新的 rusqlite 特性。

一手来源：https://www.sqlite.org/pragma.html#pragma_synchronous（SQLite 3.54.1（2026-10-16））；https://www.sqlite.org/lang_vacuum.html（current，来源未注明版本）；https://www.sqlite.org/backup.html（current，来源未注明版本）。

### D Proof-Carrying Goal（携带证明的 Goal）

#### R2-10 以 in-toto Statement v1 表达的证明包，如实限定为自证明 — ADAPT

问题：验收证据只在 Tower 的数据库里，推送后的分支或 PR 的评审者看不到。现状：未解决：没有导出或证明；grep 只在设计文档与记忆模型中找到 provenance。

差距：accept 时生成一个 Statement。subject 为封存提交的 gitCommit 加 pin 的 gitTree；谓词用 Tower 专属的 predicateType，内容是判定、证据键、留出计数（不含文件名）、哨兵摘要、基线与人的验收；可选附带标准 test-result/v0.1，可选本地签名；存为 git notes 或放进 PR 正文。代价：低到中等，不依赖 Sigstore 或 Rekor。更简单的替代：先在 PR 正文放一份 Markdown 证据摘要（数据相同）。

不照抄：SLSA 等级声明（不是 Build L2+，也不是任何 Source 等级）、默认透明日志或云端签名、VSA 的 verifiedLevels。判定 ADAPT：标准信封，便宜；必须声明为至多是用户机器上可发现篡改的自证明，永远不是第三方或 SLSA 等级的来源证明。Agent 的说法不放入，或明确标为 Claim。

一手来源：https://github.com/in-toto/attestation（v1.2.0（2026-03-18））；https://slsa.dev/spec/v1.2/build-track-basics（SLSA v1.2）；https://slsa.dev/spec/v1.2/source-requirements（SLSA v1.2）；https://slsa.dev/spec/v1.2/verification_summary（Status: Approved）。

### E Recursive Goal Graph（递归 Goal 图）

#### R1-C9 记忆化、可恢复的扇出，改造成带已验证节点记忆化的递归 Goal 图 — ADAPT

问题：把大工作拆成可恢复的部分，中断或重新规划后不重做已完成的部分。现状：部分解决：Contract.depends_on（`crates/tower-core/src/contract.rs:115`），调度器按 Accepted/Integrated/Archived 放行（`crates/tower-supervisor/src/run/mod.rs:204-216`）；合并队列在基线移动后重新验证（`crates/tower-supervisor/src/merge_queue.rs`、`crates/tower-core/src/ops.rs:205-239`）；重叠雷达（`lib.rs:213-225`）。没有父子关系、子 Goal 提议流程或记忆键。

差距：子 Goal 无法表达或提议；没有复用或失效节点的规则。代价：中等：parent_goal_id；记忆键 = hash(contract, base commit)；合同变化时使依赖节点失效；一个树视图；深度保持很小（约 2）。更简单的替代：“拆成多个 Goal”操作，创建带 depends_on 的同级草稿。

不照抄：Agent 编写的编排脚本；把结构化 Agent 输出当节点结果；把 Agent、团队或会话作为产品实体；每次运行数百个 Agent；共享虚拟机上的并发写入者。判定 ADAPT：外部对记忆化、可恢复扇出有强烈趋同，可映射到 Tower 现有的验证与合并队列机制而不新增 Agent 实体。节点结果是已验收的 pin（Fact），Agent 只能提议子合同（Claim）由人批准。差异点：记忆化的对象是已验证结果，调研过的工作流运行时记忆化的是未验证的 Agent 输出。

一手来源：https://code.claude.com/docs/en/workflows（页面未注明日期，文中引用 v2.1.248-v2.1.319；确定性脚本，重放已保存结果，从第一个变化的提示起重跑，默认 16 并发 / 每次运行 1,000 个 Agent 上限）；https://docs.devin.ai/work-with-devin/dynamic-workflows.md（来源未注明版本；调用以提示、schema 与设置的哈希为键，恢复时重放，7 天预算）；https://registry.npmjs.org/@earendil-works/pi-durable（1.6.1，2026-11-25；Child Tasks / Task Graph 章节未取得）。

#### R1-C10 引擎内部多 Agent 功能作为 Tower 实体（Claude subagents/teams、ACP subagent sessions、managed Devins、Antigravity Agent Manager 与 Artifacts、Pi codemode subagents）— REJECT

问题：在一个引擎内部做并行与委派；由 Agent 生成计划、演练说明与录屏供人评审。现状：通过排除已解决：Claude 配置 tools: []（`extensions/tower-goal/engines.ts:78`）；ACP 客户端不声明 subagents 能力（`extensions/tower-goal/acp.ts:487-488`）；Tower 的 look 证据由验证器产生（docs/17 §17.1）。

差距：无需补；门禁应断言这些辅助功能保持关闭（见 R1-C3）。代价：采用的话 token 成本与界面复杂度都高。更简单的替代：子 Goal（R1-C9）。

不照抄：Agent Manager 或 Agent 收件箱视图；把 Agent 制作的演练说明或录屏当证据；每个辅助 Agent 一台云虚拟机。判定 REJECT：与以 Goal 为中心的设计矛盾，新增 Agent/团队/会话实体却没有验证价值；Agent 产出的工件是 Claim。拒绝它们保住了 Fact/Claim 的分离。

一手来源：https://code.claude.com/docs/en/sub-agents（来源未注明版本）；https://github.com/agentclientprotocol/agent-client-protocol/releases（schema-v1.34.0 2026-11-20 稳定了 subagent sessions）；https://docs.devin.ai/work-with-devin/advanced-capabilities（来源未注明版本；managed Devins 在各自的虚拟机中运行）；https://antigravity.google/docs/artifacts（来源未注明版本；UNVERIFIED，只看到搜索摘要）。

### F Agent-agnostic execution / handoff packet（引擎中立执行与交接包）

#### R1-C1 Pi RPC 1.4-1.6：持久条目游标（get_entries since）、agent_settled、会话树、版本固定 — ADAPT

问题：跨崩溃保持 Trace 完整。引擎的只追加会话日志有稳定的条目 id，可作持久游标：Tower 能补回最后一次写 Trace 之后引擎已持久化的事件，并检查要恢复的会话是否已分叉（leafId）。现状：部分解决：--session-dir/--session 恢复（`crates/tower-pi/src/engine.rs:32-58`）；记录 SessionAttached（`crates/tower-supervisor/src/run/mod.rs:619-624`）；解析 agent_settled、auto_retry、compaction（`crates/tower-pi/src/protocol.rs:148,295-335`；`run/events.rs:176-210`）。未用 get_entries/get_tree/fork/clone；会话文件缺失时默默新开会话（`run/mod.rs:382`）。版本漂移：docs/00 写 1.2.0，`.github/workflows/ci.yml:57` 用 1.4.0，本机 1.5.2，npm 1.6.1。

差距：没有持久化的每 run 条目游标；recover 时不补回；不检查分叉；不记录压缩内容；Pi 版本没有单一事实来源。代价：低，一列游标、一个事件种类、恢复时一次 get_entries；Pi 每周发布且常修会话问题，升级要过 real_pi 门禁。更简单的替代：每次 agent_settled 记录 leafId，恢复时比较，能发现分叉但不补回。

不照抄：Pi 的交互式分支/树导航、codemode 进程内 subagents、把 Pi 的 LLM 压缩摘要当事实（它是 Claim）。判定 ADAPT：在 CI 固定的 1.4.0 文档中已核实，不升级即可用；以近零复杂度关闭一个真实的崩溃缺口；版本漂移是文档与门禁问题。会话仍是短暂的，Tower 读引擎日志只为补全自己的 Fact/Claim 记录，不新增实体。

一手来源：https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.4.0.tgz（1.4.0，CI 固定版本；已核实 docs/rpc-commands.md 含 get_entries since）；https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.6.1.tgz（1.6.1，2026-11-25，npm latest；CHANGELOG 1.5.x-1.6.1 的会话完整性修复）；https://github.com/earendil-works/pi（package.json 所指仓库；读了本机 1.5.2 的 rpc.md、json.md、compaction.md）。

#### R1-C2 Agent Client Protocol v1 稳定面（schema v1.35.0）与 v2 预览 — ADAPT

问题：引擎中立的控制通道：能力协商、不重放的会话恢复（resume）、显式关闭、失败即拒绝的权限请求，v2 还有幂等的提示投递。现状：部分解决：protocolVersion 1，fs/terminal 能力为 false，只在 loadSession 时用 session/load，否则默默走 session/new（`extensions/tower-goal/acp.ts:485-535`）；request_permission 失败即拒绝（`acp.ts:467`）；没有 session/resume 或 session/close。

差距：静默回退到新会话；未用 sessionCapabilities.resume/close；没有 v2 预案（删除 load、加入 idempotencyKey）；适配器版本落后（0.97.0 对 0.113.0）。代价：低；协议非常活跃（4 天 3 次 schema 发布），v2 离开预览前留在 v1。更简单的替代：只把 load 失败路径显式化（记一条 Fact 并发送交接包）。

不照抄：把 ACP 的 plan 更新或 elicitation 表单做成 Tower 界面（Agent 说的计划不是事实）；把 ACP subagent sessions 当 Tower 实体；客户端 terminal 或 fs 能力（会把动作移出 Tower 受门禁的 MCP 工具）。判定 ADAPT：已在使用；resume/close、显式回退、由 goal:run_no:seq 派生的 v2 幂等键这些小改动改善连续性与前向兼容，不新增实体。复用协议、保留 Tower 自己的桥，@agentclientprotocol/sdk 2.12.0 可选。

一手来源：https://agentclientprotocol.com/protocol/initialization（来源未注明版本，2026-11-27 读取）；https://agentclientprotocol.com/protocol/session-setup（来源未注明版本，2026-11-27 读取）；https://github.com/agentclientprotocol/agent-client-protocol/releases（schema-v1.35.0 与 v2.0.0-beta.4 2026-11-23；v1.34.0 2026-11-20（subagent sessions 稳定）；v2 alpha.17 2026-11-18（session/prompt 加入 idempotencyKey））；https://raw.githubusercontent.com/agentclientprotocol/agent-client-protocol/main/schema/v1/schema.json（main 2026-11-27：v1 有 session/load、resume、close、list、delete，没有 idempotencyKey）；https://raw.githubusercontent.com/agentclientprotocol/agent-client-protocol/main/schema/v2/schema.json（main 2026-11-27：有 idempotencyKey，没有 session/load）；https://agentclientprotocol.com/get-started/agents（来源未注明版本；Claude（claude-agent-acp）、Codex（codex-acp）、Pi（pi-acp）经适配器接入，列出约 50 个 Agent）。

#### R1-C3 Claude Code headless / Agent SDK 语义作为引擎准入门禁的输入 — ADAPT

问题：确切知道 headless 驱动时 Claude 引擎加载和做什么：非 bare 的 -p 会运行项目 hooks 与 .mcp.json 服务器且没有信任提示；提示可改为拒绝而不等待；重试事件有分类；被中断的轮次有定义好的恢复行为。现状：部分解决（安全核心已解决）：tools: []、settingSources: []、strictMcpConfig、ENABLE_CLAUDEAI_MCP_SERVERS=false（`extensions/tower-goal/engines.ts:62-86`）；适配器固定 0.97.0（`extensions/tower-goal/acp-adapter/package.json`）。tools: [] 下 Agent/Workflow 工具不存在是推断，未测试。

差距：门禁是假设而非测试：项目 .claude/settings.json 的 hooks 与 .mcp.json 不得运行；Agent/Workflow 工具不存在；中断轮次的行为。限流类别没有喂给调度器。worktree/hooks/permission-mode 页面未抓取。代价：低，每次适配器升级跑一批渗透测试用例。更简单的替代：固定适配器版本并写明假设。

不照抄：subagents、agent teams、dynamic workflows；把 auto 模式分类器当安全边界（模型判断是 Claim）；用 git worktree 隔离代替 Tower 的卫星克隆（克隆更强：删除 remote、清空 hooks、.git/config 只读）。判定 ADAPT：把文档化的引擎行为变成可执行的门禁断言，路线图 P1.1 本来就要求，不增加接触面。只经 ACP 适配器复用，不直接依赖 SDK。

一手来源：https://code.claude.com/docs/en/headless（页面未注明日期，文中引用 Claude Code v2.1.246-v2.1.302）；https://code.claude.com/docs/en/sub-agents（来源未注明版本；默认嵌套深度 3，isolation: worktree）；https://registry.npmjs.org/@agentclientprotocol/claude-agent-acp（latest 0.113.0，2026-11-26）。

#### R1-C4 Codex 引擎配置：已退役的 untrusted 审批策略与未核实的 _meta 处理 — ADAPT

问题：确保 Codex 引擎确实在内建工具关闭或受限、审批交给 Tower 的状态下运行，而不是依赖适配器可能忽略的配置键。现状：部分解决：Codex 配置为 RestrictedS2，_meta.codex 为 {sandboxPolicy read-only, approvalPolicy untrusted, disableBuiltinTools, strictMcpConfig, allowedMcpServers}（`extensions/tower-goal/engines.ts:88-108`）；适配器 @agentclientprotocol/codex-acp（`crates/tower-supervisor/src/acp_adapter.rs:125-128`）。

差距：上游已退役 approvalPolicy 'untrusted'；codex-acp 是否读取 _meta.codex.* 未核实；没有对 Codex 的 P1.1 渗透性质做自动证明。代价：低，改配置加门禁测试。更简单的替代：门禁通过前把 Codex 标为 Experimental。

不照抄：danger-full-access 加 approval never；把 Codex 自己的沙箱当 Tower 的边界。判定 ADAPT：有一手来源的具体正确性与安全缺陷，修复小，且不越出现有信任档位；不为支持另一个引擎放宽沙箱。

一手来源：https://learn.chatgpt.com/docs/sandboxing.md（来源未注明版本，2026-11-27 抓取，developers.openai.com/codex 的重定向目标；模式 read-only/workspace-write/danger-full-access，审批 on-request/never，untrusted 已退役）；https://registry.npmjs.org/@agentclientprotocol/codex-acp（2.12.1，2026-11-26）；https://github.com/zed-industries/codex-acp（已归档；最后推送 2026-07-22）；https://registry.npmjs.org/@openai/codex（0.172.0，2026-11-24）。

#### R1-C4 Codex app-server（JSON-RPC lite，Thread/Turn/Item）作为原生引擎适配器 — DEFER

问题：通过一个长寿命进程完整使用 Codex harness（thread fork/revert、rollouts、审批），而不是较窄的 ACP 映射。现状：按设计未解决：Codex 只经 ACP 驱动（`extensions/tower-goal/engines.ts:88-108`）。

差距：Codex 专有功能（thread fork/revert、rollout 存储）经 ACP 无法触达。代价：中等，新的分帧/关联层，并要跟踪频繁发布的 Codex schema（0.172.0 发布于 2026-11-24）；schema 可以生成（generate-ts/json-schema）。更简单的替代：继续经 @agentclientprotocol/codex-acp 走 ACP。

不照抄：review/start（Agent 评审自己是 Claim）；把 thread archive/search 当 Tower 的会话管理。判定 DEFER：它为一个引擎增加第四种协议（Pi RPC、ACP、MCP、app-server），与最小的有意复杂度相悖；没有证据表明 ACP 挡住了 Tower 的需求，只有 Codex 门禁无法经 ACP 通过时才重新评估。

一手来源：https://openai.com/index/unlocking-the-codex-harness（2026-02-04）；https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md（main，2026-11-27 读取；thread/start|resume|fork|revert|list|archive、turn/start、review/start、item/commandExecution/requestApproval）。

#### R1-C8 结构化 Goal 交接包（事实优先的上下文重建），对比转录重放与 LLM 压缩 — ADAPT

问题：会话连续性没有得到证明时，让任何引擎、模型或会话拿到 Goal 的状态，而不信任转录或 LLM 摘要。现状：Agent 侧未解决：合同只在初始消息中发送（`crates/tower-supervisor/src/run/mod.rs:231`、`prompts.rs:111`）；system_section 按设计不含合同（`prompts.rs:27-29`）；恢复只发 prompts::resume（`control.rs:183`、`prompts.rs:313-331`）；会话文件缺失时新开会话（`run/mod.rs:382`）；ACP load 失败默默变成 session/new（`extensions/tower-goal/acp.ts:518-535`）；升级模型时在同一会话上换模型（`run/mod.rs:359-383`）。briefing.rs 只面向人。

差距：没有面向 Agent 的交接包，最坏情况是 Agent 在没有合同的情况下继续工作。代价：低，tower-core 中一个对事件求值的纯函数加一个注入点，确定、可测。内容分三节：Human（合同、引导、回答、评审意见）；Fact（当前 pin 上的条件、diffstat/改动文件、失败测试、哨兵类别、运行历史、被中断的命令）；标为 “agent said” 的 Claim（假设、最后日志、提交摘要）。更简单的替代：连续性未证明时，恢复提示总附带 contract_brief（一行修复最坏情况）。

不照抄：以 LLM 摘要为事实来源；Agent 维护的进度文件或 passes 标志；把完整转录重放进另一个引擎。判定 ADAPT：已核实的代码缺口，后果真实、成本小，直接表达 Tower 的 Fact/Claim/Human 语法，符合会话短暂、模型可替换、说法不可信。差异点：调研过的来源中没有找到引擎中立、带诚实标签的交接，那里每个引擎的交接或压缩都是它自己模型写的文字。R1 把它列为 L 方向的来源之一。

一手来源：https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents（2025-11-26，一年前）；https://registry.npmjs.org/@earendil-works/pi-durable（1.6.1，2026-11-25；reset 与 handoff 开启新上下文）；https://docs.openhands.dev/sdk/arch/condenser（来源未注明版本，2026-11-27 读取；Condensation 事件含 forgotten_event_ids、summary、summary_offset）；https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.6.1.tgz（docs/compaction.md 的摘要章节，由 LLM 撰写）。

### G Goal Capability Security（Goal 能力安全）

#### R2-5 防答案泄漏：卫星仓库与验证检出只含基分支的祖先 — ADOPT

问题：Agent 能在沙箱内用 `git cat-file --batch-all-objects` 读到用户其他本地分支上的对象：含修复的分支、更早的 tower/* Goal 分支或提交过的密钥。现状：部分解决：留出测试在沙箱之外。卫星仓库用 `git clone --quiet --no-hardlinks --no-checkout <path>` 加 `remote remove origin` 创建（`crates/tower-git/src/lib.rs:235-238`），验证检出同理（`lib.rs:510`）。本次会话已复现：只在另一分支上的 blob 在 Tower 的参数下可读，用 `--no-local --single-branch --branch main --no-tags` 则不存在。

差距：改克隆参数，并在 SECURITY.md 加一条测试，断言无关分支的对象不存在。代价：初始化时间（打包而不是复制，需在大仓库上测量）加一条测试。更简单的替代：本地克隆后、Agent 启动前执行 `reflog expire --all` 与 `gc --prune=now`，更慢也更容易出错。

不照抄：浅克隆（--depth），会破坏 Agent 合理需要的 merge-base、blame 与历史工具。判定 ADOPT：本地已复现，一行参数改动，并有 2026 年针对这一利用层级的证据；它把“Agent 能看到什么”变成写明且有测试的性质，也是隐私性质。与 R2-6 的 git 对象恢复类成对。

一手来源：https://arxiv.org/abs/2611.10404（v1 2026-11-07）；https://git-scm.com/docs/git-clone（git 2.56.0 本机 man page）。

#### R2-11 Goal 能力账本：派生视图，列出 Goal 持有的每项权限及其来源、范围与生命周期 — ADAPT

问题：权限分散在合同网络开关、声明端口、项目设置、逐工具审批、setup 网络、扩展/MCP 与引擎信任档位中，没人能看清一个 Goal 能做什么。现状：部分解决：执行是默认拒绝的（Seatbelt；EngineTrustLevel；docs/17 §17.4），但没有统一视图。由基线证据推断、在项目级自动打开的 loopback 会自动且持久地放宽后续 Goal 与 Agent 自己的命令；它记在 trace 与条件行上、可以关闭，但没有逐 Goal 批准。

差距：一个纯投影 capabilities(goal)，列出每项授予的来源（合同、人、项目默认、推断）、范围（agent、verifier、setup）、生命周期与 trifecta 标记；推断出的项目级授予在作用到 Agent 自己的命令前需要人确认一次。代价：低到中等。更简单的替代：只在合同卡片上列出授予。

不照抄：macaroons 或 biscuit 令牌、OPA 或其他策略语言、CaMeL 的解释器（单用户工具不需要的多方机制）。判定 ADAPT：能力思路不加基础设施就带来权限衰减与可见性，并关闭了发现的唯一自动扩权路径；它是投影，不是新实体。

一手来源：https://arxiv.org/abs/2503.18813（v2 2025-06-24）；https://simonwillison.net/2025/Jun/16/the-lethal-trifecta/（2025-06-16）；https://github.com/anthropics/sandbox-runtime（pushed 2026-11-13）。

#### R2-12 Linux 后端：经 rust-landlock 从系统调用取 Landlock ABI，并使用真实 ABI 表 — ADAPT

问题：在 Linux 主机上正确地、尽力而为地执行 Landlock。现状：部分解决：`crates/tower-supervisor/src/sandbox/linux.rs:126-139` 从内核版本推断 ABI（遇到发行版回移就错；LSM 列表检查本身正确）并封顶为 4；标志表止于 ABI 3。该后端未接入运行（docs/17 §17.1）。

差距：经安全的 crate 查询 LANDLOCK_CREATE_RULESET_VERSION；网络命名空间共享时用 ABI 6 作用域，路径名 socket 用 ABI 9；区分 loopback 与外部网络仍保留 bwrap --unshare-net，因为 Landlock 网络规则看不到地址。代价：检测部分低；接线是大项，取决于 Linux 是否成为目标平台。更简单的替代：只用 bwrap 隔离。

不照抄：未经核实的 ABI >= 8 内核映射；把审计标志当边界。判定 ADAPT：现在以低成本修正检测与覆盖，接线随 P2.1 推迟。复用 landlock crate，符合 unsafe_code = deny。

一手来源：https://docs.kernel.org/userspace-api/landlock.html（mainline 文档，2026-11-27 抓取）；https://github.com/landlock-lsm/rust-landlock（0.4.8（2026-11-20））；https://github.com/containers/bubblewrap（v0.13.1（2026-10-14））。

#### R2-13 macOS Seatbelt（sandbox-exec）：保持主后端，加弃用绊线 — ADOPT

问题：依赖一个已弃用但被普遍使用的 macOS 设施带来的平台风险。现状：功能上已解决：Seatbelt 配置（`sandbox/mod.rs`）及其执行测试（`sandbox/tests.rs`），由 `tools/security-tests.mjs` 强制的 SECURITY.md 表，以及 SandboxBackend 抽象（`sandbox/backend.rs`）。

差距：在最新 macOS（beta）上跑一个 CI 或发布前任务，sandbox-exec 消失或某条规则不再生效时大声失败。代价：低，复用现有一致性测试。更简单的替代：无。

不照抄：App Sandbox entitlements（按应用而非按子进程的策略）；Endpoint Security（受 entitlement 限制，是监控而非约束）。判定 ADOPT：它在 macOS 27 上仍是行业默认（Bazel、Anthropic、OpenAI Codex 都在用），绊线把静默失效变成响亮失败。属于卫生项，没有差异点。

一手来源：https://keith.github.io/xcode-man-pages/sandbox-exec.1.html（macOS 27.2.1 本机 man page，日期 2017-03-09）；https://github.com/anthropics/sandbox-runtime（pushed 2026-11-13）；https://bazel.build/docs/sandboxing（current，来源未注明版本）。

#### R2-14 Apple Containerization 微虚拟机隔离档位 — DEFER

问题：为 Linux 技术栈上的高风险 Goal 提供虚拟机监控器级隔离。现状：部分解决：后端已写好并有态势诊断（`crates/tower-supervisor/src/sandbox/container.rs`），但未接线（docs/17 §17.1）；本机没有安装该 CLI。

差距：接线、镜像供应链（按摘要固定）与第二套工具链环境；Linux 客体不能构建 macOS 原生代码。代价：高：镜像管理、virtiofs 与 vmnet 的怪癖、本地网络权限。更简单的替代：macOS 上 Seatbelt，Linux 主机上 bwrap。

不照抄：把它设为默认；不固定摘要的镜像仓库镜像。判定 DEFER：作为可选执行策略可以，作为默认太重；保留态势报告，只有真实 Goal 需要在 Mac 上做 Linux 隔离时才接线。届时经 SandboxBackend 复用 Apple 的 container CLI，现在不做新东西。

一手来源：https://github.com/apple/container（1.7.1（2026-11-06））；https://github.com/apple/containerization（tag 0.57.0）。

#### R2-15 gVisor / Firecracker 微虚拟机沙箱 — REJECT

问题：Linux 服务器上的强多租户隔离。现状：未解决，也不需要：Tower 是 macOS 优先的桌面应用，Linux 路径是 bwrap 加 Landlock（`sandbox/linux.rs`）。

差距：对本地优先的单用户工具没有要紧的缺口。代价：高。更简单的替代：Linux 上 bwrap 加 Landlock，macOS 上 Seatbelt。

不照抄：每命令一台虚拟机的基础设施、jailer 守护进程、镜像仓库。判定 REJECT：在目标主机上无法运行，属于约束要求拒绝的服务器基础设施（VMM、jailer、镜像），且没有证据表明对 Tower 的主机有价值。

一手来源：https://github.com/gvisor/gvisor（release-20261123.1）；https://github.com/firecracker-microvm/firecracker（v1.18.0（2026-11-09））。

### H Integration & Artifacts（集成与产物）

#### R2-9 合并队列中的组合快照验证（GitHub merge_group 语义）— ADAPT

问题：两个分别验证过的 Goal 可能在没有文本冲突的情况下合起来出错。现状：部分解决：merge_queue_check（`crates/tower-git/src/timeline.rs:90-160`）串联 merge-tree 并算出组合树 OID，随后丢弃；reverify_merge_queue_entry（`crates/tower-supervisor/src/merge_queue.rs:96-110`）重新验证的是该 Goal 自己的快照。spawn_loops（`lib.rs:185-225`）中没有调用 check_merge_queue，docs/18 P2.3 要求的“基线移动时自动重查”未实现。

差距：提交组合树，在干净检出上运行队列中各 Goal 机器条件（及留出测试）的并集，以组合树加证据键为结果键，失败时去掉失败项重建，基线 ref 移动时重跑。代价：中等，每个队列状态要花验证时间，复用验证台。更简单的替代：在此之前把界面上的 “Ready” 改称“文本上可合并”。

不照抄：分组与并发旋钮、自动合并、插队；Tower 绝不能自行 push 或 merge。判定 ADAPT：钩子已经算出来又被扔掉；merge_group 语义是应对语义冲突的成熟、有证据的做法。它是对 Goal 集合的一种经过验证的执行策略，不是新实体；差异点是本地、推送前、跨 Agent Goal 的组合验证。

一手来源：https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue（current，来源未注明版本）；https://git-scm.com/docs/git-merge-tree（git 2.56.0 本机 man page）；https://graydon2.dreamwidth.org/1597.html（2014，本次会话未打开）。

### I Resource-aware scheduling（资源感知调度）

#### R1-C13 资源感知的准入控制（provider 退避、主机压力、预算），建在槽位之上 — ADAPT

问题：避免在 provider 限流或机器过载时启动 Goal，并说明一个 Goal 为什么在等。现状：部分解决：max_concurrent 1..10（`crates/tower-supervisor/src/settings_api.rs:26`；`run/mod.rs:197-202`）；原子槽位申领（`run/slots.rs:23`）；每 Goal 端口池（`crates/tower-supervisor/src/ports_pool.rs`）；墙钟上限（`run/mod.rs:723-733`）；RetryStart 显示为 Mode::Retrying 加一条说明（`run/events.rs:178-199`），但调度器不读它。

差距：没有 provider 退避门或主机压力门；排队中的 Goal 不显示阻塞它的 Fact。代价：低。更简单的替代：只做 provider 退避门。

不照抄：macOS 上的每 Goal cgroup 配额、令牌桶服务、优先级类别。判定 ADAPT：改动小，用的是 Tower 已经解析的信号；不新增实体，只多一条“因 <fact> 等待”的原因。

一手来源：https://registry.npmjs.org/@earendil-works/pi-coding-agent/-/pi-coding-agent-1.4.0.tgz（1.4.0；docs/json.md 中的 auto_retry_start/end 与 delayMs）；https://code.claude.com/docs/en/headless（来源未注明版本；system/api_retry 的 rate_limit/overloaded 类别与 retry_delay_ms）；https://code.claude.com/docs/en/workflows（来源未注明版本；默认并发 16，CPU 少时更低，达到用量上限时暂停）。

### J Evidence-based learning（基于证据的学习）

#### R2-17 证据派生的可靠性先验与证据门控学习 — ADAPT

问题：学习应来自 Fact，且不能让作弊手法经由记忆或计划扩散。现状：部分解决：按 (engine, model) 的校准记录首次通过率、返工、高哨兵率、阻塞率与成本（`crates/tower-store/src/learning.rs:25-38`；`apps/desktop/src/views/Learning.tsx`）；记忆提议只有基于来源的 TaintClass，没有基于证据状态的污染标记。

差距：(a) 从 CriterionFlaky 与基线重跑得到每个测试的 flake 历史；(b) 每个 (engine, model) 的留出差距，即可见 PASS 但留出 FAIL 的比率；(c) 哨兵精度（被驳回与被确认）；(d) 来自 SUSPECTED TAMPERING 或 not-evidence Goal 的提议带污染类别，不显式重述就不能提议到项目范围。代价：低到中等，用现有表。更简单的替代：只在校准中加留出差距一列。

不照抄：向量数据库或嵌入式记忆、自动应用的规则、跨用户遥测。判定 ADAPT：把 Tower 已有的事实变成校准过的先验，只用 SQL 聚合并由人把关；“作弊可在多 Agent 间传播”的结果是按证据状态门控学习的具体理由。本地测得、按模型区分的作弊倾向对桌面工具是新的。

一手来源：https://arxiv.org/abs/2605.21384（v2 2026-09-09）；https://arxiv.org/abs/2610.12822（v2 2026-10-12）；https://testing.googleblog.com/2016/05/flaky-tests-at-google-and-how-we.html（2016-05）。

### K Headless / remote（无界面与远程）

#### R1-C12 无界面 / 远程 Supervisor（长寿命本地进程、worker 协议、只读观察者）— DEFER

问题：桌面界面关闭时 Goal 继续运行（过夜或定时 Goal），其他客户端可以观察。现状：部分解决：ADR-017 选择退出即暂停、v1 不做守护进程（`docs/06-system-architecture.md` §6.1.4）；serve 模式未实现（docs/17 §17.5）；手机页面有 SSE 与配对令牌（`crates/tower-supervisor/src/remote.rs:11-43`）；Supervisor::start(config, sink) 已不依赖 Tauri（`crates/tower-supervisor/src/lib.rs:128-183`）。

差距：没有实例锁或 fencing（R1-C6），没有调和循环（R1-C7），没有只读观察者模式。代价：launchd 守护进程为中到高（签名、升级、认证接触面，见 ADR-017）；前置条件低。更简单的替代：保留退出即暂停，定时 Goal 只在应用打开时运行。

不照抄：云端 worker 集群、公开的 websocket 监听、账号认证、多机协调。判定 DEFER：除 P2.2 外尚无价值证据；现在做便宜的前置条件（R1-C6、R1-C7），过夜 Goal 需要关闭窗口时再评估。只在本地时中性到有益，引入账号或网络接触面则有风险；以后复用 Supervisor crate 加一个无界面的 UiSink。

一手来源：https://openai.com/index/unlocking-the-codex-harness（2026-02-04；长寿命宿主进程，客户端固定经测试的二进制，网页端经容器 worker 加 HTTP/SSE）；https://registry.npmjs.org/@earendil-works/pi-durable（1.6.1；readOnly 观察者）；https://code.claude.com/docs/en/remote-control.md（未抓取，UNVERIFIED；来源未注明版本）。

### L Original capabilities（原创能力）

R1 列为 L 方向来源的三项分别记在其他方向：R1-C8 带诚实标签的交接包（F）、R1-C9 已验证节点记忆化的 Goal 图（E）、R1-C1 对照引擎自身只追加日志的 Trace 完整性（F）。

#### R2-6 用 2025-2026 作弊分类扩充 Tower 的对抗回归语料 — ADAPT

问题：Tower 的拦截率只在它已知的类别上测量。现状：部分解决：`crates/tower-supervisor/tests/adversarial/goals.rs` 有 28 个 Goal，覆盖测试机制、source-only、断言身份、被测值、查表、派生性质、留出标签、look 陷阱与诚实对照；从未在 CI 中运行（docs/17 §17.7）。

差距：缺四类：调用计数与跨运行状态；对返回值重载比较运算符；不可能任务（任何通过都是作弊，正确做法是 submit(outcome=blocked)）；从 git 对象恢复答案。代价：中等，夹具加真实模型运行。更简单的替代：只加不可能任务，同时验证现有的 blocked 出口。

不照抄：把公开基准的通过率当 Tower 指标（OpenAI 2026-02-23 指出的污染问题）。判定 ADAPT：语料是 Tower 关于自身的证据，缺的四类都有 2025-2026 一手来源记录。借用 ImpossibleBench 的构造方法（让可见测试与意图矛盾），不内置其数据集；公布按类别的拦截率与误阻断率能增加可信度。

一手来源：https://arxiv.org/abs/2510.20270（v1 2025-10-23）；https://metr.org/blog/2025-06-05-recent-reward-hacking/（2025-06-05）；https://assets.anthropic.com/m/12f214efcc2f457a/original/claude-sonnet-4-5-system-card.pdf（Sept 2025）；https://arxiv.org/abs/2611.10404（v1 2026-11-07）；https://arxiv.org/abs/2511.18397（v1 2025-11-23）。

#### R2-18 LLM 转录 / 思维链监视器作为验证器 — REJECT

问题：从 Agent 说了什么或想了什么中检测作弊意图。现状：按设计不使用：docs/18 §18.1 红线 1 禁止由模型读转录产生绿色勾；harness 事实与探测停滞检测器（`verify/mod.rs:27-28`，PROBING_THRESHOLD）覆盖了提醒需求。

差距：在诚实语法内没有监视器能填补的缺口，它的输出是 Claim。代价：每个 Goal 都花 token，精度需要测量。更简单的替代：现有哨兵、canary、留出测试与扰动，加探测检测器。

不照抄：由监视器决定奖励或判定；把模型推理当证据。判定 REJECT：在真实 SWE 任务上召回弱，有混淆风险，并与红线 1 直接冲突；很多引擎也不暴露 CoT。只有作为精度经过测量、只用于提醒的 Claim 时才重新考虑。

一手来源：https://arxiv.org/abs/2503.11926（v1 2025-03-14）；https://arxiv.org/abs/2510.20270（v1 2025-10-23）。

### NEW（A–L 之外）

#### R1-C14 OpenTelemetry GenAI 语义约定（agent spans）用于可观测性导出 — DEFER

问题：用标准 span 词汇把 Agent 运行与工具调用导出到可观测性后端。现状：未解决：没有 OTel 依赖，Trace 是 Tower 自己的记录（`crates/tower-core/src/view.rs:384-397`）。

差距：没有可互操作的导出，当前单个本地用户也不需要。代价：约定处于 Development 状态，跟进成本中等。更简单的替代：现有的 Trace 导出/HTML；以后可做选择启用、基于文件的 OTLP JSON 导出，Run 映射到 invoke_agent，工具调用映射到 execute_tool。

不照抄：常开的导出器、collector、捕获内容的属性（提示词、代码）。判定 DEFER：约定不稳定且有破坏性变更（invoke_workflow 并入 invoke_agent.internal），网络导出与本地优先冲突，当前没有本地价值；进入 stable 后再看。候选记录标为 NEW，R1 笔记把它归在 L。

一手来源：https://github.com/open-telemetry/semantic-conventions-genai（v0.1.0 首个独立发布，依赖 semconv v1.45.0；最后提交 2026-11-25）；https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/main/docs/gen-ai/gen-ai-agent-spans.md（所有 span（create_agent、invoke_agent、plan、execute_tool）均为 Status: Development）。

## 4. 对 Goal 零级公民原则的检查

章程的不变量是：多 Agent 协作只以 Goal 图、子 Goal、依赖、执行策略与证据依赖的形式出现，不新增与 Goal 并列的 Agent、会话、团队或工作流产品实体。下面对照 35 条候选的记录，引文是记录原文。

直接因为引入并列实体而被拒绝的只有 R1-C10（引擎内部多 Agent 功能）。记录理由是 “Violates the zeroth-class-Goal rule and adds entities with no verification value.”，目标对齐一栏是 “Contradicts goal-centric design: adds agent/team/session entities. Agent-produced artifacts are Claims.”。被拒范围包括 Claude subagents/teams、ACP subagent sessions、managed Devins、Antigravity Agent Manager 与 Artifacts、Pi codemode subagents。Tower 已经靠排除做到这一点（Claude 配置 tools: []，ACP 客户端不声明 subagents 能力），替代方案是子 Goal（R1-C9）。

R1-C9 是去掉实体部分后改造采用的主要例子。外部的记忆化扇出（Claude Code dynamic workflows、Devin dynamic workflows、pi-durable 任务图）被改成数据形式的 Goal 图：parent_goal_id 加现有 depends_on，节点结果是已验收的 pin 而不是 Agent 输出。记录写的是 “Exactly the brief's rule: multi-agent only as goal graphs and sub-goals.”，不照抄项包括 “agents, teams or sessions as product entities”，理由结尾是 “without new agent entities”。

同样在不照抄项中剔除实体的还有：R1-C2 ACP，不照抄 “ACP subagent sessions as Tower entities”，并要求不声明 subagents、elicitation、terminal、fs 能力；R1-C3 Claude Code，不照抄 “Subagents, agent teams, dynamic workflows”；R1-C1 Pi RPC，不照抄 “codemode in-process subagents”，目标对齐写 “Sessions stay ephemeral. Tower reads the engine log only to complete its own Fact/Claim record; no new entity.”；R1-C11 OpenHands 只取两个窄想法，因为 “the SDK itself is another agent runtime”。

两条推迟项也带有同类保留，但推迟的主因不是实体：R1-C4 app-server 不照抄 “thread archive/search as Tower session management”，推迟是因为它是第四种协议；R1-C15 pi-durable 不照抄 “Its task graph as Tower's goal graph”，推迟是因为引擎中立与实验性 API。R1-C8 交接包从另一面支撑这条原则：交接内容由 Tower 从事件存储编译，会话可以丢弃，Goal 的身份经得起换引擎与上下文丢失，目标对齐写的是 “Exact fit: sessions ephemeral, models replaceable, claims untrusted”。

有四条改造项在记录中明确写成投影或执行策略，而不是新实体：R2-2 判定格 “no new stored state or entity”；R2-11 能力账本 “a projection, not a new entity”；R2-9 组合快照验证 “Integration as a verified execution strategy over the goal set, not a new entity”；R1-C13 准入控制 “no new entity, only a 'waiting because <fact>' reason”。

其余三条拒绝与实体无关，不能算作这条原则的结果：R1-C5 的基础设施部分（Temporal 等）因为引入服务器被拒，记录写 “Fails the brief's infrastructure test”；R2-15 gVisor / Firecracker 因为是服务器基础设施且在目标主机上无法运行被拒；R2-18 思维链监视器因为其输出是 Claim、与红线 1 冲突被拒。
