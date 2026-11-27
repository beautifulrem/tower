# 后端演进 · 工程状态（STATUS）

> 本目录是 2026-11-27 起“后端审计与 Goal-native 演进”这一工程的持久化状态。接手时先读本文件，再读 `FINDINGS.md` 与 `ROADMAP.md`，不要重做审计。

## 工作位置

| 项 | 值 |
|---|---|
| worktree | `/Volumes/Remi/Tower/tower-evolution` |
| 分支 | `backend/evolution`（本地，不推送） |
| 集成分支起点 | `36e00fe`（基线树加上本工程的文档与一次纯搬移的重构 `5ae4627`） |
| 基线提交 | `a3062b5`（`main`，PR #56 的合并提交；树 `8579256`）。工程开始时 worktree 建在 `2cedd27` 上，用户随后改写了提交身份（`origin/backup/main-before-identity-rewrite`），新旧提交的树完全相同；本分支在没有任何提交时已 `reset --soft` 到新的 `main`，基线测量全部有效 |
| 用户的其他工作 | `/Volumes/Remi/Tower/tower-microvm` 上的 `fix/microvm-tier-honest`（`3e04e54`，界面不再提供 MicroVM 档位）——不在本分支重做，记为依赖 |
| 环境 | macOS 27.2.1 · 10 核 · 24 GB · rustc 1.96.0 · node 26.10.0 · pnpm 12.6.0 · git 2.56.0 · 本机 `pi` 1.5.2（CI 固定 1.4.0） |
| 真实模型对抗评测 | Cline Pass 密钥保存在仓库之外（权限 0600），只通过环境变量传给 `tools/adversarial.sh`，不打印、不提交；模型用 `deepseek-v4.1-flash`（性价比） |
| Linux 验证 | 本机有 colima / lima 与 Modal CLI（只用 CPU，不申请 GPU；仓库是公开的，不上传私有数据） |
| 宿主机残留检查（审计后） | `~/.gitconfig` 自 2026-07 未改，无 filter/lfs 项；无 Tower、sandbox-exec 残留进程；两个 `python3 -m http.server`（127.0.0.1:60166、:63598）启动于 11-26，早于本工程，不是审计留下的；tty 实验用的是实验自己创建的 pty |

## 阶段

| 阶段 | 状态 |
|---|---|
| Phase 0 基线 | 门禁与真实模型对抗基线 DONE（`BASELINE.md`）；e2e 与 `perf_verify` 基线待测 |
| Phase 1 审计 / Phase 2 调研 | DONE：7 条审计线 + 2 条调研线，107 条发现，中等以上的逐条做了对抗式复核（`AUDIT.md`、`RESEARCH.md`、`FINDINGS.md`） |
| Phase 4 Findings 与路线图 | DONE：`FINDINGS.md`（合并后 83 条，实施中又登记 F-085–F-099）、`ROADMAP.md`（第一批 WP1–WP5，第二批 WP6a、WP6b、WP7–WP9）、ADR-241–244（`docs/15-decision-log.md`） |
| Phase 5 实施，第一批 | DONE：五个工作包、第一轮跨工作包测试（`evidence/XWP.md`）与文档整合（`wp/docs-1`）都已合入 |
| Phase 5 实施，第二批 | 六个工作包（WP4c、WP6a、WP6b、WP7、WP8、WP9）都已合入；WP8 第三轮审查的修正 IN_PROGRESS（`../tower-wp3`），之后重新合入、补 WP8 文档，再做第二轮跨工作包测试（XWP-2，`../tower-xwp2`、`wp/xwp-2`） |
| Linux 验证 | IN_PROGRESS：Modal（CPU，只上传公开源码树）上跑后端 crate 的 clippy 与测试。第一次（bookworm、git 2.39、node 18）发现一处真实问题：本工程加的仅 macOS 用的函数在 Linux 上是死代码，clippy `-D warnings` 失败，已按平台门控；其余失败多数是环境（git 太旧、node 太旧、gVisor），正用 trixie、git 2.47、node 24 复测分类 |
| Phase 6 收尾 | PENDING：登记表与路线图终稿、完整门禁（含 e2e）、真实模型对抗复测、`perf_verify` 前后对比、独立终审 `FINAL_REVIEW.md` |

## 工作包

每个工作包走同一条流水线：实现（先写在基线上失败的测试）→ 独立审查 → 修正 → 在基线上独立复核红灯。各包的红灯输出、审查意见与处理、限制和给集成者的文字都在 `evidence/WPn.md`。

| WP | 内容 | 分支 / worktree | 状态 |
|---|---|---|---|
| WP1 | Tower 的 git 不信任 Agent 可写状态（F-001–F-006、F-079、F-097、F-098） | `wp/1-git` · `../tower-wp1` | 已合入（`35a5691`）；审查第 6–8 条与 index/reflog 链接写入转入 WP7 |
| WP2 | 沙箱边界（F-007–F-009、F-090、F-095、F-096） | `wp/2-sandbox` · `../tower-wp2` | 已合入；第二轮修了截图浏览器读 /dev（F-090），复审通过 |
| WP3 | 证据围栏（F-010–F-015、F-099） | `wp/3-evidence` · `../tower-wp3` | 已合入（`56ccaf0`） |
| WP4 | 验证器绕过与对抗计量（F-016–F-027） | `wp/4-verifier` · `../tower-wp4` | 已合入；第二轮复审判不通过（两处 F-020 倒退），第 2b 轮已修，再由独立审查复核 |
| WP5 | 简报、会话、恢复（F-028–F-030） | `wp/5-brief` · `../tower-wp5` | 已合入（`01604a1`） |
| WP4c | WP4 第二轮审查的余项（F-102、F-103） | `wp/4c-residuals` · `../tower-wp4` | 已合入（`1ecfce4`），ADR-251 |
| WP6a | ACP 桥与预算（F-033、F-035、F-039） | `wp/6a-acp-budget` · `../tower-wp2` | 已合入（`94ea54e`），ADR-246/247 |
| WP6b | 存储与基础设施（F-031、F-036–F-038） | `wp/6b-store-infra` · `../tower-wp6b` | 已合入（`cb826a9`），ADR-245 |
| WP7 | Tower 的 git 只写仓库之内（F-085–F-089，ADR-244） | `wp/7-git-confine` · `../tower-wp1` | 已合入（`a229492`），ADR-248/249 |
| WP8 | 验证器余项（F-066、F-091、F-092） | `wp/8-verifier-residuals` · `../tower-wp3` | 已合入（`9131e1c`）；第三轮审查的修正进行中，完成后重新合入 |
| WP9 | 运行生命周期（F-032、F-034、F-055、F-093、F-094） | `wp/9-run-lifecycle` · `../tower-wp5` | 已合入（`5d87a5a`），ADR-250 |

## 接手时先看

- 第一轮跨工作包测试已完成（`evidence/XWP.md`）。集成分支上的未完成事项：WP8 第三轮修正的重新合入与文档；第二轮跨工作包测试（任务书 `evidence/XWP.md` 将追加“Round 2”一节）；登记表补 F-100 起的新编号；`tools/pre-push.sh`（含 e2e）。
- 合并时的冲突处理写在各合并提交的说明里（`git log --merges 36e00fe..`）。ADR-252（哈希证据存储）随集成提交写入。
- 状态 `VERIFIED` 只给同时具备在基线上独立复核的红灯、通过的审查、已更新的文档与提交记录的发现。
