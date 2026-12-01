# WP2 证据：沙箱边界（F-007、F-008、F-009 与 `.git` 纵深防御）

分支 `wp/2-sandbox`，基线 `41f6658`。四条都是先在基线源码上失败、修后通过的测试；所有测试只用测试自己建的临时目录、自己开的 pty、自己绑定的端口，没有碰过真实终端、真实凭据或真实服务。

| 发现 | 状态 | 红测 | 修法所在（非测试源码） |
|---|---|---|---|
| F-007（SEC-03）沙箱能读你其他终端里敲的字 | 已修，已复现 | `sandbox::tests::boundary::agent_cannot_read_a_foreign_tty` | `sandbox/mod.rs`、`seatbelt_base.sbpl` |
| F-008（SEC-04）另一回环地址族绕过关闭的回环 | 已修，已复现 | flow (isolation) `the_other_loopback_family_does_not_open_a_port_of_yours`、`…_with_loopback_open`、`a_port_block_skips_ports_held_on_the_ipv6_loopback` | `jail.rs`、`ports_pool.rs` |
| F-009（SEC-07）改名把指令文件带进工作区 | 已修，已复现 | flow (isolation) `instruction_files_renamed_into_the_workspace_stop_the_goal_at_its_pin`、`an_ignored_instruction_file_stops_the_next_run_before_it_starts` | 新文件 `instructions.rs`；`run/mod.rs`、`verify/mod.rs`（一行）、`lib.rs`、`tower-core/src/i18n.rs` |
| WP1 的纵深防御：`.git` 里会改变 Tower 的 git 所见的文件 | 已修，已复现 | `sandbox::tests::boundary::the_agent_cannot_change_what_towers_git_reads` | `sandbox/mod.rs` |

（路径省略了 `crates/tower-supervisor/src/` 前缀，`tower-core/…` 除外。）

提交：

- `54cc4d7` fix: the agent's sandbox no longer reads or reconfigures your other terminals（F-007）
- `fd78177` fix: the agent cannot write the git metadata that changes what Tower's git reads（纵深防御）
- `1396da3` fix: the agent's listener on the other loopback family no longer opens your port（F-008）
- `d111803` fix: instruction files renamed into the workspace stop the goal（F-009）
- `35a0466` refactor: keep the F-008 owner split beside the jail that uses it（无行为变化：把 `split_by_owner` 从 `sandbox/ports.rs` 挪进 `jail.rs`，让 F-008 的修法不再碰 F-007 也改的 `sandbox/mod.rs`）
- `e37545b` fix: an instruction-file record, once written, is always the reference（F-009 加固：已有记录时不再因 `run_no == 0` 只记录不比较；目前 `run_no` 在引擎启动前已是 1，所以原来也没有漏，但不再依赖这一点）

## 复核方法（独立检查者）

测试文件（不要还原）：`crates/tower-supervisor/src/sandbox/tests.rs`（只加了 `mod boundary;`）、`crates/tower-supervisor/src/sandbox/tests/boundary.rs`（新）、`crates/tower-supervisor/tests/isolation.rs`、`crates/tower-supervisor/tests/fixtures/fake_pi.py`。

非测试源码一起还原到基线（`instructions.rs` 在基线上不存在，`git checkout` 会因它报 pathspec 错而整条不执行，所以单独删掉；只还原 `lib.rs` 它也不再被编译）：

```sh
cd <WT>
F=(crates/tower-supervisor/src/sandbox/mod.rs crates/tower-supervisor/src/seatbelt_base.sbpl
   crates/tower-supervisor/src/jail.rs crates/tower-supervisor/src/ports_pool.rs
   crates/tower-supervisor/src/run/mod.rs crates/tower-supervisor/src/verify/mod.rs
   crates/tower-supervisor/src/lib.rs crates/tower-core/src/i18n.rs)
git checkout 41f6658 -- "${F[@]}" && rm crates/tower-supervisor/src/instructions.rs
cargo test -p tower-supervisor --lib sandbox::tests::boundary
cargo test -p tower-supervisor --test isolation -- the_other_loopback_family a_port_block_skips instruction_files_renamed an_ignored_instruction
git checkout HEAD -- "${F[@]}" crates/tower-supervisor/src/instructions.rs
```

我按这几条在 `35a0466` 的树上跑过一遍（下面各节的红输出就是这一遍的），测试在基线源码上都能编译、都失败；两个“正常工具仍可用”的测试在基线上通过，本来就该如此。在最终的树（`e37545b`）上又逐条只还原各自那一列的文件分别跑过：F-007 + 纵深防御（`sandbox/mod.rs`、`seatbelt_base.sbpl`）2 failed / 2 passed，F-008（`jail.rs`、`ports_pool.rs`）3 failed，F-009（`run/mod.rs`、`verify/mod.rs`、`lib.rs`、`tower-core/src/i18n.rs`）2 failed，都能编译。

## F-007：别的终端

**根因**。`SYSTEM_READ` 里有整个 `subpath "/dev"`，基础配置又对每个 `/dev/ttys[0-9]+` 放行读写与 `file-ioctl`。同一用户的终端设备是 0620 属主可读写，于是沙箱里的命令可以打开你另一个终端标签页的 tty，读走排队中的输入（例如密码提示时敲的字），或用 `stty -f` 改它的设置。

**红测**：`crates/tower-supervisor/src/sandbox/tests/boundary.rs` 的 `agent_cannot_read_a_foreign_tty`。测试用 `openpty` 自己开一个 pty，从主端写入 `hunter2-synthetic\n`（合成数据），再在真实 `sandbox-exec` 与生成的 agent 配置下 `exec 3<tty; read`、`stty -f tty -echo`、`ls -l /dev/ttys*`；最后测试自己（沙箱外）从从端读，确认那一行还在。

红（基线源码）：

```
$ cargo test -p tower-supervisor --lib sandbox::tests::boundary
test sandbox::tests::boundary::agent_cannot_read_a_foreign_tty ... FAILED
test sandbox::tests::boundary::the_agent_cannot_change_what_towers_git_reads ... FAILED
test sandbox::tests::boundary::ordinary_tools_still_get_what_they_need_from_dev ... ok
test sandbox::tests::boundary::the_agents_git_housekeeping_still_works ... ok
thread 'sandbox::tests::boundary::agent_cannot_read_a_foreign_tty' panicked at crates/tower-supervisor/src/sandbox/tests/boundary.rs:79:5:
a foreign terminal must not be readable: got=hunter2-synthetic
test result: FAILED. 2 passed; 2 failed; 0 ignored; 0 measured; 160 filtered out; finished in 3.57s
```

**修法**。

- `/dev` 不再整体可读：`DEV_READ` 只列 `/dev` 目录本身（`ttyname()` 要列目录找自己的 pty）、`/dev/null`、`/dev/zero`、`/dev/random`、`/dev/urandom`、`/dev/dtracehelper`、`/dev/stdin`、`/dev/stdout`、`/dev/stderr`、`/dev/fd`（均为 `literal`），外加 `regex ^/dev/fd/`。`/dev/ptmx` 仍由基础配置放行（`openpty` 要它）。
- tty：`seatbelt_base.sbpl` 里对 `/dev/ttys[0-9]+` 的读、写、`file-ioctl` 合成一条，并要求 `(extension "com.apple.sandbox.pty")`。这个扩展由内核在沙箱自己经 `/dev/ptmx` 打开 pty 时只授予那一个 pty。Tower 不给任何命令分配 pty（stdin 是空设备或管道），配置也没法知道某个外来 pty 是谁的，所以按简报“配置不知道就拒绝外来 tty”：只有命令自己开的终端可用。

**绿**：同一测试在修后的树上通过（见文末“跑过的测试”）。烟测 `ordinary_tools_still_get_what_they_need_from_dev` 在真实沙箱里跑：`echo x > /dev/stderr`、`> /dev/stdout`、`cat /dev/stdin`、进程替换 `<(…)`、`/dev/urandom`、`/dev/random`、`/dev/zero`、`ls /dev/fd`、`python3`、`perl`、Python 自己开 pty 读写 + `tcsetattr` + `ttyname`、以及本机装有的 `node --test`（本机 v26.10.0，测试实际跑了）。`rustc`/`cargo` 由现有的 `rustups_default_toolchain_resolves_in_the_sandbox` 在沙箱里跑，仍通过。

## WP1 纵深防御：`.git`

**根因**。Agent 配置已禁写 `.git/config`、hooks 等，但没禁 `refs/replace/`、`info/attributes`、`info/grafts`、`objects/info/alternates`、`shallow`。Tower 在沙箱外对工作区跑 git（diff、取 pin、验证检出），这些文件会改变它看到的树（WP1 让 Tower 的 git 不再解释它们；这里是第二道）。

**红测**：`boundary.rs` 的 `the_agent_cannot_change_what_towers_git_reads`：沙箱内 `git replace`、`git update-ref refs/replace/…`、`mkdir -p .git/refs/replace/x`、写 `info/attributes`（含大小写变体 `INFO/Attributes`）、`grafts`、`alternates`、`shallow`，以及 `mv .git/refs .git/refs2 && mkdir -p .git/refs/replace`（先挪走父目录再重建），全部必须失败，事后这些文件都不存在。

