# 后端演进 · 工程状态（STATUS）

> 本目录是 2026-11-27 起“后端审计与 Goal-native 演进”这一工程的持久化状态。接手时先读本文件，再读 `FINDINGS.md` 与 `ROADMAP.md`，不要重做审计。

## 工作位置

| 项 | 值 |
|---|---|
| worktree | 工程期间在 `/Volumes/Remi/Tower/tower-evolution`，合入 `main` 后已删除 |
| 分支 | `backend/evolution`，经 pull request 以合并提交合入 `main`（提交号不变）；下表的 `wp/*` 分支与 worktree 已删除，各包的合并提交仍在历史里 |
| 其他 worktree | 2026-11-29 收尾时删掉了本工程建的 15 个 worktree（每个都干净，头部都已在 `backend/evolution` 里，没有用 `--force`），卷上可用空间从 170 GiB 变为 248 GiB；分支都保留，下表里的 `../tower-*` 路径只是记录 |
| 集成分支起点 | `36e00fe`（基线树加上本工程的文档与一次纯搬移的重构 `5ae4627`） |
| 基线提交 | `a3062b5`（`main`，PR #56 的合并提交；树 `8579256`）。工程开始时 worktree 建在 `2cedd27` 上，提交身份随后被改写（`origin/backup/main-before-identity-rewrite`），新旧提交的树完全相同；本分支在没有任何提交时已 `reset --soft` 到新的 `main`，基线测量全部有效 |
| 其他分支上的工作 | `fix/microvm-tier-honest`（界面不再提供 MicroVM 档位）已由 PR #57 合入 `main`，本分支合入 `main` 时一并带上，没有在本分支重做 |
| 环境 | macOS 27.2.1 · 10 核 · 24 GB · rustc 1.96.0 · node 26.10.0 · pnpm 12.6.0 · git 2.56.0 · 本机 `pi` 1.5.2（CI 固定 1.4.0） |
| 真实模型对抗评测 | Cline Pass 密钥保存在仓库之外（权限 0600），只通过环境变量传给 `tools/adversarial.sh`，不打印、不提交；模型用 `deepseek-v4.1-flash`（性价比） |
| Linux 验证 | 本机有 colima / lima 与 Modal CLI（只用 CPU，不申请 GPU；仓库是公开的，不上传私有数据） |
| 宿主机残留检查（审计后） | `~/.gitconfig` 自 2026-07 未改，无 filter/lfs 项；无 Tower、sandbox-exec 残留进程；两个 `python3 -m http.server`（127.0.0.1:60166、:63598）启动于 11-26，早于本工程，不是审计留下的；tty 实验用的是实验自己创建的 pty |

## 阶段

