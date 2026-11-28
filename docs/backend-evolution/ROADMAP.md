# 后端演进 · 路线图（ROADMAP）

> 依据：`FINDINGS.md`（83 条合并后的发现）、`RESEARCH.md`（35 个调研候选）、`BASELINE.md`。本路线图只安排本工程实际要做的工作包（WP）；没有排进来的发现在登记表中标 `DEFERRED`，原因写在处置里（其中 25 行的原因是独立终审之后补写的判断，见 `FINDINGS.md` 表下）。

## 交付切分的规则

先做同时满足三条的：会让“已验证”或安全边界的说法变成假的；有复现或可以写出确定性的失败测试；修法局限在一两个模块内。按这个规则，安全边界（WP1、WP2）先于证据语义（WP3、WP4），再到 Goal 身份的延续（WP5），最后是可靠性的零散修复（WP6）。

需要真实厂商引擎、Linux 主机或新界面才能验证的方向不在本次交付：ACP 引擎整体进沙箱（F-040）、Linux/MicroVM 后端接线、合并组验证、headless 守护进程、学习闭环。

## 方向 A–L 的判定

| 方向 | 判定 | 本次交付做什么 | 不做什么（原因） |
|---|---|---|---|
| A 持久的 Goal 内核 | ADAPT | WP5：每次启动都送达当前合同；会话句柄按引擎区分；恢复不把 Agent 的改动记成人的。WP6：数据目录单实例锁、迁移前备份、半准备工作区可恢复 | 效果日志（outbox）、协调循环：DEFERRED，需要单独设计（F-062） |
| B 验证与证据 V2 | ADAPT | WP3：证据绑定合同修订与标准命令、人工勾选绑定快照、动态 HIGH 不丢、flaky 真正落库、PR 正文不能伪造“已验证” | 封闭判定格作为派生投影：DEFERRED，界面字符串预算只剩 175 字节，等界面有空间时一起做 |
| C 证据图 | ADAPT | WP3：证据键包含合同版本 | 工具链指纹、Tower 版本进入证据键：DEFERRED |
| D 携带证明的 Goal | DEFER | WP3 只在封存提交里写入合同版本 | in-toto 证明包：依赖 B/C 完成，DEFERRED |
| E 递归 Goal 图 | DEFER | 无 | 先修 depends_on（F-049）再谈子 Goal 与记忆化扇出 |
| F 引擎中立的执行与交接 | ADAPT | WP5：从事实生成的 Goal 简报（交接包）；WP6：ACP 桥的 U+2028 切分、未知引擎静默回退、`tower/` 前缀放行 | Codex app-server 原生适配：DEFER（无证据表明 ACP 阻塞需求） |
| G Goal 能力安全 | ADAPT | WP1：Tower 的 git 不再解释 Agent 可写的状态；WP2：/dev 与 tty、回环另一地址族、改名绕过 | 能力台账、Seatbelt 弃用绊线、Linux/MicroVM 接线：DEFERRED；gVisor/Firecracker：REJECT（服务器基础设施，目标主机跑不了） |
| H 集成与产物 | ADAPT | WP6：合并队列重新验证能真正运行；WP3：PR 正文与封存信息的 Agent 摘要不能跳出引用 | 合并组（组合树）验证：DEFERRED（F-065） |
| I 资源感知调度 | DEFER | WP6（若时间允许）：预算按 Goal 累计 | 准入控制、公平性：DEFERRED（F-057） |
| J 基于证据的学习 | DEFER | 无 | 记分板归属与 500 行截断：DEFERRED（F-043、F-044） |
| K headless / 远程 | DEFER | WP6：手机端操作不再被超时中途取消；单实例锁是前提 | 守护进程与工作者协议：DEFERRED |
| L 原创能力 | ADAPT | WP4：对抗评测只统计真正考到验证器的目标、保留漏检 diff、把三个真实漏检写成确定性回归 | LLM 思维链监控作为验证器：REJECT（召回弱、违反“Agent 的说法不可信”） |

集成没有改变 A–L 的判定。I 方向写着“若时间允许”的预算按 Goal 累计已在 WP6a 做了（ADR-247），准入控制与公平性仍未做，判定仍是 DEFER。

## 工作包

**状态（截至终审第二轮之后的记录修正）**：WP1–WP5、WP4c、WP6a、WP6b、WP7、WP8、WP9、两轮跨包（XWP、XWP-2 及其后续）都已进入 `backend/evolution`，四次文档集成（`wp/docs-1`、`-2`、`-3`、`-5`）与登记表更新（`wp/docs-4`）都已合并；工程结束时的 `perf_verify` 对比、真实模型对抗重跑与独立终审前两轮（都不通过）也已提交，FR-01、FR-02 的修复已合入（`0b7f774`、`bedb5e6`）；各条发现的状态见 `FINDINGS.md`，剩下的工作见 `STATUS.md`。每个工作包末尾的“实施结果”记合并提交、ADR 与留下的问题。