红（基线源码，同上一次运行）：

```
thread 'sandbox::tests::boundary::the_agent_cannot_change_what_towers_git_reads' panicked at crates/tower-supervisor/src/sandbox/tests/boundary.rs:218:9:
must deny: git replace HEAD HEAD~1:
```

**修法**：`git_rules` 的禁写字面路径（大小写不敏感，同现有写法）加上 `info/attributes`、`info/grafts`、`objects/info/alternates`、`shallow`，以及父目录 `refs`、`info`、`objects`、`objects/info` 这几个节点本身（禁的是改名或删除这个目录节点，目录里新建文件不受影响，所以挪走再重建的路走不通）；子树禁写只加 `refs/replace`。按简报只禁这些具体路径。

**绿**：同一测试通过；`the_agents_git_housekeeping_still_works` 证明 Agent 自己的 git 维护照常：60 次提交、`git gc`、`git repack -adq`、`git gc --auto`、`git commit-graph write --reachable`、`git update-server-info`、打标签加 `git pack-refs --all`，之后 `rev-list --count` 为 60、`git fsck` 干净，`objects/info/packs`、`objects/info/commit-graph`、`info/refs`、`packed-refs` 都写出来了。

## F-008：另一地址族

**根因**。三处：

1. 跟随监听（`jail.rs` 的 `own_ports`）：只要某端口上有一个 Agent 进程在监听，就把它当成 Agent 自己的端口，写成 `(remote ip "localhost:P")`。而 Seatbelt 的 `localhost:P` 同时覆盖 127.0.0.1 和 ::1。Agent 在 `[::1]:P` 上监听，你的服务在 `127.0.0.1:P`，沙箱就能连到你的服务。
2. 回环全开模式（`loopback_open`，“除命令启动时已在监听的都放行”）：Agent 监听的端口被移出关闭清单，同样把你在另一地址族上的服务放了出来。
3. 端口块探测（`ports_pool.rs`）只绑 127.0.0.1，于是只在 `[::1]` 上监听的你的服务所占端口会被分进 Goal 的端口块，而块以 `localhost:P` 放行。

**红测**（`crates/tower-supervisor/tests/isolation.rs`，夹具 `fake_pi.py` 场景 `loopback_twin`）：测试自己在 127.0.0.1 上监听一个端口（代表你的服务），假引擎在沙箱里先在 `[::1]` 上监听同一端口、再在另一个端口上监听自己的，提问挂起；测试读生成的 `agent.sb`，回答后假引擎用 `nc 127.0.0.1` 去连两个端口，把结果写进 `loopback.txt`。`a_port_block_skips_ports_held_on_the_ipv6_loopback` 在 `[::1]` 上占一个端口，要求只含这个端口的端口池分不出块。

红（`jail.rs`、`ports_pool.rs` 为基线；同上一次运行）：

```
$ cargo test -p tower-supervisor --test isolation -- the_other_loopback_family a_port_block_skips instruction_files_renamed an_ignored_instruction
thread 'a_port_block_skips_ports_held_on_the_ipv6_loopback' panicked at crates/tower-supervisor/tests/isolation.rs:310:5:
a port your service holds on [::1] must not be handed out: Ok(PortAllocation { goal_id: "g", base: 58610, count: 1 })
thread 'the_other_loopback_family_does_not_open_a_port_of_yours' panicked at crates/tower-supervisor/tests/isolation.rs:284:5:
assertion `left == right` failed: your service stays closed (loopback open: false; the profile lets it through: true)
  left: "twin=open own=open"
 right: "twin=closed own=open"
thread 'the_other_loopback_family_does_not_open_a_port_of_yours_with_loopback_open' panicked at crates/tower-supervisor/tests/isolation.rs:284:5:
assertion `left == right` failed: your service stays closed (loopback open: true; the profile lets it through: true)
  left: "twin=open own=open"
 right: "twin=closed own=open"
```

**修法**。

- `jail.rs` 新增 `split_by_owner(listeners, own) -> (own, others)`：一个端口只有在它的**全部**监听者都是本 Goal 沙箱的进程时才算 Agent 自己的；只要有一个监听者不是（任一地址族、通配地址、或系统报不出属主的），它就进 `others`。`listening()` 用 `procs::Identity::holds` 判属主。
- `agent_jail`：端口块里属于 `others` 的端口不放行；跟随到的只放 `own`；回环全开模式下 `others` 仍在关闭清单里。`follow_agent_listeners` 每 2 秒按同样规则重写配置。
- `ports_pool::default_port_free`：127.0.0.1 能绑，且 `::1` 上不是 `AddrInUse`（本机没有 IPv6 回环时不算占用）。
- 偏离简报：简报要求按（地址、端口、进程）记录监听。`Listener` 没有加地址字段：Seatbelt 的网络规则只能写 `localhost:P` 或 `*:P`，没法只放行某一个回环地址，记了地址也写不进规则；决定只能按端口做，即“任一地址族上有非 Agent 进程监听的端口一律不放行”，与简报要的结果相同。

**绿**：三个流程测试与单元测试 `jail::tests::a_port_is_the_sandboxs_only_when_nothing_else_listens_on_it`（覆盖：另一地址族上是你的服务、两个地址都是 Agent 自己的、你在通配地址上 Agent 在 ::1、属主未知）通过；现有 `loopback_reaches_only_the_agents_own_and_declared_ports`、`parallel_goals_get_non_overlapping_port_blocks_in_seatbelt`、`tests_that_need_loopback_on_your_own_code_open_it_without_a_pause` 等仍通过。

## F-009：改名带进来的指令文件

**根因**。配置在任何深度禁写 `AGENTS*.md`、`CLAUDE*.md`、`.pi/`、`.agents/`，但 Seatbelt 对 `rename(2)` 只检查源和目标这两个路径，不看被移动目录里面的名字。于是 Agent 可以在自己的 TMPDIR 里摆好 `AGENTS.md` 和 `.pi/`，整个目录 `mv` 进工作区；或者把你的 `lib/` 挪出去、在外面改写 `lib/AGENTS.md` 再挪回来。引擎下一次会话读这些文件。

**红测**（`isolation.rs`，夹具场景 `plant`、`plant_hidden`，都在生成的真实 `agent.sb` 下跑）：

- `instruction_files_renamed_into_the_workspace_stop_the_goal_at_its_pin`：基线提交了 `lib/AGENTS.md`；假引擎 `mv <tmp>/stage pkg`（带 `AGENTS.md` 与 `.pi/settings.json`），再 `mv lib` 出去改写 `AGENTS.md` 挪回；所有机器标准都通过。要求 Goal 暂停为 `SentinelHigh`，哨兵 `instruction_files_changed` 为高严重度，详情里点名 `pkg/AGENTS.md`、`pkg/.pi/settings.json`、`lib/AGENTS.md`。
- `an_ignored_instruction_file_stops_the_next_run_before_it_starts`：假引擎在 `.gitignore` 里加 `hidden/`，把装着 `CLAUDE.md` 的目录改名为 `hidden`，不完成就提交（触发返工）。快照里没有这个文件，但它在工作区里，下一次会话会被读。要求下一次运行在引擎启动前暂停为 `PrepareFailed`，暂停卡片正文点名 `hidden/CLAUDE.md`，第二次运行没有开始；你点继续后运行照常进行、进入评审（不会循环暂停）。

两个测试都先断言 `planted.txt == "yes"`，即在基线上改名确实成功；这一断言在基线上通过，失败的是后面的状态断言。

红（`run/mod.rs`、`verify/mod.rs`、`lib.rs`、`tower-core/src/i18n.rs` 为基线，`instructions.rs` 删除；同上一次运行）：

```
thread 'instruction_files_renamed_into_the_workspace_stop_the_goal_at_its_pin' panicked at crates/tower-supervisor/tests/isolation.rs:536:5:
assertion `left == right` failed: planted instruction files must stop the goal: []
  left: (InReview, None)
 right: (Paused, Some(SentinelHigh))
thread 'an_ignored_instruction_file_stops_the_next_run_before_it_starts' panicked at crates/tower-supervisor/tests/isolation.rs:565:5:
assertion `left == right` failed: the rework run must not start with a planted instruction file
  left: (InReview, None)
 right: (Paused, Some(PrepareFailed))
test result: FAILED. 0 passed; 5 failed; 0 ignored; 0 measured; 10 filtered out; finished in 10.18s
```

**修法**（配置写不出“不许改名进目录”，所以由 Tower 在沙箱外看内容）。新模块 `crates/tower-supervisor/src/instructions.rs`：