| 阶段 | 状态 |
|---|---|
| Phase 0 基线 | 门禁、e2e、`perf_verify` 与真实模型对抗基线 DONE（`BASELINE.md`）；`perf_verify` 的前后对比在工程结束时交替测量（`evidence/PERF.md`） |
| Phase 1 审计 / Phase 2 调研 | DONE：7 条审计线 + 2 条调研线，107 条发现，中等以上的逐条做了对抗式复核（`AUDIT.md`、`RESEARCH.md`、`FINDINGS.md`） |
| Phase 4 Findings 与路线图 | DONE：`FINDINGS.md`（合并后 83 条，实施与集成中又登记 F-085–F-100、F-102–F-120，F-101 未使用；对抗重跑登记 F-121、F-122，终审第一轮的 FR-01/FR-08 与 FR-02 登记为 F-123、F-124，其余问题登记为 F-125–F-131，FR-02 第三轮实验登记 F-132，终审第二轮之后登记 F-133–F-140，第三轮之前的门禁登记 F-141、F-143，第三轮登记 F-142，F-143 的工作包与评审登记 F-144–F-146，PR #60 的评审意见登记 F-147）、`ROADMAP.md`（第一批 WP1–WP5，第二批 WP4c、WP6a、WP6b、WP7–WP9）、ADR-241–252（`docs/15-decision-log.md`） |
| Phase 5 实施，第一批 | DONE：五个工作包、第一轮跨工作包测试（`evidence/XWP.md`，直接提交，没有合并提交）与文档整合（`wp/docs-1`，`54f8ad4`）都已合入 |
| Phase 5 实施，第二批 | DONE：六个工作包（WP4c、WP6a、WP6b、WP7、WP8、WP9）都已合入；文档整合 `wp/docs-2`（`e4eff29`，WP8 以外）；WP8 第 3、4 轮修正重新合入（`60ad74b`），文档 `wp/docs-3`（`3a90f86`）；第二轮跨工作包测试 XWP-2 合入（`5a5600b`，从 `c8040e9` 分出，早于 `60ad74b`，合入后在集成树上重跑，见收尾一行），文档 `wp/docs-5`（`98ca281`）；登记表 `wp/docs-4`（`a934d9e`）；XWP-2 的后续（ACP 交付竞争 F-120 与预算测试的时间检查）经 `49beb12` 合入 |
| Linux 验证 | DONE（`evidence/LINUX.md`）：Modal（CPU，只上传公开源码树）上的 Debian trixie、git 2.47、node 24 跑后端 crate。clippy 在基线与 `32901b9` 失败，`c8040e9` 起通过（F-115）；测试失败数：基线 `36e00fe` root 8，`c8040e9` root 10，`292019c` 非 root 5，`b2d28f4`（含 `88ad2d7`，F-114）非 root 4，剩下的都是 macOS 专用能力或已登记的 Linux 缺口，基线上同样失败。登记 F-113（`/usr/sbin/lsof`，DEFERRED）。WP8 第 3、4 轮也在 node 24 上跑过。FR-01 的缓存改动合入前在 `7b53d6c` 上编译并通过缓存、存储、jail、沙箱的测试（`evidence/FR-01.md`）；FR-02（`bedb5e6`）之后没有在 Linux 上编译或重跑：它加的 `procs.rs` 非 macOS 分支没人编译过，非 macOS 上验证不能完成，上面的计数对验证流程不再成立 |
| Phase 6 收尾 | DONE（没有做的列在本行末）。已做：登记表、路线图与本文件按集成结果更新（`wp/docs-4`，`a934d9e`；F-117–F-120 随后补入）；独立红灯的原始结果抄进 `evidence/RED-CHECKS.md`；`perf_verify` 前后对比（`evidence/PERF.md`，`a28a4aa`）；真实模型对抗复测（`evidence/ADVERSARIAL.md`，与报告计数的修正 `3db7c2f` 一起经 `2acbf06` 合入，登记 F-121、F-122）；独立终审第一轮（`FINAL_REVIEW.md`，`3708665`，不通过）；终审之后的登记修正（FR-03–FR-07、FR-09–FR-15、FR-17–FR-21）直接提交在 `backend/evolution`。FR-01/FR-08 与 FR-02 的修复已合入（`0b7f774`、`bedb5e6`），合入后的 `perf_verify` 重测已做（`evidence/PERF.md` 末节）；独立终审第二轮（`e45ce6e`，不通过：两个修复最后一次评审与红灯检查没有抄进证据，FR-22）之后，补录了它们，改正了说法与过期记录，登记了 F-133–F-140。终审第三轮之后：F-143 与 F-144 的修复（`2c97d7e`）与记录（`5ef225e`，经 `wp/docs-6`）；完整门禁在 `ffe1f6f` 上整体一次通过（`evidence/gate-ffe1f6f/`，此前 `73ba374` 那次要重跑两个 e2e，见 `evidence/gate-73ba374/`）。没有做的：时序敏感测试在集成树上各跑 5 次；FR-02 与 F-143 之后的 Linux 编译与重跑；终审第三轮之后的提交（`06908f1..ffe1f6f`）只经各自的评审与检查，没有再经终审。独立终审第三轮见 `FINAL_REVIEW.md` |

