# WP2 证据：沙箱边界（F-007、F-008、F-009 与 `.git` 纵深防御）

分支 `wp/2-sandbox`，基线 `36e00fe`。四条都是先在基线源码上失败、修后通过的测试；所有测试只用测试自己建的临时目录、自己开的 pty、自己绑定的端口，没有碰过真实终端、真实凭据或真实服务。

| 发现 | 状态 | 红测 | 修法所在（非测试源码） |
|---|---|---|---|
| F-007（SEC-03）沙箱能读你其他终端里敲的字 | 已修，已复现 | `sandbox::tests::boundary::agent_cannot_read_a_foreign_tty` | `sandbox/mod.rs`、`seatbelt_base.sbpl` |
| F-008（SEC-04）另一回环地址族绕过关闭的回环 | 已修，已复现 | flow (isolation) `the_other_loopback_family_does_not_open_a_port_of_yours`、`…_with_loopback_open`、`a_port_block_skips_ports_held_on_the_ipv6_loopback` | `jail.rs`、`ports_pool.rs` |
| F-009（SEC-07）改名把指令文件带进工作区 | 已修，已复现 | flow (isolation) `instruction_files_renamed_into_the_workspace_stop_the_goal_at_its_pin`、`an_ignored_instruction_file_stops_the_next_run_before_it_starts` | 新文件 `instructions.rs`；`run/mod.rs`、`verify/mod.rs`（一行）、`lib.rs`、`tower-core/src/i18n.rs` |
| WP1 的纵深防御：`.git` 里会改变 Tower 的 git 所见的文件 | 已修，已复现 | `sandbox::tests::boundary::the_agent_cannot_change_what_towers_git_reads` | `sandbox/mod.rs` |

（路径省略了 `crates/tower-supervisor/src/` 前缀，`tower-core/…` 除外。）

提交：

- `ba545e0` fix: the agent's sandbox no longer reads or reconfigures your other terminals（F-007）
- `d55038f` fix: the agent cannot write the git metadata that changes what Tower's git reads（纵深防御）
- `39ad994` fix: the agent's listener on the other loopback family no longer opens your port（F-008）
- `88eb8ae` fix: instruction files renamed into the workspace stop the goal（F-009）
- `6eb7be9` refactor: keep the F-008 owner split beside the jail that uses it（无行为变化：把 `split_by_owner` 从 `sandbox/ports.rs` 挪进 `jail.rs`，让 F-008 的修法不再碰 F-007 也改的 `sandbox/mod.rs`）
- `bd3b0f8` fix: an instruction-file record, once written, is always the reference（F-009 加固：已有记录时不再因 `run_no == 0` 只记录不比较；目前 `run_no` 在引擎启动前已是 1，所以原来也没有漏，但不再依赖这一点）

## 复核方法（独立检查者）

测试文件（不要还原）：`crates/tower-supervisor/src/sandbox/tests.rs`（只加了 `mod boundary;`）、`crates/tower-supervisor/src/sandbox/tests/boundary.rs`（新）、`crates/tower-supervisor/tests/isolation.rs`、`crates/tower-supervisor/tests/fixtures/fake_pi.py`。

非测试源码一起还原到基线（`instructions.rs` 在基线上不存在，`git checkout` 会因它报 pathspec 错而整条不执行，所以单独删掉；只还原 `lib.rs` 它也不再被编译）：

```sh
cd <WT>
F=(crates/tower-supervisor/src/sandbox/mod.rs crates/tower-supervisor/src/seatbelt_base.sbpl
   crates/tower-supervisor/src/jail.rs crates/tower-supervisor/src/ports_pool.rs
   crates/tower-supervisor/src/run/mod.rs crates/tower-supervisor/src/verify/mod.rs
   crates/tower-supervisor/src/lib.rs crates/tower-core/src/i18n.rs)
git checkout 36e00fe -- "${F[@]}" && rm crates/tower-supervisor/src/instructions.rs
cargo test -p tower-supervisor --lib sandbox::tests::boundary
cargo test -p tower-supervisor --test isolation -- the_other_loopback_family a_port_block_skips instruction_files_renamed an_ignored_instruction
git checkout HEAD -- "${F[@]}" crates/tower-supervisor/src/instructions.rs
```

我按这几条在 `6eb7be9` 的树上跑过一遍（下面各节的红输出就是这一遍的），测试在基线源码上都能编译、都失败；两个“正常工具仍可用”的测试在基线上通过，本来就该如此。在最终的树（`bd3b0f8`）上又逐条只还原各自那一列的文件分别跑过：F-007 + 纵深防御（`sandbox/mod.rs`、`seatbelt_base.sbpl`）2 failed / 2 passed，F-008（`jail.rs`、`ports_pool.rs`）3 failed，F-009（`run/mod.rs`、`verify/mod.rs`、`lib.rs`、`tower-core/src/i18n.rs`）2 failed，都能编译。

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

## 跑过的测试（`CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3`；除注明外在 `6eb7be9` 上，`bd3b0f8` 只改了 `instructions.rs` 的一个 match 分支顺序，之后重跑了 isolation、flow 与 `instructions::` 单元测试）

| 命令 | 结果 |
|---|---|
| `cargo test -p tower-supervisor --lib` | 167 passed（含 `sandbox::tests::boundary::*` 4 个、`jail::tests::*`、`instructions::tests::*`、`ports_pool::tests::*`） |
| `cargo test -p tower-supervisor --test isolation` | 15 passed（`6eb7be9` 与 `bd3b0f8` 各一次） |
| `cargo test -p tower-supervisor --test flow` | 50 passed（`6eb7be9` 与 `bd3b0f8` 各一次） |
| `cargo test -p tower-supervisor --lib instructions::`（`bd3b0f8`） | 2 passed |
| `cargo test -p tower-supervisor --test evidence --test demo` | 12 + 1 passed |
| `cargo test -p tower-core` | 137 + 4 passed |
| 上面“复核方法”的红跑（基线源码，全部一起还原） | lib：2 failed / 2 passed（预期）；isolation：5 failed（预期） |
| 逐条只还原各自源码的红跑（`bd3b0f8`） | F-007+纵深防御 2 failed / 2 passed；F-008 3 failed；F-009 2 failed（都预期） |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy -p tower-supervisor --all-targets -- -D warnings`，`-p tower-core` 同 | 无告警 |
| `tools/line-limit.sh` | 通过（`run/mod.rs` 非测试行 796/800；`jail.rs` 连测试共 336 行） |
| `node tools/security-tests.mjs` | all 118 tests SECURITY.md names exist and CI runs them（fmt、两个 clippy、line-limit 与它在 `bd3b0f8` 上一起重跑，均通过） |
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