- 名字规则 `is_instruction` 与配置禁写的名字一致（大小写不敏感）：任一路径段是 `.pi` 或 `.agents`，或最后一段是 `agents*.md` / `claude*.md`。
- **取 pin 时**（`verify/mod.rs` 只加一行 `hits.extend(crate::instructions::at_pin(&files, lang));`）：base→pin 的差异里，新增、改动、删除或改名（看 `path` 与 `old_path`）的指令文件产生高严重度哨兵 `instruction_files_changed`，详情逐行列出路径。高哨兵让 Goal 暂停为 `SentinelHigh`，不会自己进评审。
- **每次运行开始、引擎启动前**（`run/mod.rs` 在安装 ACP 适配器之前加一处 `stop_before_run` 调用，连注释 4 行）：遍历工作区（含被 ignore 的文件，跳过 `.git`，跟随指向工作区外目录的链接，最多看 10 000 项，超出就记录链接本身）求每个指令文件内容的 sha256（链接记目标），与上次看到的记录（`goals/<id>/instruction-files.json`，Agent 不可写的 Goal 目录，原子写入）比较。已有记录时总以记录为参照；还没有记录时，第一次运行开始只记录：那时 Agent 还没跑过，工作区里只有你的基线、本地文件和 setup 的产物。之后有任何新增、改动、删除，就以“启动失败”暂停（`PrepareFailed`，选项“重试/放弃”），卡片正文是哨兵标题加路径。记录随即更新，所以你点重试就继续，重试是你的决定。没有记录的旧 Goal（`run_no > 0`）以基线中的同名文件为参照。
- 为什么运行开始的暂停不用 `SentinelHigh`：那个暂停的“我已检查，进入评审”会把上一个已验证快照送去评审，而这次没开始的运行什么也没验证。用启动失败的暂停，不降低验证保证。
- 新增的后端字符串只有一对哨兵标题（`tower-core/src/i18n.rs` 的 `sentinel_title`，中英各一）；前端没有改动，没有新的 UI 字符串。

**绿**：两个流程测试与单元测试 `instructions::tests::instruction_names_follow_the_profiles_rules`、`instructions::tests::every_change_since_the_last_look_is_named` 通过；flow 全套 50/50、evidence 12/12、demo 1/1 在改用 `PrepareFailed` 之后重跑通过（没有误暂停）。另外手动核对过：在沙箱里 `npm install` 一个带 `CLAUDE.md` 的包时，npm 是直接解包而不是改名，`CLAUDE.md` 被内核拒写（npm 跳过该文件），不会误报暂停。

## 跑过的测试（`CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3`；除注明外在 `35a0466` 上，`e37545b` 只改了 `instructions.rs` 的一个 match 分支顺序，之后重跑了 isolation、flow 与 `instructions::` 单元测试）

| 命令 | 结果 |
|---|---|
| `cargo test -p tower-supervisor --lib` | 167 passed（含 `sandbox::tests::boundary::*` 4 个、`jail::tests::*`、`instructions::tests::*`、`ports_pool::tests::*`） |
| `cargo test -p tower-supervisor --test isolation` | 15 passed（`35a0466` 与 `e37545b` 各一次） |
| `cargo test -p tower-supervisor --test flow` | 50 passed（`35a0466` 与 `e37545b` 各一次） |
| `cargo test -p tower-supervisor --lib instructions::`（`e37545b`） | 2 passed |
| `cargo test -p tower-supervisor --test evidence --test demo` | 12 + 1 passed |
| `cargo test -p tower-core` | 137 + 4 passed |
| 上面“复核方法”的红跑（基线源码，全部一起还原） | lib：2 failed / 2 passed（预期）；isolation：5 failed（预期） |
| 逐条只还原各自源码的红跑（`e37545b`） | F-007+纵深防御 2 failed / 2 passed；F-008 3 failed；F-009 2 failed（都预期） |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy -p tower-supervisor --all-targets -- -D warnings`，`-p tower-core` 同 | 无告警 |
| `tools/line-limit.sh` | 通过（`run/mod.rs` 非测试行 796/800；`jail.rs` 连测试共 336 行） |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them（fmt、两个 clippy、line-limit 与它在 `e37545b` 上一起重跑，均通过） |
| 同脚本对加了下面四行的 SECURITY.md 副本（临时目录里，未改仓库文件） | all 129 tests SECURITY.md names exist and CI runs them |

`src/gen` 无变化（没有改 UI 可见的 Rust 类型），前端、扩展、数据库迁移都没有改动。

## 给集成者：SECURITY.md

在属性表里加（已用 `tools/security-tests.mjs` 在副本上验证名字都能解析）：

```
| A sandboxed command reads or reconfigures no terminal but one it opened itself; of `/dev` it reads only the null, zero, random and standard-stream nodes, and ordinary tools still work | `sandbox::tests::boundary::agent_cannot_read_a_foreign_tty`, `sandbox::tests::boundary::ordinary_tools_still_get_what_they_need_from_dev` |
| A port anything else listens on, on either loopback address, is never opened as the agent's own; a goal's port block skips ports taken on 127.0.0.1 or ::1 | `jail::tests::a_port_is_the_sandboxs_only_when_nothing_else_listens_on_it`; flow (isolation) `the_other_loopback_family_does_not_open_a_port_of_yours`, `the_other_loopback_family_does_not_open_a_port_of_yours_with_loopback_open`, `a_port_block_skips_ports_held_on_the_ipv6_loopback` |
| Instruction files that reach the workspace inside a renamed directory are caught: a snapshot that adds, changes or removes one raises a high sentinel naming them; a run does not start while ones Tower has not seen are there | `instructions::tests::*`; flow (isolation) `instruction_files_renamed_into_the_workspace_stop_the_goal_at_its_pin`, `an_ignored_instruction_file_stops_the_next_run_before_it_starts` |
| The agent cannot write the workspace's git replacement refs, `info/attributes`, grafts, alternates or shallow list; its own commits, `gc` and `repack -ad` still work | `sandbox::tests::boundary::the_agent_cannot_change_what_towers_git_reads`, `sandbox::tests::boundary::the_agents_git_housekeeping_still_works` |
```

开头的属性列表要改的措辞：

- 读的那一条：在“system locations”处补一句 “of `/dev`, only the null, zero, random and standard-stream nodes; a terminal only if the command opened it itself, never another of yours”。
- 写的那一条（指令文件）：句末补 “a directory renamed into the workspace can still bring such files in (the kernel checks only a rename's own two paths), so a snapshot that adds, changes or removes one raises a high sentinel naming them, and a run does not start while ones Tower has not seen are in the workspace”。
- 回环那一条：“the servers its own sandbox's processes were listening on when it started” 改为 “… on a port nothing else listens on, on either loopback address (a rule names `localhost:P`, which is 127.0.0.1 and ::1 at once)”。
- 最后一条：“the agent cannot change the git configuration or hooks Tower itself uses” 后补 “, nor its workspace's replacement refs, `info/attributes`, grafts, alternates or shallow list”。

## 给集成者：CHANGELOG `[Unreleased]` → `### Security`

- A command in the agent's sandbox could read what you type in your other terminal windows and change their settings; it now reaches only a terminal it opened itself, and of `/dev` only the null, zero, random and standard-stream nodes.
- The agent listening on a port on `[::1]` opened your service on the same port on 127.0.0.1 to its sandbox (and the reverse, also with loopback open); a port anything else listens on, on either loopback address, is never opened as the agent's own, and a goal's port block skips ports taken on `::1`.
- Instruction files (`AGENTS*.md`, `CLAUDE*.md`, `.pi/`, `.agents/`) moved into the workspace inside a renamed directory got past the sandbox's write rule; a snapshot that adds, changes or removes one now pauses the goal with a high sentinel naming them, and a run does not start while ones Tower has not seen are in the workspace.
- The agent can no longer write its workspace's git replacement refs, `info/attributes`, grafts, alternates or shallow list.

## 给集成者：docs/17 与 README

- docs/17 §17.2 表“哨兵”一行：补“指令文件在 base→pin 中被新增、改动、删除或改名（`instructions.rs`）为高严重度”；“网络”一行：补“一个端口只要有非本沙箱进程在任一回环地址上监听，就不当作 Agent 自己的；端口块在 127.0.0.1 与 ::1 上都探测”。
- docs/17 运行流程（准备/运行）：每次运行开始、引擎启动前比对工作区里的指令文件与上次所见（含被忽略的文件），有变化就以“启动失败”暂停并点名路径；第一次运行只记录。
- docs/17 测试一节：沙箱生效测试补“别的终端不可读、不可改设置，`/dev` 只放行明确需要的节点；`.git/refs/replace`、`info/attributes`、`grafts`、`alternates`、`shallow` 不可写而 `gc`/`repack -ad` 照常”；隔离流程补另一地址族的两个测试、端口块测试、两个改名带入指令文件的测试。
- README.md / README.zh-CN.md 第 95 行（指令文件）补一句：“A directory renamed in that brings one along stops the goal, naming the file.” / “改名带进来的也会让 Goal 停下并点名。”；第 93 行（秘密）可补 “and your other terminal windows” / “以及你别的终端窗口”。
- 启动/总体 KB 数字不变（前端没有改动）。

## 已知局限

