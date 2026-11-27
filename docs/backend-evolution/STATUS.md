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
| Phase 5 实施，第一批 | 五个工作包都已合入 `backend/evolution`；跨工作包测试、文档与完整门禁 IN_PROGRESS |
| Phase 5 实施，第二批 | PENDING（从第一批集成后的头部分出） |

## 工作包

每个工作包走同一条流水线：实现（先写在基线上失败的测试）→ 独立审查 → 修正 → 在基线上独立复核红灯。各包的红灯输出、审查意见与处理、限制和给集成者的文字都在 `evidence/WPn.md`。

| WP | 内容 | 分支 / worktree | 状态 |
|---|---|---|---|
| WP1 | Tower 的 git 不信任 Agent 可写状态（F-001–F-006、F-079、F-097、F-098） | `wp/1-git` · `../tower-wp1` | 已合入（`35a5691`）；审查第 6–8 条与 index/reflog 链接写入转入 WP7 |
| WP2 | 沙箱边界（F-007–F-009、F-090、F-095、F-096） | `wp/2-sandbox` · `../tower-wp2` | 已合入；第二轮修了截图浏览器读 /dev（F-090），复审通过 |
| WP3 | 证据围栏（F-010–F-015、F-099） | `wp/3-evidence` · `../tower-wp3` | 已合入（`56ccaf0`） |
| WP4 | 验证器绕过与对抗计量（F-016–F-027） | `wp/4-verifier` · `../tower-wp4` | 已合入；第二轮复审判不通过（两处 F-020 倒退），第 2b 轮已修，再由独立审查复核 |
| WP5 | 简报、会话、恢复（F-028–F-030） | `wp/5-brief` · `../tower-wp5` | 已合入（`01604a1`） |
| WP6a | ACP 桥与预算（F-033、F-035、F-039） | 待建 | PENDING |
| WP6b | 存储与基础设施（F-031、F-036–F-038） | 待建 | PENDING |
| WP7 | Tower 的 git 只写仓库之内（F-085–F-089，ADR-244） | 待建 | PENDING |
| WP8 | 验证器余项（F-066、F-091、F-092） | 待建 | PENDING |
| WP9 | 运行生命周期（F-032、F-034、F-055、F-093、F-094） | 待建 | PENDING |

## 接手时先看

- 集成分支上的未完成事项：跨工作包测试（WP5 结束 pin 与 WP3 的证据范围；WP2 的 packed-refs 替换引用与 WP1 的 no-replace；WP4 的 not-run 判定经 WP3 的投影不算已验证；WP1 的 held-out 排除与 WP4 的 canary 标记）、文档整合、`tools/pre-push.sh`。
- 状态 `VERIFIED` 只给同时具备在基线上独立复核的红灯、通过的审查、已更新的文档与提交记录的发现。