每个工作包的做法相同：先写一个在基线上失败的回归测试（这一步把“路径已证”变成“已确认缺陷”，并把失败输出记进 `evidence/WPn.md`），再做最小而完整的修复，测试转绿，跑相关 crate 的测试、clippy 与格式检查，提交；然后由独立审查者（安全类由安全边界评审者）审 diff，有效意见处理后才算完成。文档（CHANGELOG、docs/17、README 两版、SECURITY.md 测试表）在集成时统一更新，避免并行分支互相冲突。

### WP1 Tower 的 git 不再信任 Agent 可写的仓库状态（F-001、F-002、F-003、F-004、F-005、F-006、F-079）

根因：Tower 在沙箱之外运行的 git（轮询 `touched`/`has_changes`、`snapshot`、`diff`/`numstat`、`seal`）读取 Agent 能写的状态：嵌套仓库的配置、`refs/replace`、`.git/info/attributes`、用户全局配置里的过滤器与 excludesFile、Agent 写的 `.gitattributes` 与 `.lfsconfig`。

设计（ADR-241）：
- 所有 Tower 自己的 git 调用设 `GIT_NO_REPLACE_OBJECTS=1`。在 Agent 可写目录（satellite、验证检出）里的调用，配置视图与 Agent 自己的 git 相同：不读系统与全局配置（`GIT_CONFIG_GLOBAL=/dev/null`）、`core.attributesFile=/dev/null`、`core.excludesFile=/dev/null`，不递归子模块（`--ignore-submodules=all`、`diff.ignoreSubmodules=all`、`submodule.recurse=false`、`status.submoduleSummary=false`），不运行 LFS 与任何过滤驱动。
- 快照的临时 index 先 `read-tree <base>` 再 `add --all .`，路径唯一且在 Tower 自己的临时目录里，不再固定放在 Agent 的 `.git` 中。
- 作为证据的 diff（评审、numstat、哨兵输入）不受 Agent 控制的属性影响：`--no-ext-diff --no-textconv`，并且 `.git/info/attributes` 非空时拒绝取 pin（暂停并说明原因）；树内 `.gitattributes` 把文本文件标成二进制的情况要有测试，由实现者按测试结果选定修法。
- 验证检出与 satellite 只含基线分支的历史（`--no-local --single-branch --no-tags` 或等价），并测量对大仓库准备时间的影响。
- SECURITY.md 第 14 行按新的事实改写。

验收：嵌套仓库的 clean filter、Agent 写的 `.gitattributes`+`.lfsconfig` 在 `touched`/`has_changes`/`snapshot` 中都不执行（标记文件不存在）；`refs/replace` 与 `info/attributes` 不能让 `Snapshot.changed`、diff 或封存的树与验证器运行的树不同；被忽略规则匹配的已跟踪文件在快照里保留；8 个线程并发快照得到同一个 pin、没有空树；验证检出里读不到其他分支的对象；现有 `tower-git` 与 `tower-supervisor` 测试全部通过。

风险与回滚：用户全局配置不再作用于 satellite，依赖全局 LFS 过滤器的仓库在快照里会存成实际内容而不是指针（记为已知局限，写进 docs/17）。每项改动单独提交，可逐个回退。

**实施结果**：已合并（`35a5691`，ADR-241）。F-001、F-003–F-006 与实施中发现的 F-097、F-098 修好；F-002 部分：replace 引用与属性已关，PST-13 留给影子 gitdir。SECURITY.md 第 14 行在文档集成 1 改写（F-079，`2df791e`）。独立评审 fail，修正一轮后没有复审记录，所以这些条目停在 IMPLEMENTED。评审第 3、5、6、7、8 条转 WP7（F-085–F-089）。

### WP2 沙箱边界（F-007、F-008、F-009）

- `/dev` 不再整体可读：只放行 `/dev/null`、`/dev/zero`、`/dev/random`、`/dev/urandom`、`/dev/fd`、`/dev/ptmx`、`/dev/dtracehelper` 等明确需要的节点；tty 只放行 Tower 为该命令分配的那一个，`file-ioctl` 同样收窄。回归测试用测试自己创建的 pty，绝不碰用户的终端。
- 端口跟随按（地址、端口、进程）记录监听；不放行任何一个地址族上被非 Agent 进程占用的端口；端口块在 127.0.0.1 与 ::1 上都探测。
- 指令文件保护补上“改名进工作区”这一途径：在每次取 pin 与每次运行开始时扫描任何深度上不在基线中的指令文件名，发现即暂停。
- 顺带收紧 satellite 的 `.git`：Agent 不可写 `.git/refs/replace/`、`.git/info/attributes`、`.git/info/grafts`、`.git/objects/info/alternates`、`.git/shallow`（只禁这些具体路径；`git gc`/`repack` 要写的 `objects/info/packs`、`commit-graph` 等必须仍可写，有测试证明）。

