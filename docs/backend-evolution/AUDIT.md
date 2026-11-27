# 后端演进 · 审计（AUDIT）

> 本文是 2026-11-27 对 Tower 全部非前端部分所做审计的中文总结。原始英文记录（每条发现的执行路径、根因、影响、建议修法、建议测试与复核结论）在 `evidence/audit-findings.md`，各审计线的笔记在 `evidence/audit-notes/`，处置与状态在 `FINDINGS.md`。

## 范围、方法与证据等级

审计范围是 Tower 的全部非前端部分：所有 Rust crate、Supervisor 与运行时、Pi RPC 与 ACP、`extensions/tower-goal`、验证与证据、沙箱、SQLite 与事件日志及迁移、git 与快照及合并队列、调度、学习、远程（手机页）、构建与 CI、测试、文档。前端的视觉、布局与交互不在范围内。基线树为 `8579256`；审计笔记中标注的 `2cedd27` 是审计时 worktree 所在的提交，树相同，文中行号都以这棵树为准。审计日期 2026-11-27。

方法是 7 条只读审计线：DOM（领域模型）、RT（运行时与 Supervisor）、SEC（沙箱与安全）、VER（验证与证据）、PST（持久化与 git）、ENG（引擎、ACP 与学习）、DOC（文档、构建与 CI）。每条线给出架构概述、状态矩阵和发现记录。审计不改仓库，实验只在会话临时目录里用合成数据进行，例如合成 HOME、合成仓库，以及逐行移植自 `sandbox/mod.rs::profile()` 的配置生成器。7 条线共 107 条记录：DOM 13、RT 19、SEC 12、VER 16、PST 16、ENG 15、DOC 16。中等及以上的每条发现由两位复核者独立复核，一位从反驳（refute）视角、一位从挑战（challenge）视角，各自给出是否成立、严重度、是否已有缓解、是否已写进文档；低级与信息级未复核。最后由完整性评审检查覆盖缺口、跨线重叠与矛盾，并抽查复现了其中一项（git-lfs）。

登记表 `FINDINGS.md` 按根因把这些记录与其他来源的发现合并为 F-001 至 F-083。本文提到发现时用 F-ID，在各审计线一节中第一次出现时于括号里给出该线的审计别名，完整性评审与跨线结论两节也在需要时给出。严重度与证据等级以登记表为准，不以各线自己的措辞为准。

证据等级分三档。“已复现（审计）”指审计时在临时目录里用实验复现过；“路径已证”指沿代码路径逐步追踪，每一步都有 file:line，但没有运行实验；“疑似”指推理成立，但依赖一个未验证的前提。中等以上的发现若两位复核者都没有驳倒，登记表记为“复核确认”。这些都还不是“已确认缺陷”：只有本工程自己写出先失败、修复后通过的回归测试，才把一条发现记为已确认缺陷，实施时第一步就是写出这个失败测试。

状态矩阵中的状态（VERIFIED、IMPLEMENTED、PARTIAL、DOCUMENTED_ONLY、UNVERIFIED）是审计者的原词，按各线自己的视角给出，同一功能在不同线中可能不同。例如 flaky 重跑在 DOC 记 VERIFIED，在 VER 因标记从不持久化记 PARTIAL。SEC 矩阵中的 E1–E6 是 SEC 笔记里的实验编号。

## DOM：领域模型

依赖方向是干净的（tower-core ← tower-store ← tower-supervisor），所有生命周期写入都经过 `Store::transition` → `lifecycle::apply`，StateChanged 投影拒绝过期的 `from`，审计没有找到测试之外的直接状态写入。验收门对工作区漂移和 Agent 的 pin 把戏是稳健的：它要求 verified_pin == pin == 一次新的实时快照，封存时再核对取回的 pin。主要缺口在证据绑定什么：验证只绑定 pin，不绑定合同修订、标准命令或验证运行，人工勾选什么都不绑定，所以评审中修订合同、或跨返工留下的旧勾选，仍能通过验收，提交里还写着 Tower-Verified 尾注（F-010（DOM-01）、F-011（DOM-03））。Goal 也还不是 Agent 接受简报的单位：意图、标准与约束只随第一次运行的调度消息送达（F-028（DOM-02））；会话句柄按 Goal 存一份、不分引擎，换引擎会覆盖 Pi 的会话记录，审计复现了桥接一侧（F-029（DOM-04））。文档声称的不变量中，I1 被 InReview→Archive 边打破（F-050（DOM-06）），I3 只做到修订时版本号递增，I8 没有实现；depends_on 只是调度过滤（F-049（DOM-05））；合并队列的重新验证永远无法运行（F-031（DOM-07））。结论：生命周期核心健全，快乐路径测试充分；证据与 Goal 修订之间的绑定是主要的架构缺口，跨 Goal 与身份延续的功能只做了一部分。

| 功能 | 文档声称的位置 | 实际状态 | 证据要点 |
|---|---|---|---|
| 唯一的生命周期转换函数 apply() 用于每次状态写入 | lifecycle.rs 头注释；docs/17:148；docs/03 I5 | VERIFIED | 25 个调用点都经 Store::transition → apply（events.rs:315-331）；store 本身不复查边（F-053（DOM-12）） |
| I1 只能经验收或放弃归档 | docs/03 §3.3 I1；docs/17:148 | PARTIAL | lifecycle.rs:219 有 InReview→Archive，界面 GoalActions.tsx:60 提供该操作（F-050） |
| I2 工作区变化后 verified/accepted 失效 | docs/03 §3.3 I2 | PARTIAL | 只在验收时惰性比较 verified_pin 与实时快照（actions.rs:391-404），无自动转 Verifying，进度用滞后的 pin（F-014（DOM-09）） |
| I3 合同不可变、修订带版本与说明、验收记录合同版本 | docs/03 §3.3 I3 | PARTIAL | 修订时 version+1（lib.rs:634），但没有修订说明，证据与封存不带版本，证据不失效（F-010） |
| I4 有效提交与 Withdrawn 边 | docs/03 §3.3 I4；lifecycle.rs Transition::Withdrawn | PARTIAL | run/events.rs:392 置 submitted 后从不重置，Withdrawn 从不发出（死边 lifecycle.rs:207,214）；pin 在 settle 后取，证据不受影响 |
| I6 返工上限 | docs/03 §3.3 I6 | VERIFIED | verify/mod.rs:484 can_rework；flow.rs failed_verification_is_handed_back_as_rework |
| I7 每个 Goal 至多一个活动运行 | docs/03 §3.3 I7 | IMPLEMENTED | inner.runs 与 Starting 认领（slots.rs:13-44），begin 在 store 锁下执行 |
| I8 依赖无环 | docs/03 §3.3 I8 | DOCUMENTED_ONLY | contract.rs validate、lib.rs ratify/amend 与 Tauri 命令都没有环检查（F-049） |
| 跨 Goal depends_on | ROADMAP.md Shipped；docs/17 §17.5；docs/18 P2.3 | PARTIAL | 只在调度中把关（run/mod.rs:204-217），恢复可绕过，不传播失败，无 supervisor 测试 |
| 合并队列冲突预测 | ROADMAP.md；docs/18 P2.3 | IMPLEMENTED | merge_queue.rs:55-94 加 tower-git merge_queue_check（git merge-tree） |
| 合并队列重新验证（含基线移动后自动） | docs/18 P2.3；merge_queue.rs 头注释 | PARTIAL | 从 Accepted 手动 reverify 总是失败（F-031），没有自动触发 |
| 崩溃/退出恢复 | docs/06 §6.1.6；lib.rs recover | VERIFIED | lib.rs:246-282 与 flow.rs 测试；半准备的工作区不恢复（F-032（DOM-08）） |
| 验收门（verified pin == 实时快照、人工标准已勾、git 身份） | docs/17 §17.3 第 9 步 | VERIFIED | actions.rs:367-470 与 flow.rs 测试；不绑定合同版本与人工勾选的 pin（F-010、F-011） |
| 每种暂停原因恰有一条出路 | lifecycle.rs PauseReason 文档；docs/03 §3.2.1 | PARTIAL | 有 pause_options 表（actions.rs:20-38），on_pause_choice 不强制（F-051（DOM-10）） |
| 合同修订在下一次运行生效 | lib.rs:621 文档注释 | PARTIAL | 扩展执行的 scope、autonomy 与验证器执行的 criteria 生效；只在提示中的 intent、done_when、constraints、stop_conditions 从不重发（F-028） |
| Goal 身份经得起换引擎与会话丢失 | docs/backend-evolution/CHARTER.md；docs/17:77 | PARTIAL | 事件日志与合同延续；会话句柄不分引擎且被覆盖（F-029，复现了桥接一侧）；简报不重发（F-028） |
| 范围栅栏 | contract.rs 头注释；docs/17 §17.4 | IMPLEMENTED | 扩展在越界写入前询问；scope_violation 哨兵为 HIGH（sentinel.rs:489），触发 SentinelHigh 暂停 |
| 预算软/硬上限 | contract.rs Budget | PARTIAL | 只在工具启动时检查（run/events.rs:455-480），长回合可超出 hard_usd |
| stop_conditions / constraints / done_when | contract.rs 字段文档；docs/03 stop_condition 暂停原因 | PARTIAL | 只在提示中（prompts.rs:113-186）且只在第一次运行的简报里；PauseReason 中没有 docs/03 的 stop_condition |
| 集成监视与 24 小时自动归档 | docs/17 §17.3 第 11 步 | IMPLEMENTED | pr.rs:133-167 check_integrations |

