# Linux 验证（后端 crate）

Tower 只支持 macOS（CI 只跑 `macos-latest`）。README 写明：只有 macOS Seatbelt 真正把目标关进沙箱；Linux 后端（bubblewrap、Landlock、cgroups v2）写了、有单元测试，但没有运行用它；在 Linux 上 Agent 的命令只受路径围栏。本节回答两个问题：本工程的改动在 Linux 上能不能编译、过不过 clippy；Linux 上失败的测试里，哪些是本工程带来的，哪些是平台本来如此。

## 环境

- Modal 容器，只用 CPU（8 核、16 GB），gVisor 内核（`4.19.0-gvisor`，没有 `/sys/kernel/security/lsm`，即没有 Landlock）。只上传仓库里被跟踪的公开源码树，没有私有数据。
- 第一次：Debian bookworm、git 2.39、node 18、root 运行。
- 之后：Debian trixie（`python:3.12-slim-trixie`）、git 2.47.3、node 24.22.3（与 CI 的 `setup-node` 同一主版本，从 nodejs.org 官方 tarball 安装并校验 SHA256）、Pi 1.4.0（CI 固定的版本）、bubblewrap 0.12.0、`/bin/sh` 是 dash、rustc 1.96.0。
- 跑的是后端 crate：`tower-core tower-ast tower-store tower-pi tower-git tower-verify tower-supervisor`（不含 Tauri 外壳，它要 webkit2gtk）。命令：`cargo clippy $CRATES --all-targets -- -D warnings`，然后 `cargo test $CRATES --no-fail-fast`。
- 本机 colima 虚拟机没有网络（DNS 不通，代理只监听宿主 127.0.0.1）；没有为它开放宿主代理，改用 Modal。

## clippy

| 树 | 结果 |
|---|---|
| 基线 `36e00fe` | 失败：`procs.rs:271` 未用的 `use super::*`，`sandbox/tests.rs` 未用的 `sandboxed`（两处都是只在 macOS 跑的测试的辅助） |
| 集成头 `32901b9` | 失败：除上面两处，还有本工程 WP7 的 `confine.rs` 里 `profile`、`quoted`（只在 `Git::confined` 的 macOS 分支里调用）与 `tests/write_confinement.rs`、`sandbox/tests/boundary.rs` 的 macOS 专用辅助 |
| `c8040e9` 起 | 通过 |

修法（`c8040e9`）：这些函数与测试辅助只在 macOS 上编译（`#[cfg(target_os = "macos")]`；`procs.rs` 的测试模块整体 `#[cfg(all(test, target_os = "macos"))]`，它的测试本来都只在 macOS 上跑）。没有任何测试因此少跑：被门控的都是只在 macOS 上才有调用者的代码。

## 测试

失败数（trixie、node 24）：

| 树 / 用户 | 失败 |
|---|---|
| 基线 `36e00fe`，root | 8 |
| 集成头 `c8040e9`，root | 10（多出的两个见下） |
| `292019c`，非 root | 5 |
| `b2d28f4`（含 `88ad2d7`），非 root | 4（全套重跑；clippy 通过） |

逐条归类：

| 测试 | 基线也失败 | 原因 | 归类 |
|---|---|---|---|
| `verify::tests::criteria_are_decided_by_every_command_of_a_pipe` | 不存在（本工程 F-021 新加） | 测试假定 `/bin/sh` 有 pipefail、dash 没有；Debian 的 `/bin/sh` 就是 dash，而 trixie 的 dash 0.5.13 有 pipefail。验证器本身的行为是对的 | 测试的假定，已修（`292019c`：问每个 shell 自己有没有 pipefail；macOS 上 `/bin/sh` 必须有，macOS 的 dash 仍按没有来查） |
| `a_slot_freed_by_a_retry_that_did_not_start_goes_to_the_next_goal`、`a_workspace_left_half_prepared_is_finished_on_retry` | 是 | 用 `chmod 000` 让准备失败；root 不受文件权限限制 | 环境（root）；非 root 时通过 |
| `caches::tests::seeds_only_the_ecosystems_in_use` | 是 | **真实缺陷（Linux）**：`cp --reflink=always` 在没有 reflink 的文件系统（ext4、overlay）上中途失败，留下目标目录；回退的 `cp -a` 于是拷进这个目录，npm 缓存落在 `npm/.npm/...`，Agent 拿到的是空缓存（只影响速度，不影响安全或判定） | 已修（`88ad2d7`：克隆失败后先删掉那份残缺的拷贝；目标在克隆前不存在，所以删的只会是它）。修后在 Debian 上通过 |
| `held_out_proofs_come_back_from_inside_the_sandbox` | 是 | 断言 Seatbelt 配置文件 `verify*.sb` 存在 | 平台：只有 macOS 有 Seatbelt |
| `diagnostics_leave_secrets_out` | 是 | 打包诊断用 `/usr/bin/ditto` | 平台：macOS 工具 |
| `a_goal_runs_through_the_real_pi`（"writes outside are refused"） | 是 | Linux 上没有写沙箱，只有路径围栏 | 平台：README 已写明 |
| `verification_leaves_nothing_running` | 是 | 没有 OS 沙箱时按打开的文件找遗留进程，用的是 `/usr/sbin/lsof`；Debian 上 lsof 在 `/usr/bin`（slim 镜像里也没装），于是什么都不停，`setsid` 出去的进程活过验证（路径已证：镜像里根本没有 lsof，没有单独做“装上 lsof 再跑”的实验） | 平台缺口，登记为发现，DEFERRED：Linux 不是受支持的运行平台；要做应改读 `/proc/*/cwd` 与 `/proc/*/fd`，不依赖 lsof |

结论：本工程在 Linux 上没有引入新的测试失败；它让 Linux 上的 clippy 从失败变为通过，并修了一个 Linux 上的缓存问题。剩下 4 个失败都是 macOS 专用的能力（Seatbelt、`ditto`、写沙箱）或已登记的 Linux 缺口，在基线上同样失败。

WP8 第三轮的 canary 规则依赖 node 的 `beforeExit` 时机（本机只有 node 26）。在同一 Linux 环境、node 24.22.3、非 root 下，`wp/8-verifier-residuals` 的 `b5300bf`：`canary::` 单元测试 10 通过；`esm_guard` 4 通过；`evidence` 77 通过、1 失败（`held_out_proofs_come_back_from_inside_the_sandbox`，即上表的 Seatbelt 项）。第三轮新加的流程测试都在 `evidence` 里，都通过。

第四轮（撤回第三轮对“按测试名取键的钩子”的放行，`380f3cb`）之后在同一环境再跑：`canary::` 10 通过；`esm_guard` 4 通过；`evidence` 77 通过、1 失败（仍是 Seatbelt 项）。第四轮加的三个“按键钩子作弊仍被拦下”的流程（`a_reset_exit_after_a_hook_keyed_files_canaries_is_not_a_pass`、`a_muted_hook_keyed_file_whose_status_is_reset_is_not_a_pass`、`a_reset_exit_after_an_idle_wait_in_a_hook_keyed_file_is_not_a_pass`）在 node 24 上也通过，所以 SECURITY.md 列出的这几条在 CI 的 node 主版本上成立（CI 在 macOS 上跑；这里是 Linux）。

## 复现

脚本在临时目录（`linux_check.py`、`linux_check_nonroot.py`），要点：

```sh
git ls-files -z | rsync -a --from0 --files-from=- ./ linux-src/   # 只传被跟踪的文件
modal run linux_check_nonroot.py                                   # trixie + node 24 + Pi 1.4.0，用户 tower（uid 1000）
```