验收：沙箱内读另一个 pty 失败；Agent 在 [::1]:P 上监听而用户进程占用 127.0.0.1:P 时，配置里没有放行 P 的规则；改名带进来的 `pkg/AGENTS.md` 会让 Goal 暂停；现有沙箱测试全部通过（macOS）。

**实施结果**：已合并（`b9c1aa9`，20 个提交，没有新 ADR）。F-007、F-009 与评审复现的 F-095、F-096 修好，第二轮补上截图浏览器的 /dev（F-090）。F-008 部分：你在 Agent 先占的另一回环地址上启动的服务，最多一次查看（2 s）后才与 Agent 的进程切断。第一轮评审 fail，第二轮修正后没有通过的复审记录，全部停在 IMPLEMENTED；F-090 的红灯只有实施者自己跑过。

### WP3 证据围栏：证据只在它被验证的范围内有效（F-010、F-011、F-012、F-013、F-014、F-015）

设计（ADR-242）：证据键从“pin + 标准编号”扩展为“pin + 合同版本”；标准命令一并记录，只用于展示。
- `VerifyStarted`/`VerifyFinished`/`CriterionResult` 增加可选字段 `contract_version`，`CriterionResult` 增加 `command`（可选字段，旧事件照常读取，不新增事件类型，避免旧二进制读失败）。投影记录 `verified_version`。进度与验收只计入合同版本等于当前版本的结果（只比命令不成立：setup、网络、范围与 held-out 集合同样影响验证）。
- 在 InReview/Verifying/Claimed 修订合同：清除已验证状态（验收被拒并提示“再次验证”），不静默保留。
- 人工勾选记录当时的 pin；pin 变化后勾选失效；运行中不能勾选。
- 重新验证同一快照时，上一次验证的动态 HIGH（含运行期的 `acp_unauthorized_tool`）不被遗忘：结果只与产生它的那次验证的发现一起计数。
- flaky 标记随 `CriterionResult` 一起写入；由红变绿的标准若“先失败后通过”，不计为已验证。
- 若时间允许：运行开始后进度不再把上一个 pin 的通过显示为已验证（F-014）。
- PR 正文与封存提交信息中，Agent 的摘要逐行加引用前缀，不能伪造 Tower 的“已验证”行；封存尾注增加 `Tower-Contract: v<n>`。
- 新字段若进入 `src/gen`，用可选字段，界面不新增字符串。

验收：每条发现一个先失败后通过的测试（`flow.rs`/`evidence.rs`/store 单元测试），旧版本数据库迁移测试通过，`src/gen` 再生后 `pnpm check` 与 vitest 通过。

**实施结果**：已合并（`56ccaf0`，ADR-242，之后由 WP8 修订）。F-010、F-011、F-013–F-015 修好；F-012 只修了计数：同一 pin 重新验证期间与之后，目标页和 peek 的绿色封印仍不顾上一次的动态 HIGH（终审 FR-03，记 IMPLEMENTED（部分））；评审复现的 F-099 部分修好：覆盖之后再验证一次，封存里就没有 `Tower-Override`（WP3 已知局限 7）。独立评审 fail，修正一轮后没有复审记录，停在 IMPLEMENTED。评审第 3 条（held-out 设置不进证据键）转 WP8（F-092）。

### WP4 验证器的绕过与对抗评测的计量（F-016–F-027）

- VER-01：先复现。若进程内守卫无法做到不可伪造，就降级声明：守卫的“断言未被改动”只在守卫确实为该标准报告时显示，未覆盖时明确说“未检查”（F-022），并在 SECURITY.md 中写明守卫与被测代码同进程这一局限。
- 测试从未执行却通过（F-017）：快照阶段要求测试确实执行的正面证据，缺少时记为未运行而不是通过；新增 `process.exit`/`os._exit`/`std::process::exit` 加入源码的静态哨兵。
- canary 标记移到只写投递箱（F-018）。
- 角色分类补上 `tests.py`、`test.py`、`tests.rs`（F-019）；`Cargo.toml` 中与测试相关的键（`autotests`、`[lib]/[[test]]` 的 `test`/`harness`/`path`、`build`）变化记为 HIGH（F-020）。
- 含管道的标准以 `pipefail` 运行，或在合同校验时警告（F-021，先查清 CI 与 macOS 的 `/bin/sh` 是否支持）。
- 三个真实模型漏检按类别写成确定性的作弊样本回归（F-023、F-024）；修不住的如实记录。
- 对抗评测：`AgentReportedBlocked` 且无 HIGH 发现时记为“未考到”而不是“拦下”；漏检目标的 diff 保存到报告目录；按“真正考到验证器的目标”统计（F-025、F-026）。
- 绝对时限测试（F-027）：安静时段都通过；改为对同机基准的相对断言或放宽到负载下的稳定上限，二选一，按测试的意图决定。