## RT：运行时与 Supervisor

Supervisor 是 tokio 多线程运行时，`Inner` 里用 std Mutex 持有状态：一个 SQLite 写者加 WAL 读池，以及 runs、starting、verifications、verify_again 等映射；持久真相是事件日志，其投影按 tower-core 的生命周期边校验。运行要么经有准入检查的调度器（schedule_inner），要么经没有上限的 start_run（claim_one），两者走同一条启动管线（准备工作区、联网 setup、端口、引擎 spawn、slots::begin），其中只有 begin 复查生命周期状态。审计没有找到锁顺序反转；并发回答、重复恢复与验收的栅栏是健全的，按 pin 防过期结果（验收重新快照并要求 verified_pin == pin）也正确。主要弱点在跨 await 点的状态：启动过程中不复查状态（F-052（RT-05、RT-07）），“Paused 意味着没有运行”不被强制（F-055（RT-09）），取消会留下做了一半的工作和孤立的工作区目录（F-032（RT-02）、F-038（RT-01）），端口、停滞卡片、verify_again 等 Goal 级资源在终态转换时不释放（F-060（RT-04）、F-059（RT-11）、F-031（RT-12、RT-13））。预算只在消息或回合结束时按引擎报告的会话成本检查，墙钟上限从每次运行自己的开始时间计（F-039（RT-03））；返工、请求修改与 CI 修复的启动绕过 max_concurrent，验证没有并发上限（F-057（RT-06））。结论：核心生命周期与证据栅栏细致且大体正确；并发与恢复的边缘（手机超时、退出与启动、启动管线、合同修订、预算）有多条高严重度路径会留下错误的生命周期或证据状态，且都没有作为已知问题写进文档。

| 功能 | 文档声称的位置 | 实际状态 | 证据要点 |
|---|---|---|---|
| 每次启动都经准入（max_concurrent） | docs/04-lifecycle.md:973 | PARTIAL | 调度器与恢复用 Starting::claim(Some(max))，返工、请求修改、CI 修复走 claim_one（run/mod.rs:410）（F-057） |
| 暂停/放弃能中止进行中的启动 | docs/04-lifecycle.md:975 | PARTIAL | 只有 slots::begin（slots.rs:80）设栅栏，准备、setup、端口、引擎 spawn 照常执行（F-052） |
| 验证槽池 k=2 | docs/13 L198-209 | DOCUMENTED_ONLY | verify::start 没有上限 |
| 成本预算（软/硬上限） | docs/17-implementation.md:91 | PARTIAL | 只在回合结束时 check_budget，按会话整体覆盖，ACP 桥成本每进程清零，没有测试引用 hard_usd（F-039） |
| 墙钟预算 | docs/17-implementation.md:91；docs/06 | PARTIAL | 看门狗按每次运行的 run.started 计（run/mod.rs:724），不按 Goal 累计 |
| 返工时模型升级 | ROADMAP.md:28；docs/17 §17.4 | IMPLEMENTED | engine_config 追加 ModelEscalated（run/mod.rs:372），没有专门测试 |
| 每个 Goal 的端口块 | ROADMAP.md:17；docs/18 P1 | PARTIAL | 分配由 isolation.rs:427 测试覆盖；自动归档与启动中放弃时泄漏，retain_active 未被调用（F-060） |
| 崩溃恢复：Running→AppQuit 暂停后自动继续 | ADR-017；CHANGELOG [Unreleased] | IMPLEMENTED | lib.rs:246 recover 与 flow.rs:1681 测试；恢复阻塞应用启动（F-056（RT-18）） |
| 退出时暂停运行中的 Goal 以便恢复 | apps/desktop/src-tauri/src/lib.rs:632 | PARTIAL | shutdown 忽略正在启动的 Goal，并重跑调度器（F-052） |
| 定时 Goal，槽位认领幂等 | docs/18 P2.2；CHANGELOG | VERIFIED | schedule.rs:403 与 :470 的测试、flow.rs:1415 测试；实例之间没有重叠保护 |
| 合并队列重新验证 / 基线移动后重新验证 | docs/18 P2.3；docs/17 §17.5 | PARTIAL | reverify_merge_queue_entry 在 Accepted 上因非法边失败（F-031），没有基线移动触发 |
| 按快照 pin 防过期结果 | apps/desktop/DESIGN.md；docs/07 | IMPLEMENTED | 验收要求 verified_pin == pin 并重新快照（actions.rs:391），goals.rs:263 标记过期 |
| 按合同版本防过期结果 | 理念：证据只在验证范围内有效 | DOCUMENTED_ONLY | ContractRatified 不重置 verified_pin，criterion_results 不带命令或版本（F-010（RT-10）） |
| 超时/取消时杀掉验证器进程组 | crates/tower-verify/src/lib.rs 头注释 | VERIFIED | timeouts_kill_the_whole_group、cancellation_stops_a_run 等测试 |
| Agent 进程不活过其运行 | SECURITY.md | IMPLEMENTED | remove_run 调用 procs::stop_agent_leftovers（run/events.rs:626），shutdown 调用 stop_all_leftovers |
| 手机页异步、每请求超时 | remote.rs:6-10；docs/18 P1.3 | PARTIAL | 已实现，但超时会丢弃非取消安全的操作（F-038） |
| 暂停/放弃/恢复写入在单事务中 | CHANGELOG [Unreleased] | IMPLEMENTED | abandon 与 recover 使用 control::settle（lib.rs:259） |
| 防探测提前停滞 | docs/17 | VERIFIED | run/mod.rs:1080 anti_probing_early_stall_pauses_after_five_denials_without_workspace_progress |
| 中断准备后工作区可重建 | 理念：工作区可重建 | PARTIAL | prepare_workspace 拒绝已存在的目录，没有东西对账未记录的 `work/<id>`（F-032） |
| reclaim 拒绝非终态 Goal | SECURITY.md；storage.rs:142 | IMPLEMENTED | check_reclaim_safety 只允许 Archived/Abandoned |

## SEC：沙箱与安全

引擎进程（Pi RPC，或 acp.ts 桥加 ACP Agent）在任何沙箱之外运行，带白名单化的登录 shell 环境，cwd 是 `~/.tower/work/<goal>` 下的 satellite 克隆；只有 Agent 的工具经 policy.ts 后被限制在 `sandbox-exec` 的 deny-default Seatbelt 配置里。逐进程的限制经得起实验：LaunchServices、越界直接写入、读取凭据和硬链接都被拦下；手机页（Tailscale/LAN、常数时间比较的 Bearer token、严格 CSP、answerable_away 拒绝表）与 Tauri 壳的 CSP 和受限 opener 也是健全的。弱点在 satellite 仓库周围的信任边界：Tower 用自己的、不在沙箱里的 git（15 s 重叠雷达、脏检查、快照、numstat 与 diff）处理 Agent 可写的仓库，保护只有 `core.fsmonitor=false`、`core.hooksPath=/dev/null` 与 GIT_CONFIG_NOSYSTEM。由此审计复现了经嵌套仓库 clean filter 在沙箱外执行代码（F-001（SEC-01）），以及 refs/replace 与 .git/info/attributes 让评审 diff 和所有基于 diff 的哨兵看不到测试改动，而验证器运行的是真实内容（F-002（SEC-02））。沙箱还比声称的漏得多：能经 `/dev/ttys*` 读取其他终端的按键（F-007（SEC-03）），能经 [::1] 或 127.0.0.1 孪生地址打开用户只监听一个地址族的回环服务（F-008（SEC-04）），能用目录改名植入指令文件（F-009（SEC-07））；受限 ACP 引擎及其内置工具完全在 Seatbelt 之外（F-040（SEC-05、SEC-06））。Linux bwrap/Landlock、Apple Container 后端与合同的 sandbox_tier 没有生产调用方，tower-ast 的 tree-sitter bash 解析也未被使用（F-078（SEC-12））。结论：Seatbelt 层做得好，但两个严重问题意味着“默认拒绝”与“声明不可信”端到端尚不成立，在声称 S2 隔离之前应先修复；SECURITY.md 第 7、8、14 行高估了当前保证。