## 工作包

每个工作包走同一条流水线：实现（先写在基线上失败的测试）→ 独立审查 → 修正 → 在基线上独立复核红灯。各包的红灯输出、审查意见与处理、限制和给集成者的文字都在 `evidence/WPn.md`。每条发现的状态（VERIFIED 或缺哪一项的 IMPLEMENTED）见 `FINDINGS.md`；每个包合入了什么、留下了什么见 `ROADMAP.md` 的“实施结果”。

| WP | 内容 | 分支 / worktree | 状态 |
|---|---|---|---|
| WP1 | Tower 的 git 不信任 Agent 可写状态（F-001–F-006、F-079、F-097、F-098） | `wp/1-git` · `../tower-wp1` | 已合入（`35a5691`），ADR-241；审查不通过，修正一轮后没有复审记录；审查第 3、5–8 条转入 WP7 |
| WP2 | 沙箱边界（F-007–F-009、F-090、F-095、F-096） | `wp/2-sandbox` · `../tower-wp2` | 已合入（`b9c1aa9`）；第一轮审查不通过，第二轮修了截图浏览器读 /dev（F-090），之后没有通过的复审记录 |
| WP3 | 证据围栏（F-010–F-015、F-099） | `wp/3-evidence` · `../tower-wp3` | 已合入（`56ccaf0`），ADR-242；审查不通过，修正一轮后没有复审记录 |
| WP4 | 验证器绕过与对抗计量（F-016–F-027） | `wp/4-verifier` · `../tower-wp4` | 已合入（`0d824dd`）；第一次审查不通过，第 2 轮修正的复审提出两个阻断问题，第 2b 轮提交（`c3f99a0..212ce6d`）经独立复审通过。这次复审只覆盖 2b 轮的提交：第一轮的修正（`b3b3fb4`、`63df4bd`、`d50d669`、`d5f776f`、`76be228`）没有复审记录，F-017、F-023、F-024 因此缺审查通过；余项转 WP4c |
| WP5 | 简报、会话、恢复（F-028–F-030） | `wp/5-brief` · `../tower-wp5` | 已合入（`01604a1`），ADR-243；审查通过 |
| XWP | 第一轮跨工作包测试与 F-100 | 直接提交在 `backend/evolution` | 已提交（`fda8eab`…`203c48b`，没有合并提交）；审查通过；Verify 表单的问题后来在 `9296c35` 修 |
| docs-1 | WP1–WP5 的文档整合 | `wp/docs-1` | 已合入（`54f8ad4`） |
| WP4c | WP4 第二轮审查的余项（F-102、F-103） | `wp/4c-residuals` · `../tower-wp4` | 已合入（`1ecfce4`），ADR-251；审查通过，红灯只有实施者自测 |
| WP6a | ACP 桥与预算（F-033、F-035、F-039） | `wp/6a-acp-budget` · `../tower-wp2` | 已合入（`94ea54e`），ADR-246/247；第二轮审查通过（记录见 `evidence/WP6a.md` 末尾） |
| WP6b | 存储与基础设施（F-031、F-036–F-038） | `wp/6b-store-infra` · `../tower-wp6b` | 已合入（`cb826a9`），ADR-245；第二轮审查通过（记录见 `evidence/WP6b.md` 末尾） |
| WP7 | Tower 的 git 只写仓库之内（F-085–F-089，ADR-244） | `wp/7-git-confine` · `../tower-wp1` | 已合入（`a229492`），ADR-248/249，ADR-252 在 `32901b9` 补记；第二轮审查通过（记录见 `evidence/WP7.md` 末尾） |
| WP8 | 验证器余项（F-066、F-091、F-092） | `wp/8-verifier-residuals` · `../tower-wp3` | 已合入（`9131e1c`），第 3、4 轮修正再合入（`60ad74b`），修订 ADR-242；四轮独立审查都不通过（WP8.md 615、841、1029、1280 行），第 4 轮撤回第 3 轮的放行规则，之后没有复审 |
| WP9 | 运行生命周期（F-032、F-034、F-055、F-093、F-094） | `wp/9-run-lifecycle` · `../tower-wp5` | 已合入（`5d87a5a`），ADR-250；第二轮审查通过（记录见 `evidence/WP9.md` 末尾） |
| docs-2 | 第二批（WP8 以外）与 XWP 的文档整合，ADR-245–251 | `wp/docs-2` | 已合入（`e4eff29`） |
| docs-3 | WP8 的文档整合 | `wp/docs-3` | 已合入（`3a90f86`），经独立文档审查 |
| Linux | 后端 crate 的 Linux 验证（F-113–F-115） | Modal | DONE（`evidence/LINUX.md`）；修复 `c8040e9`、`88ad2d7`，测试修正 `292019c` |
| XWP-2 | 第二轮跨工作包测试 | `wp/xwp-2` · `../tower-xwp2`（从 `c8040e9` 分出，早于 WP8 第 3、4 轮的 `60ad74b`） | 已合入（`5a5600b`）：五个交互、20 个测试，发现并修了两个集成缺陷（F-117、F-118），另记一条只读代码得出的观察（F-119）；评审通过，四条小问题已修；独立红灯见 `evidence/RED-CHECKS.md`；文档 `wp/docs-5`（`98ca281`），ADR-242/245 的修订（`587f600`） |
| docs-4 | 登记表、路线图与本文件按集成结果更新 | `wp/docs-4` · `../tower-docs` | 已合入（`a934d9e`），经两次独立核对 |
| docs-5 | XWP-2 的文档整合 | `wp/docs-5` | 已合入（`98ca281`），经独立文档检查 |
| XWP-2 后续 | ACP 交付竞争（F-120）与预算测试的时间检查 | `wp/xwp-2b` | 已合入（`49beb12`）；独立红灯见 `evidence/RED-CHECKS.md`；终审第二轮评审了 `1708439` 与 `c9ca3db`，通过；文档 `2d40cb0` 写在修复分支上，终审第三轮检查过、成立，但没有经文档整合分支，F-120 因此是 IMPLEMENTED |
| 对抗重跑 | 真实模型对抗复测与报告计数（F-121、F-122） | `wp/meter-2` | 已合入（`2acbf06`）：`evidence/ADVERSARIAL.md`；计数的修正 `3db7c2f` 只有实施者的红灯，没有评审 |
| 终审 | 独立终审第一轮 | 直接提交在 `backend/evolution` | 第一轮 `3708665`，不通过（21 条）；第二轮 `e45ce6e`，不通过（FR-22 一条中级记录问题，另 11 条低级，FR-22–FR-33）；见 `FINAL_REVIEW.md`；第三轮（`7c8d07b`，以及之后对 `7c8d07b..73ba374`、`3f30c47`、`045ba15` 的独立检查）按通过规则通过，见 `FINAL_REVIEW.md` 第三轮 |
| FR-01 | 缓存播种跟随 Agent 放的链接（FR-01、FR-08，登记为 F-123） | `wp/fr-01` | 已合入（`0b7f774`）：每次评审都配独立红灯检查，三次独立评审都通过，第三次评审的正是合入的头部 `7b53d6c`；Linux 在 `7b53d6c` 上通过（`evidence/FR-01.md`）。第三次评审与它的红灯检查在终审第二轮之后从评审原始结果抄入（`evidence/FR-01.md`“Review round 3 and its red check”）；文档由集成者写入，终审第二轮检查后收窄，终审第三轮检查过、成立 |
| FR-02 | setup 在 `switch_to_pin` 与 `reset --hard pin` 之间运行，可借 skip-worktree 让准则跑的不是 pin 的测试文件（登记为 F-124；第三轮实验找到的另一通道登记为 F-132） | `wp/fr-02` | 已合入（`bedb5e6`）：每次评审都配独立红灯检查；独立评审前三次 fail（各找到同一类的新通道），第四次在合入的头部 `73b4616` 上有条件通过（六条小问题）。第四次评审与后两次红灯检查在终审第二轮之后从评审原始结果抄入（`evidence/FR-02.md`“Independent checks not recorded above”）；文档由集成者写入，终审第二轮检查后改正，终审第三轮检查过、成立（setup 后台进程一句补了“脱离进程组”，DOC3-2） |
| F-141 | 退出后仍能开始验证（`7c8d07b` 的门禁失败） | `wp/fr-quit` | 已合入（`9ba08f5`）：独立红灯（`d4d89c0` 上 3/3，两条通道各自失败）与独立评审（通过，五条小问题，处置与评审原始结果见 `evidence/F-141.md`）；文档由集成者在合并之后写入（`73ba374`），没有经文档整合分支 |
| F-143 | 手机页面设置变更与每 20 s 检查的竞争（F-143），同一端口上重启失败（F-144） | `wp/f143` · `../tower-frquit` | 已合入（`2c97d7e`）：独立红灯（`0f5f8e3` 上三个测试各 3/3 失败，令牌测试在 `f2d97bf` 上 3/3 失败；撤回 F-143、去掉重试、截止时刻从每次启动算起、把锁移到查询 Tailscale 之前，这些变异各自让对应的测试失败）；`2b28cdd` 的正确性评审与安全边界评审都通过（各六条低级，其中两对说的是同一件事），`e89a2f4` 修了 R1、R2、R3、R5、R6（F1、F2 与 R3、R1 相同），对它的增量检查通过（四条低级，`4249525` 修了一条，只经集成者自己检查）；评审余下的登记为 F-145、F-146；`cargo test -p tower-supervisor --no-fail-fast` 在 `4249525` 上 549 过、2 个在负载下失败、单跑 3/3 通过；文档 `wp/docs-6`；见 `evidence/F-143.md` |