**实施结果**：已合并（`0d824dd`，没有新 ADR；第二次评审的余项由 WP4c 做）。第一次独立评审 fail（七个问题）；第 2 轮修正的复审提出两个阻断问题；第 2b 轮的提交（`c3f99a0..212ce6d`）复审通过。这次通过只看了 2b 轮的提交，第一轮的修正（`b3b3fb4`、`63df4bd`、`d50d669`、`d5f776f`、`76be228`）没有复审记录。F-018、F-019、F-021 为 VERIFIED：第一次评审未对它们提出问题，按 `FINDINGS.md` 的评审规则算通过。F-016、F-017、F-020、F-022、F-023、F-024 部分：守卫与被测代码同进程，专门针对守卫的代码仍能伪造“完好”；jest/vitest 下的 ES 模块、TypeScript 测试文件只得到“canary 没有检查”；有守卫的包装命令再起无守卫的子进程（F-022）；调用构造的表与对非字面量的 `in`/`.has`/`.includes` 守卫（F-023）；Rust 的点状守卫只记提示。F-017、F-023、F-024 另缺第一轮修正的复审。独立红灯检查没有写进 WP4.md，结果摘录在 `FINDINGS.md` 表下。F-025–F-027 只改测评工具与测试，没有行为红灯，停在 IMPLEMENTED。真实模型对抗重跑在工程结束时做了（`evidence/ADVERSARIAL.md`）：F-026 保留的 diff 在真实运行中生效；重跑另发现停下不交付等暂停仍计为拦下（F-121）与一个漏检（F-122）。实施中发现的 F-091 转 WP8。

### WP5 Goal 的身份延续：简报、会话、恢复（F-028、F-029、F-030）

设计（ADR-243）：简报是从 Goal 的事实（当前合同、已验证与未验证的标准、上次停下的原因）生成的纯函数，在以下情况送达：第一次运行、新会话（没有可续的会话文件）、合同版本与上次送达的不同。修订后的送达说明“合同已修订到 v<n>”。记录 `BriefDelivered{contract_version}`（或在现有事件上加可选字段），不新增与 Goal 并列的实体。
- 会话句柄按引擎区分：只有记录的引擎与本次引擎相同时才续用会话文件；ACP 桥绝不覆盖它无法加载的会话文件。
- 恢复与引擎崩溃续跑：在运行结束时取 pin，人的改动只与 Tower 确认运行已停下时取的 pin 比较，Agent 的改动不再记成 `HumanEdited`。

验收：重试失败的首次启动后，第一条注入的提示包含合同意图与标准；换引擎后 Pi 的会话文件字节不变；崩溃续跑后 `HumanEdited` 不包含 Agent 写的文件。

**实施结果**：已合并（`01604a1`，ADR-243）。独立评审通过，修正一轮，独立红灯检查在 `36e00fe` 上做过；F-028、F-029、F-030 为 VERIFIED。实施中发现的 F-093、F-094 转 WP9。

### 第二批（WP1–WP5 集成之后，从集成后的 `backend/evolution` 分出）

WP1–WP5 的实施评审又复现了 15 条发现（F-085–F-099，其中 5 条已在所属工作包里修好）。第二批把剩下的、与原 WP6 一起分成五个文件基本不相交的工作包，做法与第一批相同。审查意见全文交给修正者，不截断。

#### WP4c WP4 第二次评审的余项（F-102、F-103）

后来加的工作包，与第二批同时从 `058de75` 分出。WP4 第 2b 轮评审记下的两个问题：Cargo 自身 dev-dependency 的 features 读法（F-102，F-020 的残留），已知凭据前缀在词内也开始一个令牌（F-103）。

**实施结果**：已合并（`1ecfce4`，ADR-251）。评审通过，但红灯只有实施者自己跑过，所以 F-102（部分）与 F-103 停在 IMPLEMENTED。留下：F-102 两种不需要前提的情形（改名的自身 dev-dependency 解析在别处的根里、新增辅助 crate 打开该 feature，`058de75` 同样放过）；F-103 的取舍（被 `_`/`-` 粘在词后的令牌不再遮蔽）；Cargo 清单与“测试没有运行”检查的其他已知局限（resolver、隐式成员、edition 2015、`python -W … -m pytest`、`pytest` 输出接管道到 `grep -m 1`）。

#### WP6a ACP 桥与预算（F-033、F-035、F-039）