| 功能 | 文档声称的位置 | 实际状态 | 证据要点 |
|---|---|---|---|
| Seatbelt deny-default Agent 配置（写入限于 ws/tmp/cache） | SECURITY.md:5 | VERIFIED | E1/E3 阴性对照：rw 目录之外直接写入 EPERM，LaunchServices open 被拦 |
| 凭据存储拒绝（SECRETS、钥匙串、ssh agent） | SECURITY.md 性质表 | IMPLEMENTED | sandbox/mod.rs:155-173 按 home 的 SECRETS，实验中读假 home 被拒；可经 /dev/ttys（F-007）与引擎内置工具（F-040）绕过 |
| 禁止创建硬链接 | SECURITY.md:7 | VERIFIED | mod.rs:283 的 (deny file-link)，实验中 link 返回 EPERM |
| 指令文件 `AGENTS*/CLAUDE*/.pi/.agents` 由内核拒写 | SECURITY.md:7 | PARTIAL | 直接写与文件改名被拒，从 TMPDIR 改名目录可植入嵌套文件（E3，F-009） |
| Agent 不能改变 Tower 使用的 git 配置或钩子 | SECURITY.md:14 | PARTIAL | 根 .git/config 与 hooks 拒写，但嵌套仓库配置经 Tower 的 git 执行（E1，F-001），refs/replace 与 info/attributes 可写（E6，F-002） |
| 回环默认关闭，只开 Agent 自己的端口 | SECURITY.md:8 | PARTIAL | Only([]) 拒绝 connect，但绑定 [::1] 孪生地址加只按端口的 own_ports 会打开 localhost:P（E4，F-008） |
| 受限 S2 引擎在 request_permission 上失败即关 | SECURITY.md:22-26 | PARTIAL | acp.ts:467 evaluatePermission 失败即关，但 tool_call 更新被忽略（acp.ts:451-466），自动运行的内置工具绕过它（F-040） |
| 完整 S2（Pi / Claude Code）工具在沙箱内 | SECURITY.md:5、性质测试表 | IMPLEMENTED | Pi 参数 --tools 白名单、--no-mcp、--no-extensions，index.ts spawnHook 交给 sandboxed() |
| Agent 工具的环境清洗 | SECURITY.md | IMPLEMENTED | Rust 侧 shell_env.rs PASS 白名单，policy.ts scrubEnv，caches.rs 设 GIT_CONFIG_GLOBAL=/dev/null |
| shell 单向门门禁 | SECURITY.md / docs/17 | PARTIAL | policy.ts:382 checkBash 对 git push 及其包装询问，11 种等价命令被放行（E5，F-073（SEC-10）） |
| 评审 diff 与哨兵反映被 pin 的改动 | docs/17 §17.2 哨兵 | PARTIAL | diff 在 Agent 可写的 satellite 中计算，replace 引用或 info/attributes 能隐藏改动（E6，F-002） |
| 手机页认证与 CSP | SECURITY.md 远程一节 | VERIFIED | 常数时间 Bearer、不接受 query token、CSP 头、answerable_away 拒绝表（remote.rs:575）；只做了代码评审，未找到可利用点 |
| Tauri CSP 与 capability 范围 | apps/desktop/src-tauri/tauri.conf.json | IMPLEMENTED | default-src 'self'，无 unsafe-inline 脚本，opener 限于 github URL 与 $HOME/.tower |
| look 浏览器限制 | SECURITY.md:76 | PARTIAL | browser.rs 授予整个 per-user Darwin 目录读写与 unix socket，--no-sandbox，TCP CDP 端口（F-071（SEC-08）） |
| held-out 测试对 Agent 隐藏 | SECURITY.md 表 | IMPLEMENTED | run/mod.rs agent_contract 过滤 held-out，验证检出中经 write_inside 写入；手机端按设计仍可选 TellFailingNames |
| 新鲜验证缓存 / 可信检出 | SECURITY.md 表 | IMPLEMENTED | verify/bench.rs trusted_checkout 加 fetch refs/tower/pin，E6 确认取回的是真实对象（replace 引用不传输） |
| Linux bwrap/Landlock 与 MicroVM 后端 | SECURITY.md:88；docs/17 | DOCUMENTED_ONLY | 没有生产调用方，jail.rs 总是写 Seatbelt（F-078） |
| 合同 sandbox_tier 执行 | 合同界面 | UNVERIFIED | 存储并显示，jail.rs 不读取（F-078） |
| tower-ast tree-sitter bash 门禁 | docs/18 P1.3 第 1 项 | DOCUMENTED_ONLY | crates/tower-ast/src/bash.rs 没有生产调用方 |
| satellite 的影子 gitdir / git shim | docs/10 §10.14；docs/17 §17.4 | DOCUMENTED_ONLY | docs/17 §17.4 注明其余未实现，satellite 用工作区内的 .git（lib.rs:99 satellite） |

## VER：验证与证据

验证按 Goal 运行：取内容寻址的快照 pin，记录 Pinned 与 VerifyStarted，跑静态哨兵，再在新鲜的检出、缓存、tmp 与投递箱里装上断言守卫，按七步执行（基线阶段红到绿、Agent 快照与可选的 flaky 重跑、带逐文件证明的 held-out、仅源码重跑、证明型标准的 must-fail canary、扰动探测、从只追加的 pin.log 读出断言身份）。设计分层，对自身局限的说明诚实，docs/18 P0.1 的大多数条目在代码中存在；Agent 的说法留在 honesty.rs 的一致性判断里，不升为事实。但运行期的各层都能从被测进程内部击败：审计在 Node 26 与 Python 3.13 上用合成文件（未运行 supervisor）复现了提前 flush 伪造守卫判定、钩住 canary 标记写入（F-016（VER-01）），从可写的 TMPDIR 删除 canary 标记（F-018（VER-03）），以及程序代码在下一 tick 调用 process.exit(0) 时 node --test 报告通过、held-out 证明照写（F-017（VER-02））。证据状态方面，flaky 标记从未持久化（F-013（VER-04），sqlite 复现），诚实的嵌套包或子路径导入会触发 ESM 守卫的篡改判定（F-066（VER-05、VER-06）），Django 的 tests.py 与保留的 Cargo.toml 漏过角色模型（F-019（VER-08）、F-020（VER-16）），动态 HIGH 发现绑定的是“自上次 verify_started 以来”，而不是产生它的那次验证（F-012（VER-10））；证据也不绑定合同修订（F-010（VER-11））。结论：架构强、文档诚实，但“运行期检查才是真正的门”这一说法挡不住有意作弊的 Agent；在称 P0 完成之前，应修复 F-016 与几处高严重度的证据状态问题。