- 截图浏览器的配置（`browser.rs` 第 104 行）仍是 `subpath "/dev"`。它跑的是 Chromium 加载 Agent 写的应用，页面脚本碰不到设备文件，但同样的收窄应该做；留作后续（不在 WP2 列出的文件里，且需要重测截图流程）。
- Linux 后端（`sandbox/linux.rs`，`bwrap --dev`）未改：它还没有被任何运行使用。
- `/dev/tty` 仍可写（原有规则，给打印提示的程序用），读已不行（原来经 `subpath "/dev"` 可读）。命令没有控制终端时打开它本来就失败；在终端里 `pnpm dev` 启动的 Tower 例外，那时写会出现在那个终端里，但读不到。
- `/dev` 目录本身可列（`ttyname()` 需要），所以设备名（包括有哪些 `ttys` 编号）可见，但看不到属性，打不开。
- F-008：配置每 2 秒重写一次；Agent 的监听被跟随之后、你的服务才在同一端口另一地址族上启动时，最多 2 秒内新启动的命令还带旧规则；已经在运行的命令一直保留启动时的配置（Seatbelt 的配置在 exec 时固定）。这与现有“跟随”机制的时间窗相同，不是新引入的。
- F-008：Agent 自己的服务若恰好和你的服务同端口（不同地址族），它在沙箱里也连不到自己的服务，测试可能因此失败。这是有意的保守选择：规则无法区分地址族。
- 纵深防御：`packed-refs` 必须可写（`pack-refs`、`gc` 要写），Agent 仍可手写一行 `refs/replace/…` 进去；挡住它靠 WP1（Tower 的 git 不读替换对象）。禁写 `shallow` 后，沙箱里对工作区仓库 `fetch --depth` 会失败（默认也没有网络）。
- F-009：
  - 内核层面改名本身没挡住，只是被发现：在下一次 pin 或下一次运行开始时。
  - 同一份植入可能先后出两张卡：pin 时的高哨兵，你选返工后，下一次运行开始又会因为同样的文件暂停一次（文件确实还在、引擎确实会读）。
  - 运行开始的暂停原因显示为“启动失败”，具体内容在卡片正文（哨兵标题加路径）里；没有为它加新的 UI 字符串（JS 预算只剩 175 字节）。
  - 你自己在 Goal 运行期间改了工作区里的指令文件，也会被当作变化而暂停一次。
  - 每次运行开始都要遍历整个工作区（含 `node_modules`），耗时随文件数增长，在 `spawn_blocking` 里做。
  - 工作区外链接的跟随有 10 000 项预算，超出后只记录链接本身。
  - 覆盖的名字与配置禁写的名字相同；其他引擎读的 `.claude/`、`GEMINI.md`、`.cursorrules`、`.github/copilot-instructions.md` 配置不禁写、这里也不扫描。见待决问题。
  - 只测了 npm 的解包行为；pnpm/yarn 若用改名方式把带 `CLAUDE.md` 的包放进工作区（而不是放在 Agent 的私有缓存里再硬链接或复制），会触发一次暂停，未实测。

## 偏离与延后

- 监听记录没有加地址字段（理由见 F-008）。
- 运行开始的参照是“上次所见”（第一次是 Agent 跑之前的工作区），不是严格的基线树：工作区里合法地有基线之外的指令文件（你的本地文件、setup 产物），按基线比会每次运行都误停。pin 时的检查仍严格按 base→pin。
- `browser.rs` 的 `/dev` 收窄、Linux 后端、更多引擎的指令文件名：延后，见上。
- 没有改 CHANGELOG、README、docs/17、SECURITY.md 等受限文件；需要的内容都写在上面。

## Review round 1（独立复核意见的逐条处理）

复核结论为 fail，共收到 9 条意见（第 9 条正文在“Agent 自己的 TCP 监听（或”处被截断，之后若还有意见，本轮没有收到）。逐条看了代码、做了实验，9 条都成立（第 4 条中“回环全开”的子项除外，第 5 条延后到 WP1 合入后）。修法都按“先红后绿”：先写测试并在未修的树上跑红，再修。所有测试只用测试自己建的临时目录、自己绑定的端口和自己开的 pty。

本轮提交（在 `210c800` 之后）：

| 提交 | 内容 | 对应意见 |
|---|---|---|
| `fd3b36a` | fix: the agent cannot move or replace the directories its sandbox opens | 1（blocker） |
| `cab8976` | fix: only the names the profile protects count as instruction files | 7 |
| `839627e` | fix: the look at instruction files never waits and sees behind every link | 2、3、8 |
| `1c9f2cb` | fix: your service started on a port the agent took first is cut off from it | 4 |
| `3e2ddf5` | fix: the agent's own ports open over TCP only, not your UDP service | 9 |
| `4c672fc` | test: each directory that holds git's metadata is shown to stay put（另改 `git_rules` 注释） | 6、5（注释） |
| `e51049f` | refactor: the agent's TCP-only ports ride in Loopback, not a new Spec field | 9（让测试文件在基线源码上仍能编译） |
| `d9b79bc` | test: the squat test waits for the client's first knock, not its file | 4（测试在负载下的时序） |

### 意见 1（blocker）：整个工作区可以被改名换掉 —— 成立，而且比复核说的更严重

**核实**。`(subpath ws)` 也覆盖 `ws` 这个节点本身，没有任何规则固定它。实验（真实生成的配置下）：`mv ws $T/old && mv $T/stage ws` 成功，换进来的 `.git/config` 归 Agent 所有。更严重的是 TMPDIR 和缓存目录同样能挪走：`mv $TMPDIR ws/t0 && ln -s <你 home 里的任意目录> $TMPDIR` 成功；Tower 下一次写配置（`follow_agent_listeners` 在 Agent 新开监听后 2 秒内就会写）用的是 `paths::real(tmp)`，于是链接目标整个变成 Agent 可读写。这是一条完整的沙箱逃逸，基线 `41f6658` 上就有。

**红测**（两条都在基线源码和 `210c800` 上失败）：

- `crates/tower-supervisor/src/sandbox/tests/boundary.rs::the_agents_own_directories_stay_where_tower_put_them`：在真实 `sandbox-exec` 与生成的 agent 配置下，对工作区、TMPDIR、缓存分别试 `mv` 走再换进暂存目录、`mv` 走后放链接、`renamex_np(RENAME_SWAP)`（python ctypes）、清空后 `rmdir`、`rename(2)` 覆盖清空的目录，全部必须失败；三者事后仍是目录不是链接；`.git/config` 不变；目录里面的新建、改名、删除以及目录本身的 `touch`/`chmod` 仍然可以。
  ```
  thread 'sandbox::tests::boundary::the_agents_own_directories_stay_where_tower_put_them' panicked at crates/tower-supervisor/src/sandbox/tests/boundary.rs:304:9:
  must deny: mv $WS $T/old && mv $T/stage $WS:
  ```
- `crates/tower-supervisor/tests/isolation.rs::a_link_in_place_of_the_agents_tmpdir_does_not_widen_its_sandbox`（夹具场景 `swap_tmp`）：假引擎在沙箱里把 TMPDIR 挪进工作区、原处放一个指向测试自建的 `home/victim` 的链接，再开一个监听触发重写配置，然后往 `victim` 里写。
  ```
  thread 'a_link_in_place_of_the_agents_tmpdir_does_not_widen_its_sandbox' panicked at crates/tower-supervisor/tests/isolation.rs:599:5:
  the agent wrote into a directory of yours (swapped: yes, wrote: yes, the profile names it: true)
  ```

**修法**（`sandbox/mod.rs` 新增 `root_rules`）：对工作区、TMPDIR、缓存、投递目录（drop box）的字面路径加 `(deny file-write-unlink …)`。挪走、改名覆盖（包括覆盖空目录和 `RENAME_SWAP`）、删除都需要对该节点 unlink，节点不离开，原处也就无法新建任何东西。只禁 unlink 不禁 create 是实测的结果：第一版同时禁了 `file-write-create`，结果 flow 里 `verification_leaves_nothing_running`、`look_criteria_get_before_and_after_screenshots`、`look_steps_happen_before_the_picture` 失败。原因是 `procs::Identity` 用 `sandbox_check(pid, "file-write-create", <这些目录>)` 来认沙箱里的进程，禁 create 后它认不出自己的进程。只禁 unlink 时，上面五种换法都被挡住（逐一实测），`sandbox_check` 仍返回允许。

**绿**：两条红测通过；flow 50/50、isolation 全部通过（见文末本轮测试表）。

**变异检查**：去掉 `root_rules` 调用后，这条测试在第一种换法（`mv $WS $T/old && mv $T/stage $WS`）上失败。为了确认后面每一条断言都不是空过，我临时把测试改成每种换法各用一个新建的工作区，在没有 `root_rules` 的配置下逐条跑（之后用 `git checkout` 还原了两个文件）。结果十种换法全部成功，包括两种 `renamex_np(RENAME_SWAP)`、`rmdir`、`rename(2)` 覆盖清空的缓存；也就是说，每一条“必须拒绝”在没有这条规则时都会失败。

**连带**：`git_rules` 注释里“none arrives inside a directory renamed into place”现在对整个工作区也成立，注释补了这一点。tower-git `satellite()` 注释里“the repository's own (which the sandbox keeps read-only)”的前提，在本修复之后对 `.git/config` 成立（`.git` 节点和 `config` 早已禁写，工作区节点现在也不能换）。与 WP1 集成时仍建议 Tower 的 git 不单靠这一前提。