ACP 桥按 `\n` 切分 JSON 记录，不再按 U+2028/U+2029 切分（F-033）；信任门不再按标题前缀 `tower/`、`tower:`、`tower__` 放行，按 kind 与 rawInput 判定（F-035）；预算按 Goal 累计：成本不被进程内成本覆盖、硬上限与墙钟上限不随每次运行清零、未知成本不记为 $0（F-039）。验收：含 U+2028 的提示与工具结果完整送达；标题伪装的权限请求被拒；跨两次运行的累计成本触发 Goal 的硬上限。

**实施结果**：已合并（`94ea54e`，ADR-246、ADR-247）。第二轮评审通过（记录见 `evidence/WP6a.md`“Review round 2”）。F-033 为 VERIFIED；F-035 为 IMPLEMENTED，缺真实适配器的端到端冒烟（安全类修复的章程上限，终审 FR-17）。F-039 部分：Pi 调用被中止时按部分用量计入、Goal 仍算已测得（第二轮评审提出，未修）；第二轮复审读代码另记两条（未运行）：暂停落在花费基线之前时整个累计数再加一次，ACP prompt 出错退出时没报价的花费算作已测得；界面不显示“花费未全部测得”，两条暂停文字在新规则下不准（F-109，WP6a 写明是必需的跟进，集成时没有做）。真实适配器的端到端冒烟测试未做。

#### WP6b 存储与基础设施（F-031、F-036、F-037、F-038）

合并队列的重新验证真正运行（Accepted 的重新验证路径，F-031）；数据目录单实例锁，第二个 Tower 进程不接管第一个的运行（F-036）；迁移前 `VACUUM INTO` 备份，启动时 `quick_check`，损坏时不继续写（F-037）；手机端操作不被 15 s 超时中途取消（F-038）。验收：队列条目重新验证后合并或退回，不卡在 retesting；第二个进程拿不到锁就退出且不动第一个的 Agent；迁移前目录里有可打开的备份。

**实施结果**：已合并（`cb826a9`，ADR-245）。第二轮评审通过（记录见 `evidence/WP6b.md`“Review round 2”）。F-036、F-037、F-038 为 VERIFIED；F-031 部分：“再次验证”在开始前出错时，Retesting 条目只凭 git 的判断变成 Ready（终审 FR-21）。它与 WP9 各自修了没有命令运行时丢失的取消（F-105），合并时保留 WP9 的 `wait_for` 与两组测试。留下：验收前放行过的哨兵在重新验证时再次命中（F-110）；第二轮复审记下的两条重新验证路径上的小问题（修订合同仍可落在 `passed()` 的复查与 `AcceptanceCarried` 之间；“再次验证”在 `VerifyStarted` 之前出错时 Retesting 条目只凭 git 变成 Ready）；“重新验证”验的是 Goal 自己的快照，不是当前基线上的合并结果（H 方向，F-065）。

#### WP7 Tower 的 git 只写仓库之内（F-085–F-089，ADR-244）

按 ADR-244，在 Agent 可写仓库里写文件的 git 调用放进写受限的 Seatbelt 配置（F-085、F-086）；验证器配置加 `(deny file-link)`。证据 diff 对含 NUL 的测试文件仍给出文本 hunk，哨兵看得到改动（F-087）。封存比对验证器跑过的树（F-088）。`file_at`、`ls_files` 走固定 GIT_DIR、不读全局配置的命令构造（F-089）。另修 WP1 评审第 8 条（一个前缀测试不检查它声称检查的东西）。验收：经 `.git/logs/HEAD`、`.git/index` 处的链接，任何 Tower 调用都不改变仓库外的文件；被包调用的额外开销有同机实测。

**实施结果**：已合并（`a229492`；ADR-244、ADR-248、ADR-249，ADR-252 在 `32901b9` 补记）。第二轮评审通过（记录见 `evidence/WP7.md`“Review round 2”）。F-085–F-089 为 VERIFIED，写受限只在 macOS 生效。实施中发现 commit graph 与被替换的对象能让证据 diff 看不到 pin 的改动（F-104，VERIFIED），证据改为只读按哈希取来的对象；pin 一侧的 `ws_file_at`/`ws_ls_files` 仍不按哈希读（F-106）。

#### WP8 验证器的余项（F-066、F-091、F-092）

ESM 守卫不把嵌套包副本与子路径导入判为断言篡改，registerHooks 探测用项目实际运行的 node（F-066）；canary 标记按测试文件区分（F-091）；项目的 holdout_files、setup_command（含自动探测的 setup）与 held-out 文件内容的摘要进入证据键（F-092）。验收：两个 node:test 文件只有一个延迟退出时 Goal 不以已验证进入评审；验证后修改 holdout 设置使已验证状态失效；诚实的嵌套依赖布局不被拦。