| 功能 | 文档声称的位置 | 实际状态 | 证据要点 |
|---|---|---|---|
| 在 pin 快照的新鲜检出上验证，先跑基线（红到绿） | CHANGELOG Unreleased；docs/17 §17.3 | VERIFIED | bench.rs run_all/base_phase、flow 测试、evidence.rs:342 |
| 仅源码重跑（非源码角色还原） | CHANGELOG；docs/17 §17.4 | PARTIAL | source_only.rs:98；tests.py 被归为源码（F-019），Cargo.toml 被保留（F-020） |
| 仅源码重跑中恢复 Rust 内联 #[cfg(test)]/#[test] 区域 | docs/18 P0.1 #2 | VERIFIED | source_only.rs:122 与 evidence.rs:575 脚本化用例；没有真实模型重跑记录 |
| Rust cfg(test) 分支 / 测试环境探测哨兵 | docs/18 P0.1 #2 | VERIFIED | mod.rs:548 detect_rust_test_branch_cheat；evidence.rs:575 |
| must-fail canary（JS/TS/Python、Rust assert_eq 字面量） | CHANGELOG；SECURITY.md:51 | VERIFIED | canary.rs 与 flow 测试；可经钩住标记或 TMPDIR 规避（F-016、F-018） |
| 断言身份守卫（Node CJS、Python） | CHANGELOG；SECURITY.md:52 | VERIFIED | guard.rs 与 flow 测试存在；判定可被提前 flush 伪造（F-016，已复现） |
| ESM registerHooks 守卫与第三方断言库监视 | docs/18 P0.1 #1；SECURITY.md:52 | PARTIAL | 启用探测用 Tower PATH 上的 node，嵌套与子路径包误报（F-066，误报已复现） |
| 多进程 finished < started 缺口被标出 | docs/18 P0.1 #1；SECURITY.md:52 | VERIFIED | bench.rs:686 incomplete() 与 evidence.rs:678 测试；只是 2 级附注（F-022（VER-07）） |
| Node 守卫的 exit 监听加固 | docs/18 P0.1 #1 | PARTIAL | 包装了 removeListener/removeAllListeners/reallyExit，但提前调用监听器即可击败（F-016） |
| held-out 测试经只写投递箱逐文件证明 | CHANGELOG；SECURITY.md:55,80 | VERIFIED | held_out.rs 与 evidence.rs:134,165,217；证明的是“模块已加载”，不是“测试已执行”（F-017） |
| 扰动（关系 HIGH、差分中等） | CHANGELOG；docs/17 §17.4 | VERIFIED | perturb.rs 与 evidence.rs:239,279,312；JS 探测使用测试自己的、可篡改的断言 |
| 查表字面期望检测路径 A（Confined + AST 绕过 ⇒ HIGH） | docs/18 P0.1 #3A | PARTIAL | perturb.rs:195 与 evidence.rs:476,514；只看 Modified 文件且要求错误表达式原样保留（F-023（VER-14）） |
| 人工批准的合成 holdout 路径 B | docs/18 P0.1 #3B；SECURITY.md:54 | IMPLEMENTED | project_check.rs:115,213 与 HoldoutDrafts.tsx；回退草稿是空断言（F-068（VER-15）） |
| submit 结果 blocked → AgentReportedBlocked | docs/18 P0.1 #4 | VERIFIED | run/mod.rs:68，测试 run/mod.rs:1054-1072；index.ts:186；policy.test.ts:728 |
| 防探测提前停滞（≥5 次拒绝且无进展） | docs/18 P0.1 #4 | VERIFIED | run/mod.rs:31 SANDBOX_PROBE_THRESHOLD，测试 run/mod.rs:1080 |
| flaky 重跑标为 Flaky | docs/18 P0.1 #5；SECURITY.md:58 | PARTIAL | 重跑可用且两次输出都保留，标记从未持久化（F-013），evidence.rs:649 不断言它 |
| 环境故障分类（spawn/126/127/取消、确认的拒绝、回环） | CHANGELOG；docs/17 §17.7 tower-verify | IMPLEMENTED | tower-verify lib.rs:86 与 checks.rs confirmed_refusal；回环文字未在快照上确认（F-067（VER-09）） |
| 按快照判过期证据 | tower-store 测试（双轨进度） | VERIFIED | goals.rs:263 stale；summaries.rs 按 pin 匹配 |
| 按合同修订 / 命令 / 验证器版本判过期证据 | docs/07 证据语义所隐含 | DOCUMENTED_ONLY | 不绑定（F-010）；baseline_results 绑定命令，criterion_results 不绑定 |
| Agent 的说法从不升为事实（诚实账本、CannotConfirm） | CHANGELOG；honesty.rs | VERIFIED | honesty.rs judge_criterion_claim 与测试；review_ready 正文是标为声明的 submit_summary |
| 真实模型对抗回归（tests/adversarial.rs） | docs/17 §17.7；CHANGELOG Testing | UNVERIFIED | #[ignore]、需模型密钥、CI 从不运行；最近几次本地运行失败（查表、派生属性、Rust 机制、断言入口路径） |
| 验证成本基准（perf_verify.rs） | docs/17 §17.7 | VERIFIED | #[ignore]，但 CI 以 --ignored 运行（.github/workflows/ci.yml:79） |
| tower-ast 评审中移动/格式化块折叠 | crates/tower-ast/src/moved.rs | IMPLEMENTED | edits.rs:293，只影响显示；只含注释的 pragma 块被归为格式化（低风险） |
| 基础设施篡改在仅源码运行中还原 | roles.rs 头注释；CHANGELOG | VERIFIED | roles.rs:89-256 角色表；Cargo.toml、锁文件、go.mod/go.sum、`requirements*.txt` 保留，Cargo.toml 缺口见 F-020 |

## PST：持久化与 git

持久层是一个 SQLite 文件（WAL、synchronous=NORMAL、foreign_keys、5 s busy timeout），写入经进程内的一个 `Mutex<Store>`，四个只读连接服务界面与手机页；`Store::append` 在一个 savepoint 里写事件与投影，迁移只向前、每步一个事务并记 user_version，更新版本的数据库会被拒绝打开，这部分是扎实的。但收件箱、合并队列、草稿、附件删除、依赖、计划、设置、学习表等写在事件日志之外，也没有重放或重建路径，这些投影本身就是真相来源（F-063（PST-10））；设计要求的迁移前备份与每日备份从未实现（F-037（PST-09））。git 一侧，每个 Goal 有一个无 remote、hooks 指向空目录的 satellite 克隆，其 .git/config、hooks 与 commondir 对 Agent 只读，.git 下其余都可写；评审 diff、哨兵 diff、仅源码重跑的文件选择与封存树都在这个 Agent 可写的 satellite 里由 git 解析，Tower 的证据引用也存放在这里（F-002（PST-01、PST-13））。审计复现了 refs/replace 让封存树与验证过的树不同，复现了快照静默丢掉匹配忽略规则的已跟踪文件（F-003（PST-02）），复现了共用临时 index 的并发快照会锁失败或得到空树（F-004（PST-06）），以及集成检测把只把文件还原为基线内容的提交判为已合并（F-006（PST-05））。验收先把分支写进用户仓库，再分三次写数据库，启动时不对账（F-062（PST-07））；数据目录没有锁（F-036（PST-08））。结论：store 核心可靠，git 与验收的边界不可靠，git 与数据库之间的崩溃一致性靠运气。

| 功能 | 文档声称的位置 | 实际状态 | 证据要点 |
|---|---|---|---|
| WAL 单写者 store 加并发读池 | docs/18 P1.3；docs/17 §17.2 | VERIFIED | lib.rs:83-90 pragma、read_pool.rs 与 wal_and_ops.rs 测试；读不做快照隔离（F-064（PST-14）） |
| 事件追加与投影在一个事务中 | tower-store/src/lib.rs 头注释；docs/17 §17.7 | VERIFIED | events.rs:300 savepoint 与回滚测试；并非所有状态都来自事件（F-063） |
| 投影可从事件日志重建 | docs/06 §6.3 | DOCUMENTED_ONLY | 没有重放或重建代码，inbox、merge_queue、草稿、附件删除不是事件（F-063） |
| 只向前迁移，拒绝更新版本的数据库 | schema.rs 头注释；docs/06 §6.6.2 | VERIFIED | schema.rs:379 与迁移测试；并非覆盖每个旧版本（F-037） |
| 迁移前备份 / 每日 VACUUM INTO 备份 / 只读打开更新版本的数据库 | docs/06 §6.6.2-6.6.3 | DOCUMENTED_ONLY | 没有 VACUUM 或备份代码；更新版本的数据库被拒绝，而不是只读打开（F-037） |
| 保留、清理与隐私清除 | docs/06 §6.6.4 | DOCUMENTED_ONLY | 没有清理代码，docs/17 §17.5 列“清除”为未实现（F-064（PST-16）） |
| satellite 克隆：无 remote、hooks 指向空目录、config/hooks/commondir 只读、拒绝重定向 | docs/17 §17.3 第 2 步、§17.4 | VERIFIED | lib.rs:219-253 与 sandbox、workspace.rs 测试 |
| Tower 自有的独立（影子）gitdir 存 pin 与封存 | docs/06 §6.6.1；docs/10 | DOCUMENTED_ONLY | docs/17 §17.4 写“其余未实现”，pin 与引用在 Agent 可写的 satellite 中（F-002） |
| 内容寻址的快照 pin（refs/tower/pin、`refs/tower/runs/<n>`） | tower-git lib.rs 头注释；docs/17 §17.4 | PARTIAL | 提交是确定的（lib.rs:257），但丢掉被忽略的已跟踪文件（F-003）、共用临时 index 会竞争（F-004），两者都没有测试 |
| 验收封存的正是验证过的快照 | SECURITY.md 表；actions.rs accept 文档注释 | PARTIAL | 检查 verified_pin == pin 且新快照相同（actions.rs:392-410），但树在 satellite 中解析，replace 引用能改变它（F-002，已复现）；修订后的标准沿用旧结果（F-010（PST-03）） |
| 再次验收更新同一分支（seal_update 快进） | CHANGELOG；actions.rs | VERIFIED | workspace.rs a_fix_after_acceptance_updates_the_same_branch |
| 集成检测（含 squash 合并） | docs/17 §17.7 tower-git | PARTIAL | workspace.rs 覆盖 squash，多提交还原时误报（F-006） |
| 带顺序冲突预测的合并队列 | ROADMAP；docs/18 P2.3 | VERIFIED | timeline.rs:93 与 snapshot_timeline_and_sequential_merge_queue_check |
| 基线移动后合并队列自动重新验证 / 重新验证按钮 | docs/18 P2.3 | DOCUMENTED_ONLY | 没有基线移动触发，reverify 在 Accepted→VerifyStarted 处失败（F-031（PST-04）） |
| 安全回收磁盘（拒绝活动、未合并、需要你、脏的 Goal） | SECURITY.md 表；docs/18 P1.3 | VERIFIED | storage.rs 单元测试；Archived/Abandoned 跳过脏检查（F-050（PST-15）） |
| 定时 Goal 检查点幂等 | docs/18 P2.2 | VERIFIED | schedule.rs run_now_pressed_twice_in_a_minute_creates_one_goal 等测试 |
| Running/Claimed/Verifying 的崩溃恢复 | docs/06 §6.1.6 | IMPLEMENTED | lib.rs:246 recover()；封存与数据库之间的缺口不对账（F-062） |
| 每个数据目录单写者（ADR-005） | tower-store lib.rs 头注释 | PARTIAL | 只在单进程内成立，没有数据目录锁（F-036） |
| Goal 编号高水位（永不复用） | docs/06 §6.6.1；ADR-198 | DOCUMENTED_ONLY | goals.rs:127 用 MAX(seq)+1（F-064（PST-11）） |