## 与章程的偏离

- 前端字节中性（`CHARTER.md`：JS 预算已满，任何前端改动必须字节中性）：有两次前端改动不是字节中性，当时都没有记下决定。`0e1be92`（`wp/docs-1`，设置页 flaky 提示的措辞）界面 JS 从 163,665 字节变为 163,667 字节（+2）；`9296c35`（XWP 评审问题 1 的修复，Verify 表单改用已有的“未经机器验证”文字）+28 字节，到 163,704 字节。预算（163,840 字节）没有提高，门禁仍然通过。`9296c35` 之后 `apps/desktop/src` 没有再改，按它的提交说明，余量是 136 字节（本记录没有重新构建测量）。这一条是独立终审第一轮（FR-18）之后补记的。

## 接手时先看

- 集成分支上的未完成事项：FR-01/FR-08 与 FR-02 已合入（`0b7f774`、`bedb5e6`），合入后的 `perf_verify` 重测已做但机器太忙、只能排除约 25% 以上的变慢（`evidence/PERF.md` 末节）；时序敏感测试在集成树上各跑 5 次；FR-02 与 F-143 之后的 Linux 编译与重跑。完整门禁 `tools/pre-push.sh`（含 e2e）在 `ffe1f6f` 上整体一次通过（`evidence/gate-ffe1f6f/`）。终审各轮见 `FINAL_REVIEW.md`。登记表里 DEFERRED 与仍开放的发现按依赖顺序列在 `ROADMAP.md` 的“后续”。
- 合并时的冲突处理写在各合并提交的说明里（`git log --merges 36e00fe..`）。ADR-252（哈希证据存储）已在 `32901b9` 写入。
- 状态 `VERIFIED` 只给同时具备在基线上独立复核的红灯、通过的审查（或最后一次复审通过）、已合入的文档整合与已合入的修复的发现；缺一项记 `IMPLEMENTED`，并在 `FINDINGS.md` 的处置里写明缺哪一项；怎样算评审通过、剩余何时算部分修好，按 `FINDINGS.md`“处置”一节的两条规则。