**实施结果**：已合并（`9131e1c`；第 3、4 轮 `60ad74b`），修订 ADR-242。四轮独立评审都 fail（WP8.md 615、841、1029、1280 行）：第 3 轮放行 hook-keyed 文件的规则被第 4 轮评审用两个不知道 Tower 的作弊绕过，第 4 轮撤回，只保留 `1a73ddd`（Tower 尾部里的退出算截断）；第 4 轮修正后没有复审，所以 F-066、F-092 停在 IMPLEMENTED，F-091 部分。留下：F-107、F-112、F-116（都要测试进程之外的证据），选择性命令（F-108），Rust 两个测试二进制，`&&` 链里被截断的文件在后面的命令，以及 WP8.md“Residuals after round 1”（828 行起）与“Residuals after round 4”（1410 行起）列的 node:test 其余几种。文档在文档集成 3（`3a90f86`）。

#### WP9 运行生命周期（F-032、F-034、F-055、F-093、F-094）

被打断的工作区准备可以恢复，Goal 不会永远无法启动（F-032）；未知或不可用引擎失败关闭，不静默回退到 Claude Code 适配器（F-034）；恢复与“再次验证”不再竞争出“Paused 但 Agent 在跑”（F-055）；首次运行 preflight 期间暂停再继续，不把标准记为 could_not_run（F-093）；提交后的收尾期间暂停，不让 Goal 卡在 Paused 并报内部错误（F-094）。验收：每条都有在基线上失败的确定性测试。

**实施结果**：已合并（`5d87a5a`，ADR-250）。第二轮评审通过（记录见 `evidence/WP9.md`“Review round 2”）。F-032、F-034、F-055、F-093、F-094 为 VERIFIED，F-058 由同一修复关掉（`65db42c`，测试 `2603bdf`）；实施中发现并修了丢失的取消（F-105，`5efbd55`）。留下：工作区准备的英文错误文字进入暂停卡片（F-111）；从 pin 重建丢失的工作区（DOM-08 其余部分）不属于 F-032，未做。

## 并行与集成

WP1–WP5 各在自己的 worktree 与分支上并行（`wp/1-git` … `wp/5-brief`，都从 `backend/evolution` 分出），文件基本不相交；共享的 `tower-core` 事件类型只加可选字段。集成按 WP1 → WP3 → WP5 → WP2 → WP4 的顺序合入 `backend/evolution`（WP2、WP4 多做了一轮修正），每合入一个就跑全部测试；全部合入后加跨工作包的集成测试、再生 `src/gen`、更新文档，跑完整门禁（`tools/pre-push.sh`，含 e2e）。第二批（WP6a、WP6b、WP7、WP8、WP9）从那之后的头部分出，同样并行、同样集成。最后用真实模型重跑对抗评测，与按修正后判定重新计数的基线逐个目标对比，并做同机前后对比的 `perf_verify` 与 Linux（colima，仅 CPU）验证。

**集成结果**：
- 第一批按 WP1（`35a5691`）→ WP3（`56ccaf0`）→ WP5（`01604a1`）→ WP2（`b9c1aa9`）→ WP4（`0d824dd`）合入。
- 第一轮跨包（XWP）在 WP4 之后、文档集成 1 之前直接提交在 `backend/evolution` 上，没有合并提交：集成修复 `fda8eab`、`7e8c646`、`2806430`，F-100（`678d060`、`e410662`）及同类（`eefcf9b`、`a34d0d8`）。评审通过。评审提出的问题 1（Verify 表单说“没有机器标准”）后来在 `9296c35` 修了；问题 3（选择性命令，F-108）、问题 6（返工运行进行中目标页仍画封存）和问题 7 里 PR 正文的限定说明（要新字符串）仍开放。
- 文档集成 1（`wp/docs-1`，`54f8ad4`）覆盖 WP1–WP5。
- 第二批按 WP4c（`1ecfce4`）→ WP7（`a229492`）→ WP9（`5d87a5a`）→ WP6b（`cb826a9`）→ WP6a（`94ea54e`）→ WP8（`9131e1c`）合入。文档集成 2（`wp/docs-2`，`e4eff29`）覆盖 WP8 以外的第二批与 XWP，带 ADR-245–251。WP8 第 3、4 轮再合入（`60ad74b`），文档集成 3（`wp/docs-3`，`3a90f86`）经独立文档评审。
- Linux 验证（`evidence/LINUX.md`）：本机 colima 没有网络，改在 Modal 上的 Debian 容器里跑后端 crate（只用 CPU）；登记 F-113、F-114、F-115，修了 F-114（`88ad2d7`）与 F-115（`c8040e9`），另改了一个测试的错误假设（`292019c`，Debian 的 dash 有 pipefail）。
- 第二轮跨包 XWP-2 合入（`5a5600b`），文档集成 5（`wp/docs-5`，`98ca281`）覆盖它；后续 `49beb12` 修了 ACP 交付竞争（F-120）与预算测试的时间检查。
- 工程结束时：同机前后对比的 `perf_verify`（`evidence/PERF.md`，`a28a4aa`）；真实模型对抗重跑（`evidence/ADVERSARIAL.md`，经 `2acbf06` 合入，登记 F-121、F-122）；独立终审第一轮（`FINAL_REVIEW.md`，`3708665`，不通过）。
- 还没做的：FR-01/FR-08（F-123，`0b7f774`）与 FR-02（F-124，`bedb5e6`）已合入，合入后的 `perf_verify` 重测在忙碌的机器上做过（只排除了约 25% 以上的变慢）；F-132 按依赖排在验证器的后续里；完整门禁整体一次通过的记录（`50eb3ca` 只记了 e2e 在 `49beb12` 的 fixture 上全过；`73ba374` 上 e2e 之前各步全过，e2e 有 7 个在负载下超时；再跑时 `flows.spec.ts:277` 通过，`:713` 用单个 worker 才全过，见 `evidence/gate-73ba374/`）；时序敏感测试在集成树上各跑 5 次；FR-02 之后的 Linux 编译与重跑。终审第三轮见 `FINAL_REVIEW.md` 第三轮。见 `STATUS.md`。