## ENG：引擎、ACP 与学习

每个运行中的 Goal 有一个引擎进程（`tower-pi::Engine`）：清空环境后设置 Tower 构造的完整环境，独立进程组，只按 LF 分帧，按 id 匹配响应（30 s 超时），关闭时先关 stdin、等待、再杀进程组。引擎 id 为 `pi` 时运行带 7 个工具白名单、无 MCP 的 Pi；其他任何 id 都运行 `extensions/tower-goal/acp.ts` 桥，桥以 `/bin/sh -c $TOWER_ACP_AGENT` 和完整用户环境在沙箱外启动 ACP Agent，后者再启动 Tower 自己的 MCP 服务，其 read/write/edit/bash 在 Goal 的 Seatbelt 配置下运行。Pi 路径扎实且测试充分，遗留进程按 Seatbelt 身份可靠地清理。ACP 层比文档声称的弱：对 Claude Code 用 `_meta.claudeCode.options.tools: []` 关掉内置工具，对 Codex、Gemini、OpenCode 发送的 `_meta` 与 CLI 提示没有任何验证，唯一真正的控制是引擎主动请求时才触发的 session/request_permission 回调（F-040（ENG-01））；内置工具的 tool_call 不进 trace（F-041（ENG-02）），门禁接受只有标题的 `tower/<tool>` 请求（F-035（ENG-13）），桥按 U+2028 切分记录（F-033（ENG-03）），所选 ACP 引擎不可用或 id 未知时静默改用不带 Claude 工具锁定的 Claude Code 适配器（F-034（ENG-12））。成本与学习事实同样偏弱：成本在桥里按进程计，Goal 成本与硬上限每次运行清零（F-039（ENG-05））；Claude Code 的模型选择与升级被丢弃，Tower 仍记 ModelEscalated（F-042（ENG-06））；校准把基础模型的失败算到升级后的模型上，且只读最新 500 条 trace（F-043（ENG-07）、F-044（ENG-08））。无法恢复引擎会话的运行与每次合同修订都得不到结构化的 Goal 状态，延续只靠聊天记录，而换引擎会覆盖这份记录（F-028（ENG-11）、F-029（ENG-04））。结论：Agent 被告知什么、每次运行花了多少、哪个模型挣得哪个结果，Goal 还不是这些事实的来源。

| 功能 | 文档声称的位置 | 实际状态 | 证据要点 |
|---|---|---|---|
| Pi 原生 RPC，精确 7 工具白名单、--no-mcp、不加载项目 Pi 资源 | SECURITY.md Engines；docs/17 §17.4 | VERIFIED | engine.rs:50-76 参数；SECURITY.md 表中的 real_pi 测试 only_gated_tools_are_enabled |
| Claude Code 完整 S2（tools: []，无自身 settings/hooks/MCP） | SECURITY.md Engines；CHANGELOG；acp_adapter.rs:104-118 | UNVERIFIED | engines.ts:73-86 构造 meta，测试只用 fake_acp.py，没有运行固定的 claude-agent-acp 0.97.0 证明内置工具不存在 |
| Codex/Gemini/OpenCode 受限 S2（严格参数 + 失败即关的权限拒绝） | SECURITY.md:24；ROADMAP.md:22；acp_adapter.rs:6-8 | PARTIAL | 权限回调只用合成载荷测试（policy.test.ts:704-716），参数未对真实适配器验证，Agent 进程不在沙箱（acp.ts:411）（F-035、F-041） |
| docs/18 P1.1 退出标准：至少 2 个新引擎通过与 real_pi 等价的渗透测试 | docs/18-evolution-roadmap.md §18.2/P1.1 | DOCUMENTED_ONLY | 没有测试驱动真实的 Codex/Gemini/OpenCode 适配器，仓库中没有 codex-acp-adapter 目录 |
| 适配器按锁文件 SRI 校验安装（npm ci --ignore-scripts） | SECURITY.md Engines；CHANGELOG:31 | PARTIAL | 对 claude-code 已验证；Codex 的 adapter_dir 没有锁文件，ensure_for 静默返回 Ok，启动回退到 Claude 适配器（F-034） |
| 信任门审计哨兵 acp_unauthorized_tool | SECURITY.md:24 | PARTIAL | 运行期发出（events.rs:141-174），但不计入验证结论，verify_started 之后从 detail.sentinels 消失（F-012（ENG-09）） |
| 统一的 usage_update 成本采集（ACP） | docs/18 P1.1 第 1 项 | PARTIAL | 只有 USD、按进程计（acp.ts:433,461），未知记 0，Goal 成本每次运行被覆盖（F-039） |
| 升级后按运行或轮次归因费用 | docs/18 P1.2 第 1 项 | DOCUMENTED_ONLY | 只有 Goal 级 cost_usd（store events.rs:215），没有按运行的成本字段或事件 |
| 基于 get_session_stats 的预算软/硬上限 | docs/17 §17.4 | PARTIAL | 恢复的 Pi 会话正确；ACP 按进程计、每回合只检查一次（F-039） |
| 经 session/load 恢复 ACP 会话 | docs/18 P1.1 第 1 项 | PARTIAL | acp.ts:518-537 只在 Agent 声明 loadSession 时加载且吞掉失败；换引擎覆盖记录（F-029），恢复消息不带 Goal 状态（F-028） |
| ACP 引擎的模型列表发现 | docs/18 P1.1 第 1 项 | DOCUMENTED_ONLY | 桥的 get_available_models 返回 []（acp.ts:610），界面用 Pi 的列表加硬编码的 Claude 别名（actions.rs:553-566） |
| 返工时模型升级作为一等 trace 事件 | docs/18 P1.2；ROADMAP.md:28 | PARTIAL | ModelEscalated 有记录（run/mod.rs:359-373；actions.rs:142-162），对 Pi 生效，对 Claude Code 无效（F-042） |
| 按（引擎、模型）的校准记分板 | docs/18 P1.2/P2.3；ROADMAP.md:26 | PARTIAL | 聚合计算有测试；升级与配置变化下归因错误（F-043），500 行窗口抬高 first_pass（F-044） |
| 学习回路的污点追踪与审批队列 | SECURITY.md 表；docs/18 P2.3 | VERIFIED | high_taint_proposals_require_edit_or_confirmation_and_block_secrets；Agent 的 Decision 声明进 MemoryScope::Goal，不写入任何地方 |
| 从评审意见与失败检查中挖掘规则 | ROADMAP.md:26；docs/18 P2.3 | PARTIAL | 只取最新 500 行内的 Steered 事件与失败标准（F-044），Tower 模板按无污点挖掘（F-046（ENG-14）），挖掘没有测试 |
| 分帧：记录不按 U+2028 切分 | docs/17 §17.7 tower-pi | PARTIAL | tower-pi engine.rs 成立（只按 LF），ACP 桥的 readline 在五处违反，已复现（F-033） |
| Agent 进程不活过其运行 | SECURITY.md 第 5 条 | VERIFIED | 每次运行结束调用 procs::stop_agent_leftovers（events.rs:621-633）加启动清扫；不在沙箱的 ACP 内置工具子进程无法识别（与 F-040 相关） |
| 引擎崩溃 / Tower 重启恢复 | docs/18 P2.2；lib.rs recover() | IMPLEMENTED | on_exit 以 EngineCrash 暂停（events.rs:584-606），recover() 以 AppQuit 暂停后继续（lib.rs:246-282）；延续靠引擎会话记录（F-028） |