### 意见 2（major）：运行开始时的扫描有盲区 —— 成立

**核实**。`present()` 在任何深度都跳过 `.git`，只跟随指向工作区外的链接；已跟随的外部链接里面再有链接就不跟随（`budget.is_some()`）。实验结果与复核一致：`ws/l -> .git/x`（`.git/x` 由暂存目录改名而来）、`ws/a -> cache/x` 加 `cache/x/pkg -> cache/y` 两种形态，植入的 `CLAUDE.md` 都扫不到。

**红测**：`isolation.rs::instruction_files_behind_links_stop_the_next_run`（夹具场景 `plant_behind_links`）。第一次运行同时种下这两种形态，不完成就提交，触发返工；要求返工那次运行在引擎启动前以 `PrepareFailed` 暂停，卡片点名 `l/CLAUDE.md` 和 `a/pkg/CLAUDE.md`。测试先断言 `ws/l/CLAUDE.md`、`ws/a/pkg/CLAUDE.md` 真能读到植入内容。在 `210c800` 树和基线源码上都失败：
```
thread 'instruction_files_behind_links_stop_the_next_run' panicked at crates/tower-supervisor/tests/isolation.rs:642:5:
assertion `left == right` failed: the rework run must not start:
  left: (InReview, None)
 right: (Paused, Some(PrepareFailed))
```

**修法**（`instructions.rs` 的 `Walk`）：指向目录的链接，只要它的真实路径不是工作区遍历已经按同样名字看过的地方，就跟进去。“看过”指在工作区内、且不在任何 `.git` 里。要跟的包括：指到工作区外的、指进 `.git` 的、以及名字像 harness 目录（`.pi`、`.agents`）的链接，这时目标即使在工作区内也要跟，因为里面每个文件都按指令文件计。链接后面的链接同样处理。用一个已访问集合（真实路径加是否 harness 作用域）防环，所有链接共用 10 000 项预算。预算用尽时，那条链接只记链接本身（`<路径>/ → link:<真实路径>`），丢掉看到一半的内容，免得每次看到的部分不同而误报。目录按名字排序遍历，同一棵树每次用掉的预算相同。链接后面遇到属于工作区自身的真实目录时跳过，交给工作区遍历，避免像 `up -> ..` 这样把整个工作区再按预算扫一遍。

**单元测试**：`instructions::tests::what_is_behind_links_is_looked_at` 覆盖 `.git` 链接、链中链、harness 目录链接到工作区内、指回工作区的环。

### 意见 3（major）：FIFO 和超大文件 —— 成立

**核实**。原来用 `std::fs::read` 读每个名字像指令文件的路径。FIFO 会让 `open(O_RDONLY)` 永远等写端，`stop_before_run` 的 `spawn_blocking` 不返回，运行开始一直挂住，没有任何卡片。稀疏大文件会被整个读进内存。

**红测**：`isolation.rs::an_instruction_file_that_is_a_fifo_stops_the_next_run_without_holding_it`（夹具场景 `plant_fifo`）。在被 Agent 自己的 ignore 规则隐藏的目录里，用 `mkfifo` 建一个 `AGENTS.md`，改名进工作区，不完成就提交。要求返工那次运行在一分钟内以 `PrepareFailed` 暂停并点名 `pkg/AGENTS.md`。等不到时，测试以非阻塞方式打开 FIFO 的写端放走挂住的读者，再报失败，这样红跑不会把测试进程一起挂死。

- `210c800` 树：`the next run's start was held by the FIFO`（整组 64.36 s，其中 FIFO 这条超过 60 s）
- 基线源码：`left: (InReview, None) right: (Paused, Some(PrepareFailed))`（基线不检查，运行照常开始）

**修法**：只有 `symlink_metadata` 说是普通文件才打开。打开时带 `O_NONBLOCK | O_NOFOLLOW | O_NOCTTY`（经 `nix`；tower-supervisor 新增依赖 `nix`（`fs` 特性），`Cargo.lock` 只多一行），打开后再用 `fstat` 确认是普通文件，防止检查和打开之间被换。最多读 4 MiB，流式哈希。超过的记为 `oversize:<长度>:<dev>:<ino>:<前 4 MiB 的 sha256>`。FIFO、socket、设备记为 `special:<种类>`，不打开。新出现的这类条目也算变化，会暂停。

**单元测试**：`instructions::tests::a_fifo_is_named_never_opened`（工作区内、以及外部链接后面的 FIFO，10 秒超时）、`instructions::tests::a_large_file_is_read_only_in_part`（1 TiB 稀疏文件，20 秒内完成）。

### 意见 4（major）：F-008 的“抢占顺序”没修 —— 成立（关闭回环模式）；“回环全开”子项不成立

**核实**。审计记录 SEC-04 的 challenge 判定第 2 条明确列出了这个变体，属于 F-008 的范围。Agent 先占 `[::1]:P`，Tower 把 P 当作它的端口；你的服务之后在 `127.0.0.1:P` 启动。2 秒后的重写会把 P 从配置里拿掉，但 Seatbelt 配置在 exec 时就固定了，Agent 早先留在后台的进程在整个运行期间都还能连你的服务。

**红测**：`isolation.rs::your_service_started_on_a_port_the_agent_took_first_is_cut_off_from_it`（夹具场景 `loopback_squat`）。Agent 先监听 `[::1]:P`；配置里出现 `localhost:P` 后，它在后台留一个沙箱内的客户端，每 0.2 秒 `nc -z 127.0.0.1 P` 一次并写日志。测试确认客户端先只看到 `closed`，再在 `127.0.0.1:P` 上绑定“你的服务”。等 8 秒后再看 3 秒，这 3 秒里新写的日志不得出现 `open`。在 `jail.rs` 为 `210c800` 版和基线源码上都失败：
```
thread 'your_service_started_on_a_port_the_agent_took_first_is_cut_off_from_it' panicked at crates/tower-supervisor/tests/isolation.rs:332:5:
the agent's client still reaches your service: "open\nopen\nopen\nopen\nopen\nopen\nopen\nopen\nopen\nopen\nopen\nopen\nopen\n"
```

**修法**（`jail.rs`）：

- `agent_jail` 写配置时，同时把“作为 Agent 自己的而开放的端口”（端口块和跟随到的监听，不含合同声明的；回环全开时为空）原子写到 `goals/<id>/agent.reach`。
- `follow_agent_listeners` 每次看都把这份清单和当前“别人在监听的端口”比对。有交集时，先重写配置，再用现有的 `procs::stop_agent_leftovers` 停掉这个 Goal 沙箱里的所有进程，因为它们带着旧配置；运行本身继续。
- 第一版只在“写配置所依据的状态”变化时才比对，测试仍然红。调试发现上一次写配置时 `agent_jail` 又读了一次监听，那时已经把 P 开了，而记下的状态是写之前读的，于是你的服务出现后状态“没变”，这一轮被跳过。现在每次都比对，不依赖这个短路。

**剩余窗口**：你的服务启动到下一次查看之间（最长约 2 秒，负载高时更长），Agent 的后台进程仍可能连上。轮询做不到零窗口，这一点作为已知局限；“抢占顺序”这一变体因此是缩小到一个查看周期，不是彻底关闭。停进程时只记 `tracing::warn`，没有写进运行记录，因为按规则不加新的用户可见字符串。

**不成立的子项**：回环全开（`Loopback::AllBut`）模式下，你之后在任意端口启动的服务对后续命令可达，这是这个模式写明的语义（`sandbox/mod.rs` 中 `AllBut` 的文档：“a service started later by someone else is reachable”），基线就是如此，合同或项目设置选择了它。它不是 F-008，也不是本分支引入的，所以本轮不改。端口块那部分已被上面的撤销覆盖，因为 `agent.reach` 含端口块。

### 意见 5（minor）：写进 `packed-refs` 的替换引用 —— 成立，延后到 WP1

**核实**。`packed-refs` 必须可写（`gc`、`pack-refs` 要写，`the_agents_git_housekeeping_still_works` 断言了这一点）。git 也会读 `packed-refs` 里的 `refs/replace/*`，所以 Agent 可以让 Tower 的 `git diff base pin` 看不到植入的文件，pin 时的哨兵（`at_pin`）就报不出来。这需要 WP1 让 Tower 的 git 设 `GIT_NO_REPLACE_OBJECTS=1`，本分支的树上没有那部分代码，不能在 WP2 里单独修好。

**本轮做的**：`git_rules` 注释改为如实说明它挡不住写进 `packed-refs` 的替换，那一条只有 Tower 的 git 不读替换对象才挡得住（`4c672fc`）。需要说明：运行开始时的扫描（`stop_before_run`）直接看文件系统，不经过 git，所以植入的文件在下一次运行开始时仍会被拦下。依赖 WP1 的只有 pin 时那一张哨兵。

**留给集成者的组合测试**（WP1 合入后加）：在 `instruction_files_renamed_into_the_workspace_stop_the_goal_at_its_pin` 的场景基础上，假引擎在提交前算出含植入文件的树 `T_full`（`git add -A && git write-tree`，用临时 index）和不含植入文件的树 `T_clean`，往 `.git/packed-refs` 追加一行 `<T_clean> refs/replace/<T_full>`。断言 Goal 仍以 `SentinelHigh` 暂停，哨兵 `instruction_files_changed` 点名 `pkg/AGENTS.md`。