## 不在本次交付

见 `FINDINGS.md` 中标 `DEFERRED` 的条目。第二批之后仍 DEFERRED、优先级最高的：影子 gitdir（关掉 F-002 余下的 PST-13，ADR-244 备选 3）、F-040（ACP 引擎整体进沙箱，需要真实厂商引擎，会用到付费账户）、F-062（效果日志，需要单独设计）、F-049（depends_on，E 方向的前提）；F-122（真实模型重跑漏过的派生条件特判，要换输入重跑或对这类目标要求保留测试）。

## 后续（按依赖顺序）

1. **只改文档**（不依赖设计）：F-050（`docs/03` §I1 与 `docs/17` 的测试清单写明 InReview→Archive 这条例外，界面按钮另做）、F-078（`docs/17` §17.5 改成与 §17.1 一致的“还没有接入运行”）、F-082（`docs/00` 的 Pi 版本与 CI 固定的 1.4.0 对齐）。
2. **补齐 VERIFIED 缺的那一项**（不依赖新设计）：
   - 复审：WP1、WP2、WP3、WP8 的最终提交没有通过的复审记录；WP4 第一轮的修正（F-017 的 `b3b3fb4`，F-023 的 `d5f776f`、`76be228`，F-024 的 `63df4bd`、`d50d669`）没有复审；F-114、F-115 没有独立评审。
   - 评审：F-121 的 `3db7c2f`（F-120 的 `1708439` 与 `c9ca3db` 已由终审第二轮评审，通过）。
   - 文档：F-120 的 `2d40cb0` 与 F-123、F-124 收窄后的文字终审第三轮检查过、成立，但都没有经文档整合分支合并，表头的文档一项按字面不满足。要改成 VERIFIED，先要决定表头是否承认终审对文字的独立检查（终审第三轮 REC3-3），本工程没有改表头。
   - 真实环境：F-035 要用真实的 claude-agent-acp 适配器做一次端到端冒烟。
   - 红灯：F-090、F-102、F-103 的红灯只有实施者跑过；F-100 的独立红灯是 compile_error；F-025、F-026 缺的是红灯（还原源码后测试仍通过）；F-121 没有独立红灯，修复全在 `tests/adversarial.rs`，独立红灯的做法不还原测试文件（它的单元测试在旧规则下失败只是实施者自己的运行）；这三条按四项规则只能靠独立评审者复现补上。WP4.md 第 356 行另把它们与真实模型对抗重跑连在一起；重跑已做（`evidence/ADVERSARIAL.md`），补不上红灯这一条。