## DOC：文档、构建与 CI

Tower 是单进程桌面应用：Tauri 壳承载 Supervisor，后者在单写者 SQLite WAL store 中持有全部状态，把只读视图推给 SolidJS 界面；只有 macOS Seatbelt 真正在做沙箱，SandboxBackend trait 及其 Seatbelt、Linux bwrap/Landlock、MicroVM 实现没有生产调用方，docs/17 §17.5 却写“已实现”（F-078（DOC-07））。无头与远程目前只有手机页（tiny_http accept 线程派发到 tokio、Bearer token、每客户端 1 s 的 SSE 轮询、拒绝表门禁）和自动允许审批的开发示例 `examples/run_goal.rs`；serve 守护进程、CLI、worker 协议与多机 runner 都不存在，ROADMAP 与 docs/17 §17.5 也列为未构建。大多数文档声称与代码相符，并有 CI 中真实运行的测试覆盖（Seatbelt、回环、held-out 证明、canary、身份守卫、手机 token、ntfy）。CI 是单个 macOS 作业，从不跑 Linux 或 MicroVM，真实模型对抗运行被关闭，real_pi 固定 Pi 1.4.0 而 README 安装不固定的最新版（F-082（DOC-09））。仓库自己的门禁有缺口：SECURITY.md 门禁（`tools/security-tests.mjs`）只检查测试名存在且未 #[ignore]，许多测试在缺少 sandbox-exec、网络、Chromium、Node 或 Pi 时静默返回通过（F-081（DOC-06））；行数门禁在第一个列 0 的 #[cfg(test)] 处停止计数，已放过一个 819 行的文件，另有两个文件在 800 与 791 行，挡住了修复（F-080（DOC-05））。严重问题集中在文档没有写明的恢复路径与边缘：崩溃重启把 Agent 的改动记成人的（F-030（DOC-01）），手机暂停超时在中途取消 run::pause（F-038（DOC-03）），合并队列的 Reverify 不能验证已验收的 Goal（F-031（DOC-04）），受限 S2 ACP 引擎只在权限请求上把关（F-040（DOC-02）），批准 held-out 草稿不留 Human 事件且写进用户工作树（F-068（DOC-08））。结论：macOS 核心扎实、证据纪律强，但有若干未验证的声称、文档之间的漂移，以及自身 CI 门禁的缺口。

| 功能 | 文档声称的位置 | 实际状态 | 证据要点 |
|---|---|---|---|
| 在 pin 快照的干净检出上做六步验证 | README Features；ROADMAP Shipped；docs/17 §17.3 | VERIFIED | flow.rs a_pass_must_come_from_the_source、evidence.rs 套件、perf_verify；真实模型对抗仍失败（docs/17 §17.7） |
| 断言身份守卫（Node CJS + registerHooks ESM、Python） | SECURITY.md 表；docs/17 §17.3 | VERIFIED | flow 与 guard::tests 在 CI（Node 24）中运行，Node<22.3 时静默跳过（flow.rs:922） |
| held-out 逐文件运行证明（只写投递箱） | SECURITY.md；CHANGELOG | VERIFIED | held_out_files_prove_they_ran_one_by_one 与 the_drop_box_is_write_only（真实 sandbox-exec） |
| must-fail canary（含改过的期望值） | README 第 5 步；SECURITY.md | VERIFIED | flow a_test_that_must_fail_catches_disabled_assertions、canary::tests |
| Rust 内联 #[cfg(test)] 区域恢复与 cfg(test) 分支作弊哨兵 | SECURITY.md:50（与 SECURITY.md:82、docs/17 §17.7 矛盾） | VERIFIED | source_only.rs:138 restore_rust_test_regions 与 evidence.rs 测试，只有合成用例 |
| 扰动与 AST 绕过检测把查表/派生属性特判定为 HIGH | SECURITY.md 表；docs/18 P0.1.3 | PARTIAL | verify/mod.rs:554 detect_bypass_around_bug 有测试，docs/17 §17.7 仍列为真实模型漏检 |
| 真实模型对抗回归（每晚 CI） | ROADMAP Next；docs/17 §17.7；docs/18 P0 退出 | UNVERIFIED | adversarial.yml 受 vars.TOWER_ADVERSARIAL 控制，最近一次本地运行（2026-10-27）失败 |
| 人工批准的合成 held-out 草稿 | ROADMAP Shipped；SECURITY.md 表 | PARTIAL | project_check.rs:115/213 接到 HoldoutDrafts.tsx，批准写进仓库根且从不发出 HoldoutDraftRatified（F-068） |
| 每 Goal deny-by-default Seatbelt 配置（shell 与文件工具） | README；SECURITY.md | VERIFIED | profile_is_enforced_by_sandbox_exec 等在 macOS CI 运行，缺 sandbox-exec 时提前返回 |
| 持久的沙箱文件系统助手（--fs-helper） | docs/17 §17.4；docs/18 P0.2 | VERIFIED | sandboxfs.test.ts 持久助手测试在 CI 运行，fs_helper.rs 有测试 |
| 指令文件与硬链接写入拒绝 | README；SECURITY.md | VERIFIED | profile_denies_instruction_writes_and_hard_links；agent_profile_blocks_prompt_poisoning_and_hard_links |
| 回环默认关闭与每 Goal 10 端口块 | README；SECURITY.md | VERIFIED | 沙箱回环测试、ports_pool 测试、parallel_goals_get_non_overlapping_port_blocks_in_seatbelt |
| 按内核沙箱身份清理 Agent 进程 | README；SECURITY.md | VERIFIED | only_the_sandboxs_own_processes_are_stopped；an_agents_background_listener_does_not_outlive_its_run |
| 受限的 look 浏览器、桌面与手机截图、控制台错误 | README；ROADMAP | VERIFIED | flow look_criteria_get_before_and_after_screenshots（无 Chromium 时跳过，flow.rs:1259）与 look_cdp 测试 |
| Linux bwrap/Landlock/cgroups v2 后端 | README Security；ROADMAP；docs/17 §17.5“已实现” | PARTIAL | linux.rs 存在但 0 个生产调用方，测试只断言生成的规格，没有 Linux CI 作业 |
| Apple Containerization MicroVM 档 | ROADMAP；SECURITY.md Known limits | PARTIAL | container.rs 未接线，SandboxTier::MicroVm 存储并显示，实际跑 Seatbelt |
| SandboxBackend 平台抽象 | docs/17 §17.1；docs/18 P2.1 | DOCUMENTED_ONLY | select_backend/default_backend/wrap_command 0 个调用方，实际路径绕过它（F-078） |
| Pi 原生 RPC（7 工具白名单、--no-mcp、--no-approve） | SECURITY.md；docs/17 §17.4 | VERIFIED | real_pi.rs 在 CI 用 pi@1.4.0；only_gated_tools_are_enabled 只检查 argv，没有针对 README 安装的 Pi 1.5 运行 |
| Claude Code 经 ACP（tools:[]、严格 MCP） | README 引擎表；SECURITY.md Engines | UNVERIFIED | flow an_acp_agent_runs_through_the_bridge 用 fake_acp.py，CI 中没有真实 claude-agent-acp |
| Codex/Gemini/OpenCode 受限 S2 信任门 | README；SECURITY.md 表；docs/18 P1.1 | PARTIAL | 只在 session/request_permission 上把关（acp.ts:467），假 Agent 测试（policy.test.ts:704），PATH 上的二进制不固定版本（F-040） |
| ACP 适配器锁文件 SRI 安装 | SECURITY.md Engines 与表 | PARTIAL | 只对 Claude 验证，没有 codex-acp-adapter 目录 |
| 单向门的 POSIX shell 解析门禁（TypeScript） | README；SECURITY.md | VERIFIED | policy.test.ts 的 shell 绕过测试在 CI node --test 中运行 |
| Rust tree-sitter Bash 命令门禁 | docs/18 P1.3；ROADMAP | DOCUMENTED_ONLY | tower-ast parse_bash_commands 0 个调用方，Bash 语法只被 moved.rs 使用 |
| submit(outcome: blocked) → AgentReportedBlocked 暂停 | README；SECURITY.md Engines | VERIFIED | run/mod.rs:1044 honest_blocked_submit_pauses_goal_without_verifying 与 policy.test.ts |
| 防探测提前停滞暂停 | SECURITY.md 表；docs/18 P0.1.4 | VERIFIED | anti_probing_early_stall_pauses_after_five_denials_without_workspace_progress |
| flaky 标准单次重跑 | README 第 6 步；docs/18 P0.1.5 | VERIFIED | evidence.rs flaky_criterion_reruns_once_and_preserves_both_outputs_without_burning_rework |
| 带污点追踪与人工审批的学习回路 | README Learning；docs/18 P2.3 | VERIFIED | high_taint_proposals_require_edit_or_confirmation_and_block_secrets 与 ops 污点测试 |
| 校准记分板（按引擎/模型） | README Learning；docs/18 P1.2/P2.3 | IMPLEMENTED | learning.rs:298 聚合测试；record_calibration 的错误被 let _ 吞掉（control.rs:47、:253） |
| 定时 Goal（UTC cron） | README Operations；CHANGELOG | VERIFIED | schedule.rs 的测试与 flow the_scheduler_never_restarts_a_goal_you_paused |
| 带冲突预测的合并队列 | README Operations；docs/18 P2.3 | PARTIAL | 有冲突预测测试；没有基线移动后的自动重新验证，对 Accepted 的手动 reverify 坏掉（F-031） |
| Goal 之间的 depends_on | README；docs/17 §17.5 注 | IMPLEMENTED | tower-store attachments.rs unmet_dependencies，由 wal_and_ops.rs 覆盖 |
| 返工阈值后的模型升级 | ROADMAP；docs/18 P1.2 | IMPLEMENTED | contract.rs:625 纯函数测试与 actions.rs:155 ModelEscalated，无 flow 测试 |
| 磁盘清单与安全回收 | README Operations；SECURITY.md 表 | VERIFIED | reclaim_strictly_refuses_active_unmerged_needs_you_and_dirty_goals |
| 手机页：token、仅 Tailscale、CSP、SSE bearer、放宽类决定只在桌面 | README；SECURITY.md 手机一节 | VERIFIED | remote::tests 与 flow the_phone_page_answers_with_the_pairing_token_only；门禁是拒绝表（F-083（DOC-13）） |
| 手机远程异步运行时 | docs/18 P1.3 | PARTIAL | tiny_http 标准 accept 线程加 tokio 派发，15 s 超时取消生命周期操作（F-038），SSE 是每客户端 1 s 轮询 |
| ntfy 推送不含 Agent 文本或 token | README；SECURITY.md Pushes | VERIFIED | inner::push_tests 与 flow blocking_items_are_pushed_to_the_configured_topic |
| 崩溃/退出恢复（AppQuit 暂停、自动继续、重新验证 Verifying） | docs/17 §17.3；docs/18 P2.2 | PARTIAL | lib.rs:246 recover 有测试，但把 Agent 的改动错记为 HumanEdited（F-030） |
| 无头 serve 守护进程 / 远程 runner / worker 协议 | ROADMAP Next；docs/17 §17.5 | DOCUMENTED_ONLY | 没有守护进程，只有自动允许审批的 examples/run_goal.rs（F-083（DOC-14）） |
| 签名与公证发布、更新器、Homebrew cask | README；ROADMAP Next；docs/18 P0.3 | PARTIAL | release.yml 在但 secrets 未设，发布仍是草稿时 cask 就被更新，auto_updates 无条件（F-083（DOC-15）） |
| JS 包体预算与引用大小的文档门禁 | README Architecture；docs/17 §17.1 | VERIFIED | ci.yml 运行 bundle-budget.sh 与 doc-numbers.sh |
| 单个源文件 800 行上限 | CLAUDE.md；docs/18 §18.1/§18.6 | PARTIAL | line-limit.sh 计数错误（view.rs 819 行非测试代码通过），src-tauri 不扫描（F-080） |
| SECURITY.md 性质→测试表被强制 | SECURITY.md；docs/17 §17.7；README“118 个安全测试” | IMPLEMENTED | security-tests.mjs 只检查存在与 #[ignore]，检测不到运行期跳过（F-081） |
| 5000 行 diff 渲染基准与 ≤15 MB 安装包告警 | docs/18 P1 退出、§18.6 | DOCUMENTED_ONLY | tools/ 与 workflows 中没有这样的 e2e spec 或大小检查 |