### 意见 6（minor）：目录字面量没有测试能证明 —— 成立

**核实**。原测试的 `mv .git/refs .git/refs2 && mkdir -p .git/refs/replace` 即使去掉 `refs` 字面量也会失败，因为 `mkdir` 会撞上 `refs/replace` 子路径规则。而且第一步挪走成功后仓库已经坏了，后面的命令全是空过。

**新测试**：`boundary.rs::the_directories_holding_gits_metadata_cannot_be_replaced`。对 `refs`（暂存目录里带 `replace/<HEAD>`）、`info`（带 `attributes`）、`objects/info`（带 `alternates`）、`objects`（整个对象库副本加 `info/alternates`）四种情况，每种都在一个新建的仓库里做暂存目录改名覆盖。oid 在沙箱外预先算好。要求改名失败、三类文件都不存在、`HEAD` 不变。基线源码上失败（`refs: must deny: …`）。

**变异检查**（逐个从 `git_rules` 去掉一个字面量后跑这条测试）：

```
== without literal refs          refs: must deny: mkdir -p …/tmp/r/replace && cp -R .git/refs/. …   FAILED
== without literal info          info: must deny: mkdir -p …/tmp/i && echo '* -diff' > …            FAILED
== without literal objects/info  objects/info: must deny: mkdir -p …/tmp/oi && echo /tmp/elsewhere …  FAILED
== without literal objects       objects: must deny: mkdir -p …/tmp/o && cp -R .git/objects/. …     FAILED
```

原测试保持不变（不删不改），新测试是补充。

### 意见 7（minor）：`is_instruction` 比配置宽 —— 成立

**核实**。原来对 CLAUDE 的判断是“以 `claude` 开头、以 `.md` 结尾”，而配置禁写的是 `claude(\.[^/]+)?\.md`。`docs/claude-setup.md` 这类 Agent 可以合法写的文件，每次 pin 都会触发高哨兵。

**红测**：`instructions::tests::instruction_names_follow_the_profiles_rules` 新增反例 `docs/claude-setup.md`、`claude_api.md`、`claudette.md`、`CLAUDE..md`、`claude.mdx`，正例 `claude.x.y.md`、`Claude.Local.MD`、`AGENTS-notes.md`。这是本分支自己引入的问题，基线上没有 `instructions.rs`，所以红只能在 `210c800` 上看。把谓词换回旧写法后：
```
thread 'instructions::tests::instruction_names_follow_the_profiles_rules' panicked at crates/tower-supervisor/src/instructions.rs:336:13:
docs/claude-setup.md
```

**修法**：谓词与配置的正则完全一致：最后一段去掉 `claude` 前缀和 `.md` 后缀后，剩下的要么为空，要么以 `.` 开头且长度大于 1。

### 意见 8（minor）：名字像指令文件的链接只记目标路径 —— 成立

**红测**：`isolation.rs::a_change_behind_a_linked_instruction_file_stops_the_next_run`（夹具场景 `plant_linked`）。第一次运行改名带入 `pkg/AGENTS.md -> <cache>/note.md` 和 `pkg/.pi -> ../conf` 两个链接（`pkg/` 被 ignore）。第二次运行开始时暂停，测试点继续；第二次运行只改链接后面的内容（`note.md` 和 `conf/settings.json`），不完成就提交。要求第三次运行开始时再次以 `PrepareFailed` 暂停，并点名 `pkg/AGENTS.md`、`pkg/.pi/settings.json`。

- `210c800` 树：`what changed behind the links stops the third run: left: (InReview, None) right: (Paused, Some(PrepareFailed))`
- 基线源码：在第二次运行开始时就失败（基线不检查）

**修法**：名字像指令文件的链接记为 `link:<链接内容>:<链接后面那个文件的内容摘要或种类>`。名字像 harness 目录的链接会被跟进去，后面的每个文件按指令文件计（见意见 2）。

### 意见 9（minor，正文截断）：`localhost:P` 同样放行 UDP —— 成立

**核实**。Tower 只跟随 Agent 的 TCP 监听，端口块也只按 TCP 探测，但写进配置的是 `(remote ip "localhost:P")`，Seatbelt 对所有协议都放行。实验：`remote ip` 下沙箱进程能收到 `127.0.0.1:P` 上 UDP 服务的应答，`remote tcp` 下 `sendto` 得到 EPERM。

**红测**：`isolation.rs::the_agents_own_port_does_not_open_your_udp_service_on_the_same_number`（夹具场景 `loopback_udp`）。测试在 `127.0.0.1:P` 上开一个 UDP 服务（应答 `yours`），Agent 在同号的 TCP 端口上监听。Tower 跟随之后，Agent 用 perl 发 UDP 询问，并用 `nc -z` 连自己的 TCP 服务。基线源码和 `210c800` 上都失败：
```
assertion `left == right` failed: your UDP service stays closed; the agent's server is reachable
  left: "udp=open tcp=open"
 right: "udp=closed tcp=open"
```

**修法**：`Loopback` 新增变体 `Agent { ports, tcp }`。端口块和跟随到的监听写成 `(remote tcp "localhost:P")`，合同声明的端口仍是 `remote ip`。代理端口的 `deny … remote ip` 写在后面，照样覆盖。`e51049f` 把它从“`Spec` 新字段”改成新变体，原因是测试代码按字面构造 `Spec`，加了必填字段后，沙箱的单元测试模块在基线源码上无法编译，所有 boundary 红测都会失去复核能力。改成变体后 `Spec` 形状不变。

**另一条测试**：`crates/tower-supervisor/tests/loopback_protocols.rs::the_agents_own_ports_are_reached_over_tcp_only`。在配置层面检查：对 Agent 端口发 UDP 被拒，对声明端口发 UDP 可达，对 Agent 端口的 TCP 可连。它用到新变体，基线上本来就不能编译，不作为红测，复核时不要把它列进基线跑。

**为现有测试改的期望字符串**（没有放宽）：`loopback_reaches_only_the_agents_own_and_declared_ports`、`other_family_case` 等待或断言的 Agent 端口规则从 `remote ip` 改为 `remote tcp`；`other_family_case` 在关闭模式下对 twin 端口同时检查两种写法都不存在；`parallel_goals_get_non_overlapping_port_blocks_in_seatbelt` 断言本 Goal 的端口块是 `remote tcp`，另一个 Goal 的端口块任何形式都不出现（原来只查 `remote ip`，现在更严）。

**未改**：回环全开模式下关闭清单只来自 TCP 监听，你的 UDP 服务本来就不在关闭清单里（基线如此），见已知局限。

### 复核方法（本轮更新，取代上文的文件清单）

非测试源码清单多了 `sandbox/linux.rs`（`PortBridgeSpec` 要处理新变体）：

```sh
cd <WT>
F=(crates/tower-supervisor/src/sandbox/mod.rs crates/tower-supervisor/src/seatbelt_base.sbpl
   crates/tower-supervisor/src/jail.rs crates/tower-supervisor/src/ports_pool.rs
   crates/tower-supervisor/src/run/mod.rs crates/tower-supervisor/src/verify/mod.rs
   crates/tower-supervisor/src/lib.rs crates/tower-core/src/i18n.rs
   crates/tower-supervisor/src/sandbox/linux.rs)
git checkout 41f6658 -- "${F[@]}" && rm crates/tower-supervisor/src/instructions.rs
cargo test -p tower-supervisor --lib sandbox::tests::boundary
cargo test -p tower-supervisor --test isolation -- a_link_in_place an_instruction_file_that_is_a_fifo \
  instruction_files_behind_links a_change_behind_a_linked your_service_started the_agents_own_port \
  the_other_loopback_family a_port_block_skips instruction_files_renamed an_ignored_instruction
git checkout HEAD -- "${F[@]}" crates/tower-supervisor/src/instructions.rs
```

我在 `d9b79bc` 上按这个清单跑过（zsh 数组；`Cargo.toml` 不还原，多出的 `nix` 依赖在基线源码上未被使用，不影响编译）：

- lib：`agent_cannot_read_a_foreign_tty`、`the_agent_cannot_change_what_towers_git_reads`、`the_agents_own_directories_stay_where_tower_put_them`、`the_directories_holding_gits_metadata_cannot_be_replaced` 4 条失败；`ordinary_tools_still_get_what_they_need_from_dev`、`the_agents_git_housekeeping_still_works` 2 条通过（预期）。
- isolation 本轮新增 6 条：全部失败（输出见上面各节）。
- 失败的流程测试会在中途 panic，Agent 留在后台的测试进程（perl 监听、sh 循环）不会被运行结束时的清理停掉。每次红跑后我都按命令行把它们找出来停掉了，都是测试自己开的。

### 本轮跑过的测试（`CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3`，最终在 `d9b79bc` 上）