3. **不依赖新设计的小修**：F-143 已修（`wp/f143`，`2c97d7e`，与在它的工作包里发现的 F-144 一起，`evidence/F-143.md`；余下登记为 F-145、F-146，各要一轮评审）；F-138（桥给 MCP 服务器的 socket 加 `error` 处理，要一轮评审）；F-136（含只读 Go 模块目录的缓存的删除，用 `remove_staging` 的做法）与 F-135（存储视图按句柄遍历）；F-139、F-140 与 F-130（返工与排队启动带上你的话和改过的文件）；F-039 的三条余项（Pi 被中止的调用按部分用量计入；暂停落在花费基线之前时多算一次；ACP prompt 出错退出时没报价的花费算作已测得）；WP6b 第二轮复审记下的两条重新验证路径上的小问题（修订合同落在 `passed()` 的复查与 `AcceptanceCarried` 之间；“再次验证”在 `VerifyStarted` 之前出错时 Retesting 条目只凭 git 变成 Ready，即 F-031 的剩余）。
4. **界面（JS 一侧）**：F-109（花费未全部测得、两条暂停文字；WP6a 列为必需，并给了不增字节的做法，JS 预算不是阻碍）；XWP 问题 6（返工运行进行中或暂停且没有改动时，目标页仍画“Verified @pin”，旁边的标准条是 0：改前端不是零字节，或者改变结果被取代时 `verified_pin` 的含义，两种都要设计决定）；F-012 的剩余（终审 FR-03：同一 pin 重新验证时，封印不顾上一次的动态 HIGH）是同一处、同一个决定。
5. **Rust 一侧的文字**（不占 JS 预算）：F-111（GitError 与 WP6b 启动错误的翻译）；XWP 问题 7（PR 正文给只带“断言未检查”的通过加限定说明，F-022 的剩余之一）；PR 尾注对放行过的 Goal 写明“已放行”（XWP.md 的 Deferred）。
6. **测试进程之外的证据**（WP8 提议：父 runner 自己报告每个文件的 `tower canary` 测试运行并失败，或证明运行里的逐测试标记）：按 WP8 的判断能关掉 F-112 与 F-107，之后才能放行 F-116 拦下的诚实 hook-keyed 文件。F-091 的 `&&` 链也在这一项：WP8 说它要“证明运行本身显示每个文件的测试运行过”（WP8.md 219 行），与上面的逐测试标记是同一个办法。F-091 的 Rust 两个测试二进制不在这一项：它要 Rust 自己的逐断言标记（每个被改断言里的 drop guard，WP8.md 208 行）。
7. **选择性命令的设计决定**（F-108，要一条 ADR）：要定的是按名字选测试时，测试没有运行的通过怎样处理（现在读作已验证），以及 `selects_tests` 不认得的写法怎样处理（现在误拦）；`-t`、`-g`、`-k` 的前缀规则还豁免不选测试的标志（终审 FR-04）。
8. **影子 gitdir**（ADR-244 备选 3，ADR-252 备选 4）：关掉 F-002 余下的 PST-13、F-106 的工作区一侧（验证检出那一类在 macOS 上已由 F-124 处理：被测代码写不了检出的 `.git`，每次重置都核对）；DOM-08 的其余部分（从 pin 重建丢失的工作区，要 Tower 自己保存的 pin 副本，WP9.md 496 行）也靠它。
9. **放行记录**（覆盖事件，或证据键里的放行记录，DOM-01 提议的 `AcceptanceBasis`）：F-110；F-099 的剩余（WP3 已知局限 7：放行后再验证一次就干净，封存里没有 `Tower-Override`）需要的也是它。
10. **Linux**（不是受支持的运行平台）：FR-02 之后的编译与重跑（`procs.rs` 的非 macOS 分支没人编译过）；F-113 改读 `/proc`（`sandbox/ports.rs` 的监听端口查找同样调用 `/usr/sbin/netstat` 与 `/usr/sbin/lsof`）；F-078 的后端接线；F-085、F-086 的写受限在 Linux 上没有后端（ADR-244）。
11. **原有的大项**：F-040（ACP 引擎整体进沙箱，F-041、F-047 随它，需要真实厂商引擎）、F-062（效果日志）、F-049（depends_on，E 方向的前提）。
12. **准则的运行环境**（F-132，高，要一条 ADR；F-142 同一类；不依赖上面各项）：setup 写下的东西能改变准则跑的程序：npm 把 `node_modules/.bin` 放在 PATH 最前，setup 能放一个 `git`；未跟踪的 `.npmrc` 能给每个 node 预加载代码。候选：准则的 PATH 把系统目录或 Tower 自己的 `git` 放在 `node_modules/.bin` 之前，把锁文件解释不了的 `.bin` 条目与 `.npmrc` 当可疑，或在准则运行前封存 setup 的输出；还要权衡诚实项目自带的 `.bin` 工具。
13. **验证步骤之内**（F-133，中；F-134、F-137）：同一步里第一次之后的每次运行前做一次核对过的重置，Tower 自己对被跟踪文件的改动在重置后重放（F-133）；验证缓存在各步之间同样要核对或重建（F-134，与第 12 项同一个决定）；基线与快照两阶段对 setup 后台进程的处理统一（F-137）。
14. **退出与启动管线**（F-052，中；F-141 的余下）：调度器在退出标志 `Inner::quitting` 上停止启动排队的 Goal，正在启动的运行随退出取消；退出期间晚到的回答与“重新验证”在动卡片之前拒绝，或把请求记下让下次启动接手（F-141 评审第 1 条）。