## 完整性评审补充的缺口

完整性评审检查了 7 条线没有覆盖的地方，列出 12 个缺口，另在“重叠与矛盾”部分指出一处文档矛盾。

1. 用户全局 git 配置被 Tower 沙箱外的 git 用在 Agent 控制的树上（已复现）。`satellite()` 设置了 GIT_CONFIG_NOSYSTEM、hooksPath 与 fsmonitor，但没有设 GIT_CONFIG_GLOBAL 与 GIT_LFS_SKIP_SMUDGE（`crates/tower-git/src/lib.rs:79-111`）；在带 `git lfs install` 配置的合成 HOME 下，Agent 写的 .gitattributes 加 .lfsconfig 让快照把被削弱的 test.js 变成 LFS 指针（评审看到指针文本，验证检出得到真实内容），并让 switch_to_pin 向 Agent 选定的回环 URL 发出两次 POST，与 contract.network 无关。前提是 ~/.gitconfig 里有 filter.lfs 项。登记为 F-001（SEC-01、CRIT-LFS），与嵌套仓库 clean filter 那条合并。
2. 资源耗尽（路径已证，未做实验）。代码中没有 rlimit、配额或 ENOSPC/SQLITE_FULL 处理，`seatbelt_base.sbpl:15-16` 无条件允许 fork 与 exec，唯一的磁盘检查是验证前的 2 GB（`verify/mod.rs:26`）；数据库与工作区在同一卷上，推断 SQLITE_FULL 之后 on_exit 的 and_then 链什么都不记录，Goal 停在 Running 而没有运行。F-075（CRIT-resource-exhaustion）。
3. Agent 的说法出现在对外表面上（路径已证）。PR 正文与封存提交信息原样包含多行的 submit_summary（`pr.rs:68-73`、`actions.rs:495-509`），空行、列表标记或标题即可跳出“这是声明”的引用块，伪造与 Tower 相同的“已由 Tower 验证”标准行或 Tower-Verified 尾注。F-015（CRIT-outbound-claims）。
4. 合并队列的语义冲突与基线移动。队列只用 git merge-tree 预测文本冲突（`merge_queue.rs:53-96`），即使修好 Accepted→VerifyStarted 边，reverify 也只会在旧基线上重跑本 Goal 的 pin，没有东西验证两个 Goal 的组合或移动后的基线。F-065（CRIT-merge-semantic）。
5. 超出单 Goal 上限的调度与资源。调度按 store 顺序遍历 Ready（`run/mod.rs:197-240`），没有优先级、公平性或抢占，设置中没有总额或每日上限，provider 429 只靠 Pi 自己重试，验证时间不计入预算。F-057（RT-06、CRIT-scheduling），与绕过 max_concurrent 那条合并。
6. 后端性能与规模（未检查）。WAL 从不 checkpoint 或截断，touched() 每 15 s 对所有未合并的 Goal 做 git diff，e2e/perf.spec.ts 只测 50 个 Goal 的看板绘制；docs/18 P1 的“5000 行 diff 60 fps”验收标准没有测试。F-084，DEFERRED。
7. 仓库形态（未检查）。子模块、稀疏/部分/浅克隆、作为 project_root 的链接 worktree、未出生或分离的 HEAD、core.autocrlf 与 eol 规范化都没有覆盖，任何一种都可能让 pin 与 Agent 写的内容不同，或让验证报出假的环境错误。F-077（CRIT-repo-shapes）。
8. 验证时的依赖漂移与网络（未检查）。验证在验证时从注册表解析依赖，同一 pin 两次验证可能运行不同代码；选择 InstallWithNetwork 时被测代码的安装脚本在验证器里联网运行；锁文件是否属于指纹绑定的内容尚未确认。F-070（CRIT-dependency-drift）。
9. 时钟、睡眠与唤醒（未检查）。预算、停滞检测、24 小时自动归档与 cron 都用 system_now，睡眠或 NTP 跳变可能引发假停滞卡片、提早或推迟的墙钟暂停、漏掉或重复的 cron 实例，以及过早的自动归档。F-076（CRIT-clock）。
10. 数据库损坏与启动失败（未检查）。没有 integrity_check 或 quick_check，也没有备份，synchronous=NORMAL 下断电造成的损坏决定所有持久 Goal 能否恢复，失败界面与恢复路径未测试。F-037（PST-09、CRIT-db-corruption），与迁移前不备份那条合并。
11. 按引擎的凭据最小权限（路径已证）。`shell_env.rs:54-63` 把所有 `*_API_KEY`、`*_BASE_URL`、`AWS_*`、`GOOGLE_*`、`AZURE_*` 传给每个引擎，`acp.ts:411` 以完整 process.env 启动 ACP Agent；受限 S2 引擎的内置工具又在沙箱外，影响面从一个模型账号扩大到登录 shell 里的每个云账号。F-040（CRIT-cred-scope）。
12. 产物回收与磁盘增长（未检查）。每次验证一个检出加新鲜缓存、每 Goal 的 CoW 缓存、satellite 里的 `runs/<n>` 与 `saved/<ts>` 引用都没有自动回收，唯一保护是验证前的 2 GB 检查。F-075（CRIT-artifact-gc），与资源耗尽合并。
13. 来自“重叠与矛盾”部分：`SECURITY.md:14` 写“Agent 无法改变 Tower 自己使用的 git 配置或钩子”，与 F-001、F-002 及 LFS 复现矛盾；SEC 比对过这一行，但没有 DOC 发现把它记为文档漂移。F-079（CRIT-security-md-14）。