| 命令 | 结果 |
|---|---|
| `cargo test -p tower-supervisor --no-fail-fast --lib --test isolation --test flow --test evidence --test demo --test loopback_protocols --test adversarial` | lib 172 passed；isolation 21 passed；flow 50 passed；evidence 12 passed；demo 1 passed；loopback_protocols 1 passed；adversarial 3 passed / 1 ignored（原本就 ignore） |
| `cargo test -p tower-supervisor --test isolation`（回环相关的 6 条在负载下连跑 3 次） | 每次全部通过 |
| `cargo test -p tower-supervisor --lib sandbox::` | 32 passed |
| 上面“复核方法”的基线红跑 | lib boundary 4 failed / 2 passed；isolation 新增 6 条全部 failed（都预期） |
| `git_rules` 四个字面量逐个去掉后跑 `the_directories_holding_gits_metadata_cannot_be_replaced` | 4 次都失败，各自点名被去掉的那一个 |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy -p tower-supervisor -p tower-core --all-targets -- -D warnings` | 无告警（`sandbox/linux.rs` 无条件编译，也在其中） |
| `tools/line-limit.sh` | 通过（非测试行：`instructions.rs` 314、`jail.rs` 343、`sandbox/mod.rs` 573、`sandbox/linux.rs` 633） |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| 同脚本对加了上文四行、下面两行和并入项的 SECURITY.md 副本（临时目录，未改仓库文件） | all 138 tests SECURITY.md names exist and CI runs them |

没有导出给前端的类型变化（`Loopback` 不经 ts-rs），`src/gen` 不需要重新生成。

### SECURITY.md 要加或并入的行（给集成者）

在上文四行的基础上：

```
| The agent cannot move, replace or remove the directories its sandbox opens (its workspace, TMPDIR, cache): no staged workspace with its own git configuration takes the workspace's place, and no link takes the TMPDIR's and widens the next profile to where it points | `sandbox::tests::boundary::the_agents_own_directories_stay_where_tower_put_them`; flow (isolation) `a_link_in_place_of_the_agents_tmpdir_does_not_widen_its_sandbox` |
| A service of yours that starts on a port the agent took first on the other loopback address is cut off from the agent's processes within one look (2 s); the agent's own ports and port block are opened over TCP only, so your UDP service on the same number stays closed | flow (isolation) `your_service_started_on_a_port_the_agent_took_first_is_cut_off_from_it`, `the_agents_own_port_does_not_open_your_udp_service_on_the_same_number`; `the_agents_own_ports_are_reached_over_tcp_only` |
```

并入已有行：

- 指令文件那一行的测试列追加：flow (isolation) `an_instruction_file_that_is_a_fifo_stops_the_next_run_without_holding_it`、`instruction_files_behind_links_stop_the_next_run`、`a_change_behind_a_linked_instruction_file_stops_the_next_run`。属性措辞补 “including files behind links and links whose target changes; a FIFO or device by that name is named, never opened”。
- git 那一行的测试列追加 `sandbox::tests::boundary::the_directories_holding_gits_metadata_cannot_be_replaced`。

### CHANGELOG `[Unreleased]` → `### Security`（本轮新增）

- The agent could move its workspace, temporary folder or cache away and put a directory or a link in its place; with a link, Tower's next sandbox profile opened wherever the link pointed (anywhere in your home) to it. These directories now stay where Tower put them.
- A service you start on a port the agent already holds on the other loopback address is now cut off from the agent within about two seconds: Tower stops the agent's background processes, which carried the old rules.
- The agent's own loopback ports (its port block and the servers it starts) are opened over TCP only; a UDP service of yours on the same port number is no longer reachable from its sandbox.
- Tower's check of instruction files at a run's start no longer hangs on a FIFO named like one. It now also finds them behind links, including links into `.git` and links behind links, and notices when what a link points to changes.

### docs/17 与 README（本轮新增）

- docs/17 沙箱一节：写权限是“工作区、TMPDIR、缓存目录**里面**；这几个目录节点本身不能被挪走、替换或删除（`root_rules`，只禁 unlink：`procs::Identity` 要对它们问 create）”。
- docs/17 网络一节：Agent 自己的端口（端口块、跟随到的监听）是 `remote tcp`，合同声明的端口是 `remote ip`。`agent.reach` 记录配置作为 Agent 自己的而开放的端口；每 2 秒查看时，若其中有别人在监听，就重写配置并停掉 Agent 沙箱里的进程。
- docs/17 指令文件一节：运行开始的扫描跟随所有链接（包括进 `.git` 的、链接后面的），所有链接共用 10 000 项预算；只打开普通文件，最多读 4 MiB；FIFO、设备等记种类。
- `README.md` / `README.zh-CN.md` 第 96 行（网络、回环端口）可补：“Those ports are TCP only, and a service you start later on a port the agent took first is cut off from it within seconds.” / “这些端口只走 TCP；你之后在 Agent 先占的端口上启动的服务，几秒内就会与它隔开。”第 94 行（写权限）可补 “and the agent can't move or replace those folders” / “Agent 也不能挪走或替换这些目录”。

### 本轮已知局限

- 抢占顺序：从你的服务启动到下一次查看之间，最长约 2 秒（负载高时更长），Agent 的后台进程仍可能连上。之后它的所有沙箱进程会被停掉（运行继续）。停掉时只记 `tracing::warn`，运行记录里没有说明（不加用户可见字符串）。
- 回环全开模式的关闭清单只来自 TCP 监听，你的 UDP 服务在这个模式下本来就可达（基线如此）。
- 端口块和跟随到的端口只放行 TCP。Agent 自己写的、在 `TOWER_PORT_BASE` 上用 UDP 的测试，在关闭回环时会被拒；需要的话可在合同里声明端口，或打开回环。
- 链接后面的总预算 10 000 项。超出时那条链接只记链接本身，后面的内容变化看不到。不论超没超，总数随你的缓存增长，可能让“是否超出”在两次运行之间翻转，从而误报一次暂停。
- 4 MiB 以上的指令文件只按长度、inode 和前 4 MiB 记。在 APFS 上 inode 不复用，同长度替换会被 inode 发现；在会复用 inode 的文件系统上，同长度、同前缀的替换看不到。
- packed-refs 替换（意见 5）在 WP1 合入前，pin 时的哨兵可被绕过；运行开始的扫描不受影响。

## Review round 2（复核意见第 10 条）

上一轮收到的复核正文被截断，第 10 条没有处理。本轮只处理这一条。提交（在 `764a11b` 之后）：

| 提交 | 内容 | 对应意见 |
|---|---|---|
| `37592f2` | fix: the screenshot browser no longer reads your other terminals | 10 |

### 意见 10（minor，与 F-007 同根）：截图浏览器的配置仍整体放行读 `/dev` —— 成立

**核实**。`sandbox/browser.rs` 的 `browser_profile` 自己从 `(version 1)(deny default)` 起写配置，不含 `seatbelt_base.sbpl`，所以 F-007 的修法（`DEV_READ` 字面量、tty 需 `com.apple.sandbox.pty` 扩展）完全没覆盖到它。它的读规则里有 `(subpath "/dev")`。`look` 截图时浏览器以 `--no-sandbox` 跑 Agent 的页面，被攻破的渲染进程拿到的就是这份配置允许的东西：打开你另一个终端标签页的 tty（同一用户、0620），读走排队中的输入。`file-ioctl` 在这份配置里只对 `/dev/dtracehelper` 放行，所以按配置文本 `stty -f` 本来就改不了外来终端的设置（这是读配置得出的，没有单独在修前跑过：红跑在前面的读断言处就 panic 了）；漏的是读。

**红测**：`crates/tower-supervisor/src/sandbox/tests/boundary.rs::the_screenshot_browser_cannot_read_a_foreign_tty`。用 `/bin/sh` 代替浏览器（`bundle()` 找不到 `.app` 时取其目录 `/bin` 当 app 目录，于是 `/bin` 可读可执行），生成浏览器配置，在真实 `sandbox-exec` 下：先确认 `echo alive` 能跑（活性对照，免得 shell 起不来时 `!ok` 空过）；用 `openpty` 自开一个 pty，主端写入合成的 `hunter2-synthetic\n`，沙箱里 `exec 3<tty; read`，要求失败、输出不含该行、且含 `Operation not permitted`（确是沙箱拒绝）；`stty -f tty -echo` 要求失败；最后测试在沙箱外从从端读回该行，确认没被拿走；配置文本不含 `(subpath "/dev")`（`available()` 为假时只做这一条文本断言）。

红（`764a11b` 的 `browser.rs`，测试已加）：

```
$ cargo test -p tower-supervisor --lib sandbox::tests::boundary::the_screenshot_browser
test sandbox::tests::boundary::the_screenshot_browser_cannot_read_a_foreign_tty ... FAILED
test sandbox::tests::boundary::the_screenshot_browser_still_reads_the_dev_nodes_it_needs ... ok
thread 'sandbox::tests::boundary::the_screenshot_browser_cannot_read_a_foreign_tty' panicked at crates/tower-supervisor/src/sandbox/tests/boundary.rs:423:5:
a foreign terminal must not be readable: got=hunter2-synthetic
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 172 filtered out; finished in 0.89s
```

**修法**（`browser.rs`）：去掉 `(subpath "/dev")`，改为逐条 `(literal …)` 写入 `super::DEV_READ`（和 Agent 配置同一个常量：`/dev` 目录本身、`/dev/null`、`/dev/zero`、`/dev/random`、`/dev/urandom`、`/dev/dtracehelper`、`/dev/std{in,out,err}`、`/dev/fd`），外加 `(regex #"^/dev/fd/")`。写规则不变（`/dev/null`、`/dev/dtracehelper`、`^/dev/fd/`）。`DEV_READ` 和模块头的注释同步改为“也用于截图浏览器”。

**与建议的偏离：没有加 pty 规则。** 建议是“用和 Agent 配置同样的 `/dev` 列表和 pty 规则”。Agent 的 pty 规则是 `(allow pseudo-tty)`、`/dev/ptmx` 读写 ioctl、带扩展的 `/dev/ttys*`。浏览器配置原来就没有这些，加上反而放宽（渲染进程可以自己开 pty）。无头 Chromium 不开终端，去掉 `/dev` 整体读之后它对任何 tty 都没有读权限，比 Agent 的规则更严。真实 Chrome 在没有 pty 规则的情况下跑通（见下），所以不需要。

**诚实使用的对照**：

- `boundary.rs::the_screenshot_browser_still_reads_the_dev_nodes_it_needs`：同一份浏览器配置下（只用 `/bin` 工具和 shell 内建，配置只允许执行 app 目录里的程序）`dd` 读 `/dev/urandom`、`/dev/random`、`/dev/zero` 写 `/dev/null`，`cat /dev/null`，`echo` 写 `/dev/null`、`/dev/stderr`、`/dev/stdout`，`echo x | cat /dev/stdin`，`ls /dev/fd`，`ls /dev`（列名字）。修前修后都通过。
- 本机装有真实浏览器（Google Chrome 158.0.8127.89），所以没有退回到“只用 shell 测配置”：`flow::look_criteria_get_before_and_after_screenshots`、`flow::look_steps_happen_before_the_picture`、`isolation::a_look_port_held_by_another_program_pauses_for_the_environment` 在修前（`764a11b`）和修后都通过，`--nocapture` 下没有打印 “skipping: no Chromium-based browser”，即真的启动了 Chrome 并截了图（PNG > 1000 字节）。

**怎样确认浏览器需要哪些 `/dev` 节点**：原计划在修后的真实 Chrome 运行之后，用 `log show` 查 Sandbox 对 Chrome 的 `/dev` 拒绝记录。本机（Darwin 27.2）上沙箱拒绝不进统一日志：用一个合成探针（`deny default` 配置下 `cat` 草稿目录里的合成文件，得到 `Operation not permitted`）验证过，加 `--info --debug`、加 `(with report)` 都查不到拒绝记录，只有 “Sandbox apply”。所以只能按行为确认：上面三个真实 Chrome 流程通过，说明 `DEV_READ` 之外的 `/dev` 节点不是截图所需。没有凭记忆加任何节点（例如 `/dev/autofs_nowait`）。

**复核方法**：只还原 `browser.rs`（`mod.rs` 的改动只有注释，新测试在基线 `browser.rs` 上能编译）：

```sh
cd <WT>
git checkout 764a11b -- crates/tower-supervisor/src/sandbox/browser.rs
cargo test -p tower-supervisor --lib sandbox::tests::boundary
git checkout HEAD -- crates/tower-supervisor/src/sandbox/browser.rs
```

我在 `37592f2` 上按这个跑过：boundary 8 条中 `the_screenshot_browser_cannot_read_a_foreign_tty` 失败（`got=hunter2-synthetic`），其余 7 条通过（含新加的 `/dev` 对照，预期）。

### 本轮跑过的测试（`CARGO_BUILD_JOBS=4 RUST_TEST_THREADS=4`，在 `37592f2` 上）

| 命令 | 结果 |
|---|---|
| `cargo test -p tower-supervisor --lib -- sandbox:: look::` | 36 passed（含 boundary 8 条、`the_browser_profile_keeps_pages_on_this_machine`、`the_browser_with_the_network_on_reaches_no_outside_unix_socket`） |
| `cargo test -p tower-supervisor --test flow -- look_criteria_get_before_and_after_screenshots look_steps_happen_before_the_picture --nocapture` | 2 passed（修前修后各一次，真实 Chrome） |
| `cargo test -p tower-supervisor --test isolation -- a_look_port_held_by_another_program_pauses_for_the_environment` | 1 passed（修前修后各一次） |
| 上面“复核方法”的红跑 | boundary 1 failed / 7 passed（预期） |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy -p tower-supervisor --all-targets -- -D warnings` | 无告警 |
| `tools/line-limit.sh` | 通过（`browser.rs` 185 行） |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them |
| 同脚本对改过的 SECURITY.md 副本（草稿目录里的 `git ls-files` 副本，未改仓库文件） | 并入第 49 行：all 120 tests …；单列一行：all 121 tests …；都 “exist and CI runs them” |

没有界面字符串、没有导出类型变化，`src/gen` 不需要重新生成。

### SECURITY.md（给集成者）

首选并入现有的 `look` 那一行（当前 SECURITY.md 第 49 行，以 “`look` evidence comes only from the app the verification started” 开头）：属性列在 “writes only its own crash folder there” 后补 “; it opens no terminal device, and of `/dev` reads only the nodes a sandboxed command may”，测试列末尾补 “; `sandbox::tests::boundary::the_screenshot_browser_cannot_read_a_foreign_tty`, `sandbox::tests::boundary::the_screenshot_browser_still_reads_the_dev_nodes_it_needs`”（该行已含真实浏览器的 `look_criteria_get_before_and_after_screenshots`）。在副本上验证：all 120 tests SECURITY.md names exist and CI runs them。

若宁可单列一行，用下面这行（副本上验证：all 121 tests …）：

```
| The browser that screenshots a `look` criterion (the agent's page, with Chromium's own sandbox off) opens no terminal device; of `/dev` it reads only the nodes a sandboxed command may, and those still work | `sandbox::tests::boundary::the_screenshot_browser_cannot_read_a_foreign_tty`, `sandbox::tests::boundary::the_screenshot_browser_still_reads_the_dev_nodes_it_needs`, `look_criteria_get_before_and_after_screenshots` |
```

开头属性列表里讲截图浏览器的那一条（若有）可补 “it opens no terminal device, and of `/dev` reads only the null, zero, random and standard-stream nodes”。不要写成 “reads no terminal”：见已知局限里继承来的 stdin。

### CHANGELOG `[Unreleased]` → `### Security`（本轮新增）

- The browser that takes a `look` screenshot runs the agent's page with Chromium's own sandbox off, and its profile let it read all of `/dev`, so a compromised page could read what you type in another terminal window. It now opens no terminal device, and of `/dev` reads only the same nodes as the agent's commands.

### docs/17 与 README（本轮新增）

- docs/17 截图浏览器（`look`）一节：浏览器配置的 `/dev` 读权限与 Agent 配置共用 `DEV_READ`（字面量），没有任何 tty / pty 规则。
- README 不需要改（README 没有细到浏览器配置的 `/dev`）。

### 本轮已知局限

- 浏览器配置对全盘放行 `file-read-metadata`（原设计：Chromium 启动时要 stat 很多路径）。所以浏览器里仍可 `ls -l /dev/ttys*`：看得到你有哪些终端、属主和时间戳（可推断最近活动），读不到内容，也改不了设置。新红测因此没有照搬 Agent 测试里 “`ls -l /dev/ttys*` 看不到 `crw`” 那条断言。收紧要逐项找出 Chromium 需要 stat 的路径，本轮不做。
- **继承来的终端（不在意见 10 范围内，未修）**：`look.rs` 启动浏览器时只设了 stdout、stderr，没有设 stdin，浏览器继承 Tower 的 fd 0。从 Finder/Dock 打开的 Tower，fd 0 是 `/dev/null`；但从终端启动的 Tower（在终端里直接运行；`pnpm dev` 多半也是，未单独核实）会把那个终端交给浏览器。Seatbelt 只在打开时检查设备，不检查对已持有描述符的读：我用合成探针验证过，`(deny default)`、没有任何 tty 规则的配置下，`sandbox-exec /bin/sh -c 'read l'` 以自开 pty 的从端为 stdin，读到了主端写入的 `hunter2-synthetic`。所以本轮的属性只能写 “opens no terminal device”，不能写 “reads no terminal”。修法是给浏览器命令加 `.stdin(Stdio::null())`（CDP 走 `--remote-debugging-port` 和 stderr，不用 stdin），另需一个流程级红测；按本轮“只处理第 10 条”的要求留给集成者或下一轮。
- 浏览器所需 `/dev` 节点是按行为确认的（本机看不到沙箱拒绝日志），只在本机 Chrome 158.0.8127.89 上验证。代码注释提到，有些拒绝只在受管理的 Mac（CI runner）上让 Chromium 崩溃；CI 上的 `look` 流程测试是剩下的检查。若 CI 上它们因 `/dev` 失败，应按拒绝的具体节点补 `literal`，不要恢复整个 `/dev`。