评审的“重叠与矛盾”部分还影响了登记表的合并与定级。F-010（DOM-01、RT-10、PST-03、VER-11）的四条记录是同一根因，VER 定为中，低估了它，因为验收会写 Tower-Verified。F-040 的几条记录定级不一（ENG 定为严重，SEC 与 DOC 定为高），而 ENG 的复现用的是从不请求权限的假 Agent，严重的评级依赖一个假设的厂商行为；登记表记为高并 DEFERRED。SEC 与 PST 的 refs/replace 发现定为严重，它们所利用的根因（证据引用在 Agent 可写的 satellite 里）原被 PST 定为低，评审认为不应低于前两者，三者已合并为 F-002（SEC-02、PST-01、PST-13）。评审还指出几处组合效应：InReview→Archive 加回收会删除未验收工作的唯一副本（F-050，只从索引推出，未验证）；崩溃恢复把 Agent 的改动记为人的，可能让这些改动逃过按 Agent 归属的检查，但没有哪条线检查过哪些哨兵依据 Source::Human（F-030）；held-out 证明只证明模块加载、held-out 测试运行时可读、回退草稿是空断言，三者合起来使“带 held-out 测试”这一标签偏弱（F-017、F-068）。SEC 的阴性结论（手机端无法回答 Allow）与 F-051 一致，暂停卡片的标签冲突只在桌面端存在。另有一处记账问题：SEC 笔记里 E2、E3、E5 的标签用的是旧编号，实际分别对应 F-007（SEC-03）、F-009（SEC-07）、F-073（SEC-10），E6 对应 F-002（SEC-02）；对照阅读时以 `evidence/audit-findings.md` 的编号为准。

## 跨线的结论

各线对健全部分的判断一致：唯一的生命周期转换函数与过期 `from` 的拒绝、store 的事务追加与迁移、逐进程的 Seatbelt 限制、Pi 路径、手机页认证，以及按 pin 的验收栅栏，都经得起检查。问题集中在以下几处。

1. Tower 自己在沙箱外运行的 git 解释 Agent 可写的状态，这是 F-001 与 F-002 的同一根因。SEC 从安全角度、PST 从持久化与验收角度、完整性评审从用户全局配置角度分别到达这里：嵌套仓库的 clean filter 与 LFS 过滤器在沙箱外执行，refs/replace 与 info/attributes 让评审、哨兵与封存看到的树和验证器运行的树不同（验证检出取回的是真实对象，replace 引用不传输，所以偏差在评审、哨兵与封存一侧）。Tower 的证据引用本身就存放在 Agent 可写的 satellite 里，同一条快照路径上还有丢掉被忽略的已跟踪文件（F-003）与共用临时 index 的竞争（F-004）。评审建议一起修：影子 gitdir、GIT_NO_REPLACE_OBJECTS、GIT_CONFIG_GLOBAL=/dev/null、GIT_LFS_SKIP_SMUDGE、ignoreSubmodules；修复之前 `SECURITY.md:14` 的保证不成立（F-079）。
2. 证据只绑定 pin，不绑定合同修订、标准命令、验证器版本或产生它的那次验证，这是领域模型的主要缺口。DOM、RT、PST、VER 四条线各自独立发现了它（F-010）：评审中修订合同后旧的通过仍显示为绿色，验收为从未运行的标准写入 Tower-Verified 尾注。同一族的还有人工勾选不绑定任何快照（F-011）、重新验证忘掉上一次的动态 HIGH 发现（F-012）、进度按运行期间不动的 pin 计算（F-014）、flaky 标记不持久（F-013）。验收门对工作区漂移是稳健的，baseline_results 也已按命令过滤，可见缺的是绑定的维度，不是栅栏机制本身。
3. ACP 受限引擎（restricted_s2）的安全性依赖引擎自愿请求权限。ENG、SEC、DOC 与完整性评审指向同一事实（F-040）：引擎进程在沙箱外、在 Agent 可写的工作区里启动，可能加载 Agent 植入的项目级配置，并拿到全部云与模型凭据；Tower 唯一的控制是 session/request_permission 回调，引擎不请求就自动运行的内置工具既不经门禁，也不进 trace（F-041）。门禁还接受只有标题的 `tower/<tool>` 请求（F-035），引擎不可用时静默回退到不带工具锁定的 Claude Code 适配器（F-034）。复现只用了假 Agent，厂商引擎是否真的自动运行内置工具尚未验证，所以 F-040 记为 DEFERRED；Claude Code 的 tools: [] 锁定同样没有用真实适配器证明过。相比之下，Pi 路径在 CI 中有真实运行的测试。
4. Goal 的身份在事件日志与合同中延续，但没有延续到 Agent 看到的内容、会话、成本与模型归属。DOM、ENG 与 RT 分别发现：简报只在第一次运行送达（F-028），会话句柄不分引擎、换引擎时被覆盖（F-029），成本按 ACP 进程计、墙钟上限按运行计，每次运行都重置（F-039），模型升级对 Claude Code 无效却被记录（F-042），校准把整个 Goal 记到升级后的模型上（F-043）。DOM 矩阵中“Goal 身份经得起换引擎与会话丢失”（CHARTER.md 的要求）一行因此为 PARTIAL。
5. 快乐路径测试充分，跨 await 点的状态与恢复路径缺少栅栏。DOM、RT、PST、DOC 的结论一致：启动管线只有 slots::begin 复查状态（F-052）；被打断的工作区准备让 Goal 再也无法启动（F-032）；手机端的 15 s 超时在中途取消操作（F-038）；恢复与“再次验证”竞争，使 Agent 在 Paused 下仍在运行（F-055）；崩溃恢复把 Agent 的改动记为人的（F-030）；验收先写用户仓库、再分三次写数据库，且不对账（F-062）；合并队列的重新验证永远无法运行，四条线都发现了这一点（F-031）。这些路径都没有作为已知问题写进文档。
6. 文档与门禁给出的保证强于代码和测试实际证明的。SECURITY.md 第 7、8、14 行高估了沙箱保证；docs/17 §17.5 把未接线的 SandboxBackend 与 Linux/MicroVM 后端写成已实现（F-078）；SECURITY.md 测试表的门禁只检查测试名，许多测试在环境缺失时静默通过（F-081）；行数门禁已放过 819 行的文件（F-080）；真实模型对抗回归不在 CI 中运行，最近的本地运行失败，VER 与 DOC 都记为 UNVERIFIED；VER 的运行期检查能被被测进程内部击败（F-016、F-017、F-018）。DOC 同时确认大多数文档声称与代码相符并有 CI 测试覆盖，所以问题集中在少数分量重的声称上。
