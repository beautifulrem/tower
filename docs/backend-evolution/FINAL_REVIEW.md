# 后端演进 · 独立终审（FINAL_REVIEW）

> 2026-11-28，对 `backend/evolution` 在 `a28a4aa` 的独立终审，基线 `36e00fe`。本文件由终审写入，没有暂存或提交。编号 `FR-NN` 只在本文件里用，和登记表的 `F-NNN` 不是一套；每条后面括注它在领域评审里的原始编号。

## 1. 结论

**不通过**（指 `a28a4aa` 原样）。四个领域共报告 21 条问题。6 条中等以上的送了对抗式复核，全部 CONFIRMED（高 2、中 4），没有 PLAUSIBLE，没有被驳回；15 条低级没有送复核。21 条里本工程引入 12 条（复核确认的是 FR-01、FR-05、FR-06），基线已有 9 条（复核确认的是 FR-02、FR-03、FR-04）。不通过有三个原因。第一是 FR-01：`88ad2d7`（F-114）加的 `remove_dir_all` 会沿 Agent 放在 `cache/cargo` 的符号链接，在沙箱外删掉用户某个目录下的 `registry` 或 `git`，复核者让翻转链接的进程跑在真实的 Seatbelt 配置下，复现成功。这是本工程引入的沙箱边界破口，违反章程“不降低既有安全保障”，而登记表把 F-114 记成“只影响速度”。第二是 FR-02：验证检出里 setup 在 `switch_to_pin` 与 `reset --hard pin` 之间运行，可以用 skip-worktree 让准则跑一个不是 pin 的测试文件，结果显示为已验证，封存的是 pin 的树。缺陷早于本工程，但本工程写下的说明（`switch_to_pin` 的文档、SECURITY.md 第 52、56 行）和 F-088 的 VERIFIED 说的正好相反。第三是 FR-05、FR-06：20 行 VERIFIED 的“评审通过”一项在仓库里找不到记录。其余大部分站得住：Seatbelt 配置只收紧，证据按哈希取，证据键、运行结束归属、花费不重复计都对，没有与 Goal 并列的新实体，没有删测试，也没有新加 `#[ignore]`。要改判为通过，至少要做到四件事。(a) 从根上修 FR-01，让 `caches::prepare` 不跟随缓存目录下的链接。只撤回 `88ad2d7` 不够，因为同一个链接在基线上已经能让 Tower 写到缓存之外（FR-08 和 FR-01 的复核附记）。(b) 修 FR-02，或者把它登记为开放的高级问题，同时撤回上面那几处说法和 F-088 的 VERIFIED。(c) 把 FR-05、FR-06 涉及的行改成 `IMPLEMENTED`（缺评审通过），或者把第二轮评审的结论和所评审的提交抄进仓库。(d) 登记 FR-03、FR-04，把 F-012 改为 `IMPLEMENTED（部分）`。

## 2. 范围与方法

- 范围：`git diff 36e00fe..a28a4aa`，共 161 个文件，+34456/−1567（含文档）；19 个合并提交；`docs/backend-evolution/` 的工程记录；ADR-241–252。
- 四个领域，每个领域一位只读评审者：
  - 隔离：Seatbelt 配置，Tower 自己的 git（ADR-244、`confine.rs`、`satellite.rs`、`hashed.rs`），缓存播种，进程归属。
  - 验证器：证据键（ADR-242 及修订），验证与运行对旧结果的取代，验收与已验收工作的带过（ADR-245），held-out 测试，必败 canary，断言身份守卫，存储迁移 26–28。
  - 运行时：运行结束归属（ADR-250），花费与墙钟，恢复，简报（ADR-243），ACP 桥，tower-pi 引擎。
  - 记录与声明：登记表 28 行 VERIFIED 的四项，CHANGELOG、README、docs/17、SECURITY.md 与代码是否一致，Goal 中心性，章程约束。
- 对抗式复核：每条中等以上的问题交给另一位复核者，任务是驳倒它。复核者可以改判严重度和“是否本工程引入”，本文件一律用复核者的判定。低级问题没有送复核，标“未复核（低）”。
- 只读：评审者与复核者按规则没有修改、暂存或提交 `/Volumes/Remi/Tower/tower-evolution` 里的任何东西（本文件除外），没有碰用户的主检出 `/Volumes/Remi/Tower/tower`，也没有在 `tower-evolution` 里跑 cargo、pnpm 或 node，因为真实模型对抗复测同时在用它。写完本文件时，`tower-evolution` 只多了这一个未跟踪文件，`/Volumes/Remi/Tower/tower-review` 的 `git status` 是干净的。
- 实际执行过的东西都用合成数据和临时目录。复现程序放在临时目录里，不在仓库里。
  - 隔离评审：用 rustc 单独编译 `caches.rs` 播种循环的逐字拷贝，复现了 FR-01 的竞争和 FR-08；用一个单独程序在 confine 配置下起进程，套用 `procs` 自己的判定，得到 FR-07；在允许写的 Seatbelt 配置下试了 `mkfifo`（FR-09）。
  - FR-01 复核：Tower 一侧在沙箱外循环调用 `prepare`；翻转链接的进程单独运行，放在镜像 `profile()` 与 `root_rules` 的 `sandbox-exec` 配置下。
  - FR-02 的评审与复核：合成仓库，在镜像 `git_rules`、`root_rules` 的 `sandbox-exec` 配置下跑 `npm install --offline`，再用 Tower 的原样参数跑 `reset --quiet --hard`，包括 ISOLATED 的 `-c` 项、`core.fsmonitor=false` 与 `GIT_DIR=.git GIT_WORK_TREE=. GIT_OPTIONAL_LOCKS=0 GIT_NO_REPLACE_OBJECTS=1`，git 2.56.0。
  - 验证器：在 `tower-review` 里临时加了一个 tower-store 集成测试，复现 FR-03 的投影顺序，跑完已删除；`selects_tests` 的逐字拷贝用 rustc 单独编译运行（FR-04）。
  - 记录：在 `tower-review` 里跑 `node tools/security-tests.mjs`，另在从 `be61a48`、`98ca281` 导出的树上各跑一次（FR-16）。
  - 运行时：只读代码，没有执行。

## 3. 各领域

### 3.1 隔离与 Tower 自己的 git：不通过

查过、站得住的：

- Seatbelt 配置在 `36e00fe..a28a4aa` 之间只收紧。基础配置去掉了 `/dev/ttys*` 的整体 ioctl；整个 `/dev` 换成 `DEV_READ` 的字面量加 `/dev/fd/`；`git_rules` 加了 `info/attributes`、grafts、alternates、shallow、`refs/replace` 和 refs、info、objects、objects/info 这几个节点；`root_rules` 拒绝删除可写根和投递箱；`Loopback::Agent` 只对 TCP 开放屏蔽列表与自己的端口，`AllBut` 保留同样的排除。没有比基线弱的规则，也没有宽于需要的新放行。其余新加的 SBPL 文本（`confine.rs` 和扩展测试里的）只拒绝写，或者只在测试里用。
- `confine.rs`：配置是 `(allow default)`，再拒绝规范化的根、scratch 和 `/dev/null` 之外的 `file-write*`，并拒绝 `file-link`。`root_of` 先规范化父目录，根本身是链接就拒绝；`quoted()` 拒绝非 UTF-8 路径并转义引号。`c8040e9` 的 cfg 门控没有拿掉 macOS CI 上运行的东西。
- `satellite.rs`：cwd 在根，`GIT_DIR=.git`、`GIT_WORK_TREE=.`。ISOLATED 关掉 commit graph、hooks、attributes、excludes 和子模块递归；`prepare()` 设 `GIT_NO_REPLACE_OBJECTS` 和 `core.fsmonitor=false`；fetch 带 `--no-write-fetch-head`；`touched()` 以 O_NOFOLLOW、O_NONBLOCK 拷贝 index；`revert_hunk` 从 stdin 送补丁；`refuse_hidden_attributes` 和 `read_regular` 不跟随链接，也不阻塞。
- `hashed.rs`：证据 diff 读的每个对象都按 id 到 index-pack 命名的 scratch 库里取，`GIT_OBJECT_DIRECTORY` 被替换，alternates 被去掉。被换掉的松散或打包对象（含 MIDX）只会缺失、读失败，不会让证据少显示什么。SECURITY 第 54 行的测试只种了松散对象，但设计覆盖打包对象。
- 封存：`tree_to_seal` 与 `verified_tree` 比对。publish 和 `seal_update` 向用户仓库 fetch 时，upload-pack 在工作区里运行，不受 confine 配置约束，也带着用户的全局配置。实际无害：接收方的 index-pack 和连通性检查给每个对象算哈希，upload-pack 自己关掉 replace refs。只是 SECURITY.md 第 14、156 行 “every git call” 的说法比代码宽。
- 不受限的 Git API（`file_at`、`ls_files`、`grep_at`、`resolve`、`current_branch`、`merge_conflicts`、`is_integrated`、`identity`）：supervisor 的每个调用点传的都是 `project_root`，即用户的仓库；工作区和验证目录的读走 `ws_*` 变体，F-089 成立。
- `manifest.rs:339` 的 `ws_file_at` 从 Agent 可写的库里读 pin 的 Cargo.toml。运行结束的停止之后没有 Agent 进程存活，种下的对象也会弄坏按哈希取的证据和验证者的 fetch，所以这里不是假通过路径（F-106 是 DEFERRED）。
- `holds_tower_refs`（F-118）：每一步都 lstat；packed-refs 只在它是普通文件且 nlink 为 1 时，以 O_NOFOLLOW、O_NONBLOCK 打开。剩下的竞争窗口写在 SECURITY 的 Known limits 里。
- `prepare_workspace`、`clear_unrecorded_workspace`、`trusted_checkout` 和 bench 根目录的清理：每个 `remove_dir_all` 的目标都是 Tower 自己的路径（`caches.rs` 那一处除外，见 FR-01）。
- 验证用的 jail 都在被测代码运行之前建好，验证缓存的播种不受 Agent 影响；只有 Agent 的 jail 会在 Agent 进程存活期间重新播种。
- F-100：截图浏览器、应用、`checks.rs` 探针、`npm ci`、`gh_output`、`desk.rs` 和 tower-verify 都把 stdin 置空或接成管道；Pi 的 stdin 是管道；Tower 的 git 用 `output()` 或管道。
- `instructions.rs`（F-009）：按设计会跟随工作区外的链接（预算 10,000 条），但只摘要普通文件，以 O_NONBLOCK、O_NOFOLLOW、O_NOCTTY 打开，从不打开 FIFO 或设备。
- SECURITY 第 59–61 行（`write_confinement.rs`）是种下链接和受害文件的行为测试，不是检查配置文本；边界测试跑的是真实的 `sandbox-exec`。
- `paths.rs` 的改动只有数据目录的 flock（F-036）；`paths::real` 没变，F-095 的保护靠 `root_rules`，上面已查。
- Linux：SECURITY.md 第 156、161 行写明 Linux 上 Tower 的 git 不受限、没有 OS 沙箱，与 `confined()` 的落空分支一致。

问题：

**FR-01（隔离 R1）高，本工程引入，CONFIRMED。`crates/tower-supervisor/src/caches.rs:175`。**
`88ad2d7`（F-114）在 `clone_tree` 失败后执行 `remove_dir_all(&dst)`，`dst` 是 `cache.join("cargo/registry")` 或 `cache.join("cargo/git")`。`cache/cargo` 在 Agent 可写的缓存里，Agent 可以用 rename 把它原子地换成符号链接：`root_rules` 只钉住缓存目录本身，`(deny file-link)` 只管硬链接。注释的前提（“上面检查时不存在，所以现在那里的就是残缺的拷贝”）对 Agent 控制的链接不成立。链接先指向 `/`，这时 `dst.exists()`（第 164 行）为假，`clonefile` 失败（`/` 上是 EROFS，指向受害目录时是 EEXIST）；删除时链接已指向目录 D，而 std 的 `remove_dir_all` 只对最后一段用 O_NOFOLLOW，于是 `D/registry` 或 `D/git` 被删。Agent 能删 `cache/.seeded`。`follow_agent_listeners`（`jail.rs:200-231`）在 Agent 进程存活期间，每个监听集合变化的 2 秒周期都调用 `agent_jail`，后者调用 `caches::prepare`；运行开始时也调用。前提是用户有 `~/.cargo/registry` 或 `~/.cargo/git`，并且 Agent 在工作区里放了 Cargo.toml（它做得到）。只有两段路径的 cargo 种子受影响；npm、pnpm-store、yarn、gomod 没有中间一段，不受影响。
复现：评审者在进程内翻转链接，1009 次后 `victim/registry` 被删。复核者把翻转进程单独放在镜像 `profile()` 与 `root_rules` 的 `sandbox-exec` 配置下运行（先确认这个配置拒绝写受害目录、拒绝删除和移动缓存目录本身，允许在缓存里建符号链接、rename 覆盖 `cache/cargo`、删 `.seeded`），结果 `calls=23388`，其中标记缺失的约 674 次，1.9 秒内删掉了 `victim/registry/precious`。按每 2 秒一次 `prepare` 折算，大约是 Agent 反复起停开发服务器 22 分钟。D 可以是 `~/.cargo`（registry 和 git 能重新下载），也可以是 `$HOME`，那样删的是 `~/git`，如果用户把仓库放在那里。复核者维持高级：这是删除用户文件的沙箱边界破口，竞争条件和 Rust 前提降低的是概率，不是后果。
登记表：F-114 写“只影响速度”“没有独立评审”，状态 IMPLEMENTED，低估了它。
复核附记（复核者只读代码，没有运行；基线已有，未登记，没有人给出严重度）：同一个链接在基线上不用竞争就能让 Tower 写到缓存之外。标记存在时，`else if let Ok(text) = read_to_string(cache.join("cargo/config.toml"))` 一支在过滤结果与原文不同时改写这个文件；`cache/cargo` 指向 D 时，Tower 每次 `prepare` 都改写 `D/config.toml`。D 是 `~/.cargo` 时，`config.toml` 被裁到白名单，令牌、`[build]`、`[env]`、别名都会丢；D 是别处时，那里的 `config.toml` 会被清空。终审读代码补充：标记缺失时，第 188–193 行同样经 `cache/cargo` 写 `config.toml`。根因是 `prepare` 跟随缓存下 Agent 可写的链接，早于本工程，只撤回 `88ad2d7` 修不好。

**FR-02（隔离 R2）高，基线已有，CONFIRMED。`crates/tower-supervisor/src/verify/bench.rs:537`。**
`run_all` 的顺序是：`switch_to_pin`（`checkout --force --detach`，记下 `ran_tree = HEAD^{tree}`，第 504 行），`clean_untracked`，setup（被测代码，在验证者的 jail 里运行），`self.reset(pin)`（`reset --quiet --hard pin`，用检出自己的 `.git/index`，第 537 行），然后才是准则。setup 能写 `.git/index` 和 `.git/objects`：`git_rules` 保护 config、config.lock、commondir、config.worktree、`info/attributes`、`info/grafts`、`objects/info/alternates`、shallow、refs/info/objects/objects/info 这些节点、hooks 和 `refs/replace`，不保护 index 与 index.lock。setup 给一个被跟踪的测试文件设上 skip-worktree 再改写它，`reset --hard pin` 会保留这个文件。只有 `core.sparseCheckout` 打开时 git 才清掉磁盘上存在的文件的 skip-worktree，而 `.git/config` 是写保护的。于是准则跑的不是 pin 的文件，按哈希取的证据和 `ran_tree` 都看不出来。默认 setup 是不带 `--ignore-scripts` 的 `npm ci`、pnpm 或 yarn install，会运行 pin 的 postinstall；哨兵只看 package.json 里 test、pretest、posttest 开头的行（`sentinel.rs:431`），辅助脚本只有引用 assert 时才触发 `source_touches_tests`（严重度 2，不暂停）。后面的步骤也抓不到：canary 把必败测试种进磁盘上的弱文件，它们照常失败，判 Intact；`source_only_step` 再次 `reset(pin)`，同样保留这个文件，而且只改写 pin 的 diff 里的路径；断言身份守卫看的是断言身份，弱测试用的就是真的 assert。配置了 held-out 测试时，held-out 文件是新写进去的，仍然会抓到错误的代码。前提是存在 setup 命令：基线的 package.json 有依赖或有锁文件，或者合同、项目配置了 setup。这个命令按基线检出选定，但运行在 pin 的 package.json 上，npm、pnpm、yarn 都会运行根包的 postinstall。
复现：合成仓库，基线有严格的 `test/x.test.js`（断言 `f(2)==4`）和错误的 `src/index.js`（`x+1`）；pin 只加了 `scripts/prep.sh`（先 `git update-index --skip-worktree test/x.test.js`，再写一个弱测试）和 `"postinstall": "sh scripts/prep.sh"`。在镜像 Tower 规则的 `sandbox-exec` 下（已确认写 `.git/config`、`.git/hooks` 被拒）`npm install --offline` 退出 0，`git ls-files -v` 显示 `S test/x.test.js`。随后用 Tower 的原样参数跑 `reset --quiet --hard $PIN`，退出 0，磁盘上仍是弱测试，`HEAD^{tree}` 等于 pin 的树，`npm test` 退出 0；pin 自己的测试对同一份代码退出 1。
次要路径（复核者认为成立，没有复现）：最后一次 reset 之后，准则代码可以通过 index 裁掉 canary 的候选列表（`canary_step.rs:42` 用 `ws_ls_files(dir)` 取）。效果是 NotChecked，不是通过。
与本工程的关系：`36e00fe` 上顺序相同（第 462、470、473、494 行，注释 “What is verified is the snapshot” 也是基线就有的），所以缺陷早于本工程。但本工程写下了相反的说法：`switch_to_pin` 的文档 “the tree verification runs (F-088)”（`crates/tower-git/src/satellite.rs:404`），SECURITY.md 第 52 行 “The evidence is the tree the verifier ran” 和第 56 行 “Acceptance seals exactly the tree the verifier ran on”，以及 F-088 的 VERIFIED。F-106 与 ROADMAP 第 8 项只覆盖对象库这一类，记为低，说要靠一个恰好在那时动手的存活进程；而这里的 setup 按设计就在这个窗口里运行。index 这条路也不是对象库问题，没有登记。

**FR-07（隔离 R3）低，本工程引入，未复核（低）。`crates/tower-supervisor/src/procs.rs:54`。**
ADR-244（WP7）之后，Tower 自己在工作区或验证检出里跑的 git 处在 `sandbox-exec` 下，配置允许写那个仓库、不允许写 Tower 的数据目录，所以 `Identity::holds` 把它当成 Agent（或验证）的进程；模块的前提 “Your own programs are not sandboxed” 不再成立。`stop_agent_leftovers`（运行结束 `events.rs:648`，以及新的端口失守触发 `jail.rs:238`）、`stop_verification_leftovers`（`bench.rs:258`、取消）和 `stop_all_leftovers`（退出）会对正在跑的 Tower git 发 SIGSTOP、SIGKILL。评审者用单独程序在 confine 配置下起进程，套用 `procs` 的判定，得到 `holds` 为真；杀掉之后的后果没有实际触发。失败情形：运行结束（暂停或交付）或端口被别人占用时，卡住探针的快照（`events.rs:274`）、用户的恢复或 touched 轮询正在该工作区跑 git，被 Tower 自己杀掉；如果死在建锁与改名之间，留下 `refs/tower/pin.lock`（或 `index.lock`），之后这个工作区的快照等 10 秒后失败，直到有人删掉锁。WP7.md、XWP.md 和 ADR-244 都没提到这一点。

**FR-08（隔离 R4）低，基线已有，未复核（低）。`crates/tower-supervisor/src/caches.rs:170`。**
没有竞争时，播种同样跟随 Agent 放的 `cache/cargo` 链接：`clonefile`（或回退的 `cp`）把 `~/.cargo/registry`、`~/.cargo/git` 的拷贝写到用户的任意目录 D 下，成为 `D/registry`、`D/git`。这是 Tower 在沙箱外替 Agent 写文件，与 SECURITY.md 第 7 行（Agent 只能写自己的工作区、私有临时目录和私有包缓存）不符。评审者复现过（`D/registry/x` 存在）。影响限于 Agent 选的目录里多出一份拷贝。与 FR-01 的复核附记同一根因。

**FR-09（隔离 R5）低，基线已有，未复核（低）。`crates/tower-git/src/lib.rs:675`。**
`write_inside` 用 O_WRONLY、O_CREAT、O_TRUNC、O_NOFOLLOW 打开目标，没有 O_NONBLOCK；它处理了目标是符号链接的情况，没处理 FIFO。被测代码在本地文件路径（如 `.env`）或验证检出的 `.git/info/exclude` 种一个 FIFO，`copy_local_files`（setup 之后，`bench.rs:538`）或 `keep_out_of_snapshots` 就会永远阻塞；如果 Agent 猜得到 held-out 的路径，准则之后的 `copy_held_out_files` 也一样。只证实了 Seatbelt 下能 `mkfifo`，端到端没跑。失败情形：配置了 `local_files` 的项目，pin 的 postinstall 执行 `mkfifo .env`，验证卡在一个阻塞线程里，Goal 一直是 verifying，取消也解不开那个线程。

**FR-10（隔离 R6）低，基线已有，未复核（低）。`crates/tower-supervisor/src/sandbox/mod.rs:466`。**
Agent 的配置仍允许写 `/dev/tty`（基线第 410 行就有）。本工程为 F-007 去掉了对其他终端的读和 ioctl，留下了这个写。Agent 进程（tower-pi `engine.rs:136`、tower-verify）用的是 `process_group(0)` 而不是 `setsid`，Tower 从终端启动（`pnpm dev`）时 `/dev/tty` 就是那个终端。Agent 可以写转义序列：伪造输出、改标题、写剪贴板；在会应答查询序列的终端上，还能让应答进入输入流。它读不到终端。没有实际触发（评审环境没有控制终端）。

### 3.2 验证器：通过（有问题）

查过、站得住的：

- 证据键（ADR-242 及 WP8、XWP-2 的修订）：`inputs::key` 覆盖实际的 setup、修剪后的 held-out 模式和 held-out 摘要；`GoalRecord` 的 `of_this_contract`、`of_these_inputs`、`result_counts`、`verified_now` 一致；`criterion_results` 的每个读者都经过 `result_counts`。
- `VerifyFinished` 只在合同版本一致时设置 `verified_pin`、版本与 inputs；`ContractRatified` 在版本变化时清掉它们。
- `VerifyStarted` 和 `RunStarted` 取代旧的 `criterion_results`；`sentinel_hits`、`run_time_hits` 只读最近一次 `verify_started` 之后的。F-012、F-014 在进度这一侧成立，封印这一侧见 FR-03。
- 验收（`actions.rs` 约 368–410 行）：要求 InReview，重新读 held-out 摘要，对机器合同检查 `this_contract`、`these_inputs` 和 `verified_pin == pin`；人工检查绑定 pin 与版本。
- 已验收工作的带过（ADR-245、F-117）：`accepted_work()` 取自事件日志；`passed()` 重读摘要，遇取消即返回，要求合同版本、已验证版本一致且 `verified_now() == pin`；读失败按环境问题暂停。
- 生命周期：Paused 只能去 Ready、Running、Verifying（`tower-core` `lifecycle.rs:206-209`），不经新的验证就到不了 InReview 和验收。
- held-out 测试：只从被忽略的文件拷进验证检出；每个文件的证明令牌放在不可读的投递箱里；摘要在每次 `Bench::open` 读一次；不出现在简报和 Agent 的工作区里。扰动与 source-only 的恢复排除 held-out 文件；`build.rs` 和 `.cargo` 按非源码恢复。
- 必败 canary：每个文件的标记（ran、loaded、started、registered、failing）、`own_process`、判定规则 Tampered、NotRun、Intact、NotChecked。基线的判定只有 Tampered、Intact、NotChecked。F-107、F-112（包括它“`mute_plain` 在基线上也通过”的说法，WP8.md 有在 `36e00fe` 上的探针支持）、F-116 的描述与代码一致。
- 断言身份守卫：CJS、ESM（registerHooks）、Python 三种；`choose_node` 在基线检出里探测；判定变化时重新报告。F-016 剩余部分的描述准确。
- F-013：基线就红的准则，重跑通过不算数。F-015：`quote_claim` 与封存尾注（Tower-Verified、Tower-Contract、Tower-Override，F-099 部分）。F-103：`redact` 的词边界规则，带前缀的令牌在 `/` 处结束。
- 存储：头部迁移到 28，基线是 25（26 加版本、superseded 与人工检查的 pin、版本；27 加 `wall_ms`、`cost_unmeasured`；28 加 `verified_inputs`、inputs、`held_out_digest`），编号连续，`pending()` 正确。`Store::open` 的顺序是 `busy_timeout`，`refuse_damaged`（quick_check），只在有待迁移时 `backup::before_migrating`（VACUUM INTO，权限 0600，保留 3 份，失败即拒绝），然后迁移。
- 升级对旧证据的影响：`verified_version`、`verified_inputs` 为 NULL，使升级前的验证对未验收、有机器准则的 Goal 不再算数（需要重新验证）；Accepted、Integrated 的 Goal 和只有人工检查的合同经 `accepted_before_versions`、`of_these_inputs` 保留；没有回填。
- `canary_results`、`original_tests_results` 只按 pin 键控，方向是保守的（可能留下过期的 Tampered），没有追到假通过。验证和 `passed()` 的取消路径不产生结果。
- 措辞：ADR-245 的 XWP-2 修订说带过要求 inputs 等于“验收时依据的 inputs”，代码比较的是重新验证的 inputs 与当前 inputs（`verified_now`）。代码是安全的，只是 ADR 的措辞不严。

问题：

**FR-03（验证器 F1）中，基线已有，CONFIRMED。`crates/tower-store/src/events.rs:149`。**
同一个 pin 重新验证时，界面重新画出不带注意标记的绿色 “Verified @P”，忽略上一次验证提出的动态 HIGH。`VerifyStarted` 一支只执行 `UPDATE criterion_results SET superseded = 1`，不清 `goals.verified_pin`；`verified_pin` 只有 `VerifyFinished`（`passed=false` 时清空）和合同版本变化时的 `ContractRatified` 两个写者，`RunStarted` 也不清。`summaries.rs:190/221` 在 `verified_pin` 等于 `rec.pin` 时原样带出，pin 按内容寻址，暂停期间不变。路径：验证 A 在 pin P 上准则全过，但提出一个动态 HIGH，先追加 `finished(true)`，再以 SentinelHigh 暂停，此时 `verified_pin` 已设；用户按“再次验证”（`retry_verify`，`goal_contract.rs:59`，Paused 时可用，并撤回 SentinelHigh 卡片），Goal 从 Paused 进入 Verifying，B 追加 `Pinned(P)` 和 `VerifyStarted`；从这时起 `sentinel_hits` 只从 B 开始算，结果全被取代，`not_evidence` 为 None、`verified` 为 0，而 `verified_pin` 仍是 P。`GoalPage.tsx:139-141` 在 accepted、integrated 以外的所有状态画 `<Seal pin={verified_pin} tampered={notEvidence}>`，`PeekDrawer.tsx:98-99` 在 `!notEvidence` 时画；客户端的 `isDiscounted` 只认被篡改的 canary 计数，这里是 0。结果是纯绿的 “Verified @P”（附注需要 `verified > 0` 才出现），准则条显示 0/n。
复核者对范围的修正：`DecisionCard.tsx:358` 只在 `review_ready` 分支，那张卡已被 `retry_verify` 撤回，不受影响。被篡改 canary 的 HIGH（`assertions_disabled`）仍是琥珀色，因为 `detail()` 只按 pin 报告 canary（`goals.rs:445-456`）。静态和运行期的 HIGH 在 B 开头就重新追加（`mod.rs:326-345`），窗口很短；受影响的是只在 bench 结束时才重新提出的动态 HIGH：`tests_not_run`、`assertions_replaced`、`passes_only_with_non_source_changes` 和扰动 HIGH。绿色封印在 B 的整个 bench 期间都在；B 之后还留着的路径是用户暂停（取消返回 `Ok`，不写 `finished`），以及 `tasks.rs:45-61` 的 `Err` 路径（`Bench::open` 出错或 `run_all` 返回 `Err`，Paused VerifyEnvError，`verified_pin` 不动）。磁盘空间退出写 `finished(false, true)`，会清掉 `verified_pin`；应用退出后 `recovery.rs:49-52` 为 Verifying 的 Goal 重新起验证，也不会留下绿色的暂停。
为什么是中不是高：验收要求 InReview（`actions.rs:373`），`lifecycle.rs` 没有 Paused → InReview 的边；放行哨兵只在已被撤回的 SentinelHigh 卡片上提供；VerifyEnvError 和用户暂停的继续都重新验证或开始运行（`control.rs:177-200`）；PR 正文（`pr.rs:80`）只在验收后写。错的绿色没法被据以行动，但它违反了 DESIGN 的规则：绿色只表示当前快照上验证器的结果，而对 P 的最后一次完整判断是“不算证据”。
复现：在 `tower-review` 里临时加的 tower-store 集成测试依次追加 `contract_ratified`、`pinned` P、`verify_started` P、`criterion_result` C1 通过、`sentinel_hit tests_not_run`（严重度 3）、`verify_finished` P 通过，得到 `verified_pin=Some("P") verified=0 not_evidence=Some(true)`；再追加 `pinned` P、`verify_started` P，得到 `verified_pin=Some("P") verified=0 not_evidence=None sentinels=0`。界面一步是读代码追踪的，没有运行。
登记与文档：F-012 目前是 IMPLEMENTED（缺评审通过），但审计的 VER-10 影响里点名了 peek 和封印，修好的只有计数，按剩余规则应记 `IMPLEMENTED（部分）`。WP3.md 已知限制第 9 条说桌面界面“按进度显示，不受影响”，`GoalPage.tsx:140` 和 `PeekDrawer.tsx:99` 与之矛盾。XWP.md 观察 6 接受返工运行期间封印留着，理由是“封印是真的”，在这里不成立。FINDINGS.md 没有这一行。基线上同样显示绿色，并且那次通过还被计数，所以不是本工程引入的；本工程只修了计数。

**FR-04（验证器 F2）中，基线已有，CONFIRMED。`crates/tower-supervisor/src/verify/bench/checks.rs:136`。**
`selects_tests` 对 `-t`、`-g`、`-k` 用的是裸前缀规则：命令里任何一个以它们开头、不以 `--` 开头的词，都让整条命令免于 `tests_not_run`。`canary_step.rs:68` 只在 `Verdict::NotRun` 且 `!selects_tests(command)` 时记 `tests_not_run`（HIGH），否则状态是 NotChecked，`summaries.rs` 把这次通过算作带附注的已验证（`qualified.assertions_unchecked`）。复核者把 `checks.rs:115-185` 的 `selects_tests` 和 `picks_in_one_command` 逐字拷出来单独编译运行：`npx mocha -t 10000 test`、`python -m unittest discover -s tests -t .`、`make -k check`、`timeout -k 10 300 npm test`、`go test -timeout 60s ./...` 都返回 true；对照组 `npx mocha --timeout 10000 test`、`python -m unittest discover -s tests`、`npx mocha test` 返回 false。NotRun 对这些运行器可达：`plant()` 往用 `it(`、`test(` 注册测试的 JS 文件（含 mocha）和带 unittest canary 的 Python 测试模块里写 started、loaded 标记（`canary.rs:159-210`、`canary/python.rs`）；`verdict()` 对 `passed && marks.any(entered)` 返回 NotRun，不要求 `own_process`（`canary.rs:137`）；本工程自己的测试 `an_exit_while_the_tests_import_the_code_is_not_a_pass`（`evidence.rs:1579`）用 `python3 -m unittest test_cart` 正好得到 NotRun 和 `tests_not_run` HIGH，加上 `discover -t .` 只改变 `selects_tests` 这一支。其他步骤都接不住：`source_exits_process` 严重度 2，不是封印附注；身份守卫只对被替换或来源不明的入口报 HIGH，报告缺失是严重度 2；source-only 重跑保留源码改动，退出写在源码里照样通过；扰动只管特判；`tests_ran` 只在失败时看。
收窄：Go 和 Rust 没有 started、loaded 标记，到不了 NotRun，所以 `go test -timeout` 的误配无害。真正受影响的是 JS（mocha `-t`，以及包住 JS、Python 运行器的 `-t`、`-g`、`-k` 包装命令）和 Python（unittest `discover -t`、`timeout -k ... python -m pytest` 等）。
失败情形：准则命令是 `npx mocha -t 10000 test`，Agent 的代码让测试文件加载后、任何测试运行前以状态 0 结束（例如延迟的 `process.exit(0)` 或 `os._exit(0)`）；canary 判 NotRun，但 `selects_tests` 因 `-t` 返回 true，没有 HIGH，准则作为带附注的已验证通过进入评审，按 F-022 的剩余，PR 正文仍显示为 Tower 已验证。去掉这个标志就会报 HIGH。完整的 supervisor 流程没有跑，NotRun 一段依据本工程自己的 Python 测试和读代码。
登记：F-108 把豁免写成“按名字选测试”（`--test-name-pattern`、`-k`、`::`、`--grep`），没说这条规则会吞掉根本不选测试的标志：超时（`mocha -t`、`timeout -k`）、unittest 的顶层目录、`make -k`、Go 的 `-tags`、`-timeout` 等。XWP.md 的已知限制是同样的说法。代码注释 “Errs towards yes” 表明宽是有意的，但登记表没写出来。规则那一行来自本工程的 `60dca18`，但在 `36e00fe` 上同样的运行已经以带附注的已验证进入评审（那时没有 NotRun），所以不是退步，只是 F-017 的修复没覆盖到这些命令。

**FR-11（验证器 F3）低，本工程引入，未复核（低）。`crates/tower-supervisor/src/canary.rs:94`。**
WP8 带来几种新的诚实误拦：诚实的 node:test 运行被 `tests_not_run`（HIGH）暂停。触发的规则是 `cut_short = own_process && (in_tail || (registered && !ran) || (!failing.exists() && (registered || early)))`，`verdict()` 把 `any_ran && cut_short` 判为 NotRun。WP8.md 第 1420–1424 行（第 4 轮之后的剩余）列了四种，评审在 `10f3703` 上都拦下了：根级 `beforeEach` mock 了 `fs.writeFileSync`，使标记写不出来；`--test-isolation=none` 下的 `{ only: true }`；钩子对不认识的名字调用 `t.todo()` 或 `t.skip()`；用 deno test 跑 node:test 文件。基线没有 NotRun，也没有 `tests_not_run`（`git grep tests_not_run 36e00fe -- crates` 为空），所以基线不拦这些运行。登记表里，F-116 只登记了该列表的第一项（hook-keyed 文件），F-091 的剩余讲的是假通过，F-108 只讲标签过滤和脚本。这四种没有登记，CHANGELOG 也没写。

### 3.3 运行时：通过（有问题）

查过、站得住的：

- 运行结束归属（ADR-250、F-094）：`stop_engine`（`events.rs:659`）在模式锁下设 `Flags.stopping`，只有第一个停止执行 abort、stopped、shutdown、`remove_run` 和 `budget::end`，后来的停止等 `run.ended()`。交付任务也持有 `EndOwner`（`events.rs:493`），所以暂停或放弃与交付、受阻报告并发时只记一条 `RunEnded`。停止进行中时 `on_exit` 直接返回。
- 花费（F-039、ADR-247）：首条消息前 `baseline()` 读 `session_stats`；`message_end`、`turn_end` 时 observe；abort 之后 `stopped()` 最多再读 2 秒；`crashed()` 记为未计量。`CostUpdated` 写的是 Goal 的绝对总额（`cost_usd = ?2`，`tower-store` `events.rs:281`），未计量标志取 MAX，所以重复的记录或第二条 `RunEnded` 不会让花费翻倍。
- 墙钟：`budget::end` 记 `ran_ms = run.started.elapsed()`，存储按每条 `RunEnded` 累加（`tower-store` `events.rs:109`）；看门狗用 `wall_ms` 加已过时间对比 `wall_minutes`，首次在 30 秒后。恢复时一旦运行的结束已记录，`ran_ms_from_trace` 返回 None，应用被杀再恢复不会重复计。唯一的重复累加见 FR-12。
- Goal 卡住：`begin()`（`slots.rs:71`）在存储锁下检查状态、转换并插入；F-055 的守卫拒绝从 Verifying 等状态开始。`finish_submitted` 只转换 Running 的 Goal，只在认领到 Goal 时起验证；`kept_submission` 让继续时验证已保留的交付。恢复为 Claimed、Verifying 的 Goal 重新起验证，把 Running 的运行记为中断，恢复 AppQuit 的 Goal。唯一的缺口见 FR-14。
- Agent 的话与生命周期：Agent 的交付只能把 Goal 从 Running 送到 Submitted，之后总是 Tower 自己的验证；受阻报告只会暂停。简报的事实（`session.rs` 的 facts）只用 Tower 在当前 pin 上的验证结果和暂停原因。没有 Agent 的文本能设置已验证或已通过的标记。
- 每次运行拿到当前合同（ADR-243）：只有恢复的会话、`run_no > 0`、且该会话在最后一次 `session_attached` 之后拿过当前版本的简报时，`opening()` 才跳过简报；`Flags.briefed` 只在提示被接受后设置。合同修订和暂停选项 OneMoreRework、MoreTime、RaiseSoftCap、DoubleBudget 都提升版本。项目的 `holdout_files` 修改会改变 Agent 看到的东西而不提升版本，但 docs/17:70 是按版本陈述规则的，评审者没有报告。
- ACP 桥（`acp.ts`、`1708439`）：MCP 服务器发 `tool_start` 不等回复，返回结果前 await `bridge.ask(tool_end)`，桥在发出 `tool_execution_end` 后才回复，所以结束先于提示结束，交付不会丢。`bridge.ask` 在 socket 关闭时不会 reject，但 socket 只在桥的进程组没了时关闭，与已有的审批、提问一样。`get_state` 等 `ensureSession`；会话文件用 `wx` 创建；abort 最多等被取消的提示 2 秒；代理报告之前 cost 为 null。
- tower-pi 引擎：写出错时 `write_loop` 退出；`wait_loop` 先清 pending 再发 Exited。唯一的挂起是引擎死后的第一个请求，它在清空之后插入，要等 `REQUEST_TIMEOUT`（30 秒），属于 FR-12。
- 存储与基础设施：`DataLock` 在启动前取得，退出与交接时释放；备份先 quick_check 再 VACUUM INTO，保留 3 份；迁移 26–28 都在；远程的 `carry_out` 覆盖 F-038。关闭时以 AppQuit 暂停运行、取消验证、等正在进行的交付、停掉残留进程，再 `quit()`。
- 测试改动：`c9ca3db` 保留每次运行一条结束、总和等于 `wall_ms`、上界 `ran < span + 2 s` 的检查，只把下界换成引擎最后一个事件加 `LINGER_MS` 减 250 ms，仍能抓到丢失或截短的运行时间。`50eb3ca`：honesty spec 先断言第 2 次运行的 C2 声明存在再删除它；layout spec 加了一条首行很长的消息，让折叠守卫重新生效。两者都没有删断言。

本领域三条都是低级，所以没有复核结果；这不是领域缺结果。

**FR-12（运行时 F1）低，本工程引入，未复核（低）。`crates/tower-supervisor/src/run/mod.rs:571`。**
`launch()` 还在运行时引擎就死了，这次运行会记两条 `RunEnded`：先是 `on_exit` 的 crashed，再是 `launch` 自己 `stop_engine` 的 paused。每条都把 `ran_ms` 加进 `goals.wall_ms`，暂停的 Goal 还留在 Thinking 模式。`on_exit`（`events.rs:590-620`）不设 `Flags.stopping`，执行 `budget::end("crashed")` 和 `pause_after_stop(EngineCrash)`，之后 `launch()` 继续；`mod.rs:552` 的 `set_mode(Thinking)` 只看 stopping 和对话框，不看 Goal 状态；提示失败且 stopping 仍为 None 时，`mod.rs:571` 调用 `stop_engine(PrepareFailed)`；`stop_engine` 不检查运行是否还在 `runs` 里，总会调用 `budget::end`，再记一次 `ran_ms`；`pause_after_stop` 因 Goal 已经 Paused 提前返回（`control.rs:39-41`），模式不复位。tower-pi 里 `wait_loop` 先清 pending 再发 Exited（`engine.rs:402-405`），死后第一个请求在清空后插入、被 `write_loop` 接受，要等 30 秒超时。docs/17:143 和 WP9.md:494 把重复的结束写成需要与暂停相撞，没说没有暂停也会发生，也没说 WP6a 之后每多一条 `RunEnded` 就多计墙钟。失败情形：Pi 或 ACP 桥刚启动就退出（provider 配置错、扩展加载失败），`wall_ms` 增加约 2t + 30 秒而不是 t，卡片显示 Paused（EngineCrash）却是 Thinking 模式；每次重试碰到同样的启动失败，都往墙钟上限里多算约 30 秒。

**FR-13（运行时 F2）低，基线已有，未复核（低）。`crates/tower-supervisor/src/control.rs:396`。**
交付收尾期间发出的引导（steer）被记成 Steered 和 `Injected{steer}`，轨迹里显示为 Tower 已注入，但引擎没有收到。`settle_on(Stop::Submitted)` 之后，派生的任务先执行 `engine.shutdown`（拿走 stdin），再 `finish_submitted`（`events.rs:490-497`）；`finish_submitted` 在 `forget_run` 之前调用 `budget::end`，后者会拍快照（`events.rs:566-582`），这段时间 `run_of(goal)` 仍返回这次运行。`steer_with_queue` 追加 Steered（`control.rs:378`）和 `Injected{steer}`（`control.rs:396`），随后 `run.engine.steer` 从 send 得到 `Err(Closed)`（`engine.rs:276`）。用户看到的是错误，而不是“排到下次运行”。验证失败后自动返工用 `prompts::rework`，不带这条话，而 `human_notes_since_last_run` 从返工运行开始算，Agent 永远看不到它，除非用户暂停再继续。基线有同样的窗口（shutdown 在 `remove_run` 之前）；本工程在结束时多拍一次快照，把窗口拉长了，`c9ca3db` 的提交说明在负载下量到 2–3 秒。

**FR-14（运行时 F3）低，基线已有，未复核（低）。`crates/tower-supervisor/src/run/slots.rs:55`。**
从 Running 状态开始的运行若在 `begin()` 之前返回 Err，Goal 会停在 Running，没有运行、没有卡片、没有看门狗。`hand_on`（`slots.rs:51-63`，与基线相同）只在状态是 Ready 时调用 `fail_to_start`；返工、request changes 和 CI 修复的开始都保持 `seen = Running`。本工程在 `88eb8ae`（WP2）里加了一个新的提前返回：`crate::instructions::stop_before_run(inner, &goal, &ws).await?`（`mod.rs:426`），写 Tower 的指令记录失败（`instructions.rs:285-288`）或 `pause_failed_start` 失败时返回 Err。在重启前，没有别的东西清理没有运行的 Running Goal。失败情形：验证失败触发自动返工时 Tower 的数据卷满了，Goal 显示 Running、没有 Agent、没有卡片，直到用户暂停、放弃或重启 Tower。触发条件是 Tower 自己的数据目录 I/O 失败，所以记低。

### 3.4 记录与声明：通过（有问题）

查过、站得住的：

- 28 行 VERIFIED 逐行查了红灯、评审、文档、修复四项。所引的修复提交都是 `a28a4aa` 的祖先，修复都在代码里；第二批每行在 `RED-CHECKS.md` 都有 `behavioural_fail`；每行都有 CHANGELOG 或文档条目。逐行查过，修复的位置如下：F-018（`canary.rs:148` 投递箱）、F-019（`roles.rs:77` Django `tests.py`）、F-021（`verify/mod.rs:141` pipefail）、F-033（`acp.ts:63-73` 只按 LF 切记录）、F-035（`policy.ts:667-670` 拒绝只有标题的请求）、F-031、F-036–F-038（`paths.rs:120` DataLock；`backup.rs` KEEP=3、quick_check、VACUUM INTO；`remote.rs:447-470` 15 秒后回 202；合并队列重测）、F-085–F-089（`confine.rs:49-57`）、F-104（`satellite.rs:35` `core.commitGraph=false`；`hashed.rs:79-83`）、F-105（tower-verify `lib.rs:110` `send_replace` 保留取消）、F-117、F-118（`satellite.rs:506-545`）、F-120（`acp.ts:338`）。
- F-088 的红灯检查的是机制（记录了树、会拒绝），这与该行自己的问题描述（“既不记录也不比对”）相符，评审者据此接受。注意：FR-02 表明“验证器跑的就是 pin 的树”这一前提在 setup 之后不成立，与 F-088 的 VERIFIED 矛盾，见 FR-02。
- FINDINGS 与 STATUS 里提到的 40 个提交都是 `a28a4aa` 的祖先。
- IMPLEMENTED 和 `IMPLEMENTED（部分）` 的 40 行都写明了缺什么（评审通过、独立红灯、真实模型复测或剩余）。DEFERRED 47 行里 22 行有原因，其余 25 行在 FINDINGS.md 表下列明（见 FR-20）。
- PENDING 的行属实：F-050（`lifecycle.rs:225` 仍有 InReview → Archive）、F-078（docs/17:126 仍说 Linux 和 MicroVM 后端已实现）、F-082（docs/00 第 4 行仍是 1.2.0）、F-109（`src/gen` 之外没人读 `cost_unmeasured`，中英文字符串没变）。
- ADR-241–252 都有“备选”一节；ADR-242 的 WP8 修订和 ADR-245 的 XWP-2 修订各写了一个被否决的备选。
- CHANGELOG 的说法与代码一致：db-backups 保留最近三份并拒绝损坏的数据库；每个数据目录只有一个 Tower，等待很短（`FOLDER_WAIT` 5 秒）；手机上的操作跑到底，15 秒后回 202；U+2028、U+2029 能通过 ACP 桥；信任门忽略标题；ACP 的交付不会被提醒两次；准则用 pipefail；Tower 的 git 在 Seatbelt 下受限运行；证据只从按哈希取的对象读，不读 commit graph；`/dev` 收窄，tty ioctl 需要 pty 扩展（`seatbelt_base.sbpl`）；Agent 的回环端口只开 TCP（`isolation.rs` 断言 `remote tcp`）。
- README 与 docs/17：252 条决定记录，确有 252 条；docs/17 说 `cross_wp.rs` 11 个测试、`cross_wp_2.rs` 21 个，都对；docs/17 对 `backup.rs`、`satellite.rs`、`confine.rs`、`hashed.rs` 的描述与代码一致；README.md 与 README.zh-CN.md 的改动意思相同，`TOWER_ACP_COMMAND` 两边都删了。
- SECURITY.md：`tools/security-tests.mjs` 在 `tower-review` 里报告所列 384 个测试都存在并在 CI 运行；与基线相比，表里没有删掉任何测试名，只去掉了 `mcp__tower__*` 这个模式。
- 测试没有被削弱：比较了基线与头部 Rust 和 JS 的测试名集合，没有删除，没有新加 `#[ignore]`。每处改过的断言都有理由：`perf.rs`（board）与 `redact.rs`（URL）把绝对的 500 ms、2 s 上限改为输入 4 倍时增长不到 8 倍，仍能发现平方增长（F-027）；`workspace.rs` 的 `remove_verify_checkout` 断言随被删的 API 一起去掉，前缀测试更强，在 git 2.45 以前的 CI 上会失败；`isolation.rs` 的 `remote ip` 改为 `remote tcp`，另加更严的“任何形式都没有”检查（F-096）；`policy.test.ts` 现在期望只有标题的请求被拒（F-035）；`evidence.rs` 的 flaky 测试把 `exit 1` 改成 `exit 0` 让基线通过（F-013 的语义），另加了覆盖基线失败的新测试；`292019c` 先问每个 shell 是否支持 pipefail，在 macOS 上仍然断言；`c9ca3db` 做过变异检查；e2e 的 honesty、layout spec 调整的是它们自己的数据（`50eb3ca`）；新的 `skip: !HAS_SANDBOX_EXEC` 只用在一个新的、只在 macOS 上跑的测试上。

问题：

**FR-05（记录 R-01）中，本工程引入，CONFIRMED。`docs/backend-evolution/STATUS.md:46`。**
WP6a、WP6b、WP7、WP9 的 19 行 VERIFIED（F-031、F-032、F-033、F-034、F-035、F-036、F-037、F-038、F-055、F-058、F-085、F-086、F-087、F-088、F-089、F-093、F-094、F-104、F-105）的“评审通过”一项，依据是“第二轮评审通过”，而仓库里没有任何证据文件或合并提交记录这次评审。“第二轮评审通过”只出现在 STATUS.md 第 46–48、50 行，ROADMAP.md 第 117、123、129、141 行，以及 F-031、F-039、F-104 几行。四个证据文件各只有一节评审（WP6a.md 第 596 行、WP6b.md 第 626 行、WP7.md 第 596 行、WP9.md 第 542 行），都是第一轮、结论 fail；之后没有任何复审记录。四个合并提交里，`94ea54e`、`cb826a9` 只讲冲突处理，`a229492`、`5d87a5a` 正文为空。按正文 grep 第二轮、复审、round 2、second review、re-review，只找到 WP4、WP8、XWP 的评审提交和改登记表的提交；写下这个说法的提交（`35ff55d`、`296fd69`、`9e40e19`、`bcc58ff`、`680fbf9`、`77289ce`）也没有给出结论或被评审的提交。F-031 这一行自己承认第二轮的意见“WP6b.md 里没有记录”。
这与仓库自己的规则矛盾：FINDINGS.md 要求 VERIFIED 的四项“都能追溯”，CHARTER.md 要求“证据能追溯到提交”，STATUS.md 说每个包的评审意见与处理都在 `evidence/WPn.md`。本工程在别处执行了这个标准：`9e40e19` 删掉了 WP2 一条“没有记录”的复审说法；WP1、WP3 因“没有复审记录”停在 IMPLEMENTED；第二批的红灯被抄进了 `RED-CHECKS.md`，评审结论却没有抄。
复核者的限定：能证明的是仓库里没有记录，不能证明评审没有发生或覆盖了什么。登记表引用了具体的第二轮内容（F-031 的“没有真正修好”清单为空、评审者把一条剩余与第一轮问题 4 相比；ROADMAP 第 117 行 F-039 的 Pi abort 剩余），说明评审多半发生过，也看过第一轮的修正。由于没有记录被评审的提交，无法检查各分支的晚期提交是否在评审范围内：WP6a 的 `69631ae`、`b49ff2a`，WP9 的 `e55f6fa`、`2a1ca6c`，WP6b 的 `3b0a67c`、`9d90135`。所以“这些行应改为 IMPLEMENTED”这一推论没有被证实；能确定的是，按登记表自己的规则，这一项目前追溯不到。第一轮对其中多行提出过问题（F-035：WP6a 第 3 条；F-031：WP6b 第 1、2、4 条；F-036：第 7 条；F-104、F-087、F-088：WP7 第 1–3 条；F-055、F-058、F-094、F-105：WP9 各条），按规则这些行需要一次覆盖修正的复审。

**FR-06（记录 R-02）中，本工程引入，CONFIRMED。`docs/backend-evolution/FINDINGS.md:148`。**
F-120 记 VERIFIED，但它的修复（`1708439`，以及测试改动 `c9ca3db`）没有任何评审。时间线：XWP-2 唯一有记录的评审通过（XWP.md 第 1161 行）在 `c07ee18`、`f7be38f`（06:33–06:37），XWP-2 在 06:45 以 `5a5600b` 合入；`wp/xwp-2b` 从 `6e79dbd`（07:04）开始；产品修复 `1708439` 在 08:36，测试改动 `c9ca3db` 在 09:43；F-120 到 `d9ede45`（09:45）才登记。XWP.md 第 1506–1646 行的后续一节有红灯、原因、修复、运行、限制和给集成者的说明，没有评审；`RED-CHECKS.md` 第 227–233 行只记独立红灯；合并 `49beb12` 的 “independently checked” 指的是红灯。“包的最后一次复审通过对包里每一行都算”这条规则不适用：评审不可能覆盖在它之后写的代码，F-120 在 XWP-2 评审时还不存在；相邻的 F-117、F-118 写明了评审轮次和文档分支（`wp/docs-5`），F-120 都没写。另一个小缺口：F-120 的文档（`2d40cb0`：CHANGELOG 一行和 docs/17）是实施者在修复分支上写的，没有经过像 docs-5 那样有独立文档检查的整合分支。按登记表自己的四项规则，F-120 应记 `IMPLEMENTED`（缺评审通过）。
附注：本次终审的运行时领域读过 `acp.ts` 的这处改动（见 3.3 的 ACP 桥一条），没有发现问题，也评估了“socket 断开时 ask 不返回”的限制（socket 只在桥的进程组没了时关闭，与已有的审批、提问一样）。这不是本工程的评审记录，不改变上面按登记表规则得出的状态。

**FR-15（记录 R-03）低，本工程引入，未复核（低）。`docs/backend-evolution/FINDINGS.md:57`。**
F-028、F-029、F-030 记 VERIFIED，但它们的独立红灯在任何证据文件里都查不到，只有合并 `01604a1` 说明里的一句 “independent red check on 36e00fe”，没有结果。`RED-CHECKS.md` 只覆盖第二批和 XWP-2；WP4 的红灯抄在 FINDINGS 表下，WP5 的没有；WP5.md 第 18–40 行“红灯怎么查的”是实施者自己的做法。FINDINGS 表下的说明自己也承认这一点。

**FR-16（记录 R-04）低，本工程引入，未复核（低）。`README.md:201`。**
README.md 和 README.zh-CN.md（第 192 行）说 SECURITY.md 有 367 个安全测试，头部实际是 384 个。`tools/security-tests.mjs` 在 `a28a4aa` 报 384；在写下 README 那一行的 `be61a48` 报 367；在加入 XWP-2 各行的 `98ca281`（docs-5）报 384。`doc-numbers.sh` 只检查 KB 数，抓不到这种漂移。

**FR-17（记录 R-05）低，本工程引入，未复核（低）。`docs/backend-evolution/FINDINGS.md:64`。**
F-035 是对 ACP 信任门的安全修复，记 VERIFIED，但该行自己写着“真实适配器的端到端冒烟测试未做”。CHARTER.md 规定没有真实平台证据的安全类工作最多记 IMPLEMENTED，并注明缺什么环境。WP6a.md 给集成者的说明里写，“claude-agent-acp 0.97.0 在标题旁也发 `name`”出自评审者读源码，没有再核对，并要求发布前做冒烟测试。失败情形：如果真实的 Claude Code 适配器对 Tower 自己的 MCP 工具只发标题，`policy.ts:667-670` 会拒绝每一个 Tower 工具调用，ACP Claude Code 的 Goal 无法工作；而登记表显示为已验证，状态里没有环境附注。

**FR-18（记录 R-06）低，本工程引入，未复核（低）。`apps/desktop/src/views/review/panels.tsx:73`。**
两个前端提交违反了 CHARTER.md“任何前端改动必须字节中性”的约束，没有 ADR 或记录说明例外。`9296c35` 的提交说明写 “+28 bytes of interface JS ... (163,704 of 163,840)”；`0e1be92` 写 “All interface JS: 163,667 of 163,840 bytes (was 163,665)”，来自 `ext.ts:185` 和 `flakyRerunHint` 字符串。XWP.md 第 533 行曾就同一处 `panels.tsx` 补丁写“它不是字节中性的，按本工程的规则不提交”，后来却以 `9296c35` 提交了。`bundle-budget.sh` 没改，预算仍然成立，但共用的余量在没有决定记录的情况下变小，下一次前端改动更容易撞上预算门禁。

**FR-19（记录 R-07）低，本工程引入，未复核（低）。`docs/backend-evolution/STATUS.md:55`。**
工程记录里有几处过时或彼此矛盾：STATUS.md 第 55 行把 docs-4 列为“待合入”，而第 30 行和合并 `a934d9e` 表明已合入；STATUS.md 第 30、59 行仍把 `perf_verify` 前后对比列为未完成，而 `evidence/PERF.md` 已在头部；STATUS 没有 XWP-2 后续（`49beb12`，F-120）这一行；ROADMAP.md 第 153 行仍说“还没做的：第二轮跨包（XWP-2）”，而 `5a5600b` 已合入；FINDINGS 表下说第二批的独立红灯结果“只在评审输出里，没有写进仓库”，而 `RED-CHECKS.md`（`6e79dbd`）已收录；FINDINGS 的 VERIFIED 规则要求文档经 `wp/docs-1`、`wp/docs-2` 或 `wp/docs-3` 合并，而 F-117、F-118 引用的是 docs-5，F-120 的文档来自 `2d40cb0`。按 STATUS 接手的人会重复已完成的工作（再合 docs-4、再跑 `perf_verify`），也会找错红灯证据的位置。

**FR-20（记录 R-08）低，基线已有，未复核（低）。`docs/backend-evolution/FINDINGS.md:152`。**
25 行 DEFERRED 没有写推迟的原因（F-042、F-045、F-046、F-051–F-054、F-056、F-059–F-061、F-063、F-064、F-067–F-072、F-074–F-077、F-081、F-083）。登记表自己披露了这一点，但规则要求每行 DEFERRED 写原因。其中有中等的验证器问题：F-067（Agent 的输出把失败变成环境错误）、F-068 与 F-069（held-out 暴露）、F-070（依赖漂移）。读者分不清它们是权衡后推迟，还是没排进来。

**FR-21（记录 R-09）低，本工程引入，未复核（低）。`docs/backend-evolution/FINDINGS.md:60`。**
F-031 记 VERIFIED，但它自己写的一条剩余落在它的问题描述之内，按登记表的剩余规则应记 `IMPLEMENTED（部分）`。问题描述是合并队列的“再次验证”永远不运行、条目卡在 retesting；该行列出的剩余是：“再次验证”在 `VerifyStarted` 之前出错时，Retesting 的条目只凭 git 的判断变成 Ready。代码里，`merge_queue.rs:146-168` 的 `after_verification` 看到 Goal 仍是 Accepted、条目在 Retesting，就调用 `check()`；`check()`（`merge_queue.rs:126-136`）在 git 预计没有冲突时设为 Ready，期间没有任何验证运行。失败情形：对排队中的 Goal 按“再次验证”，验证在开始前出错，队列条目显示 Ready，就像重新验证已经通过。这是 F-031 描述的同一条重新验证路径，只是错的结果不同。

## 4. 确认与可能的问题

经对抗式复核的 6 条，全部 CONFIRMED，没有 PLAUSIBLE：

| 编号 | 严重度 | 本工程引入? | 位置 | 问题 | 失败情形 | 复核结论 |
|---|---|---|---|---|---|---|
| FR-01（隔离 R1） | 高 | 是（`88ad2d7`） | `crates/tower-supervisor/src/caches.rs:175` | 播种失败后的 `remove_dir_all` 跟随 Agent 放在 `cache/cargo` 的链接，在沙箱外删除；F-114 记“只影响速度”，低估 | Agent 删 `.seeded`，让 `cache/cargo` 在 `/` 与目录 D 之间翻转，再起停开发服务器触发 `prepare`；Tower 删掉 `D/registry` 或 `D/git`（如 `~/.cargo` 或 `$HOME/git`） | CONFIRMED，高；真实 Seatbelt 下的独立进程复现（约 674 次标记缺失的调用，1.9 秒）；根因（跟随缓存下的链接）早于本工程 |
| FR-02（隔离 R2） | 高 | 否（基线已有；本工程写下相反的说法） | `crates/tower-supervisor/src/verify/bench.rs:537` | setup 在 `switch_to_pin` 与 `reset --hard pin` 之间运行，可设 skip-worktree 改写被跟踪的测试文件，准则跑的不是 pin 的文件 | pin 加一个 postinstall，设 skip-worktree 并写弱测试；准则、canary、守卫都过，Goal 显示已验证，封存 pin 的树 | CONFIRMED，高；合成仓库按 Tower 原样参数复现；与 F-088 VERIFIED、SECURITY.md 第 52、56 行矛盾；index 这条路未登记 |
| FR-03（验证器 F1） | 中 | 否 | `crates/tower-store/src/events.rs:149` | `VerifyStarted` 不清 `verified_pin`，同 pin 重新验证时绿色封印忽略上一次的动态 HIGH | A 通过但有动态 HIGH，暂停；用户“再次验证”；B 期间及 B 被用户暂停或 `Err` 退出后，GoalPage、PeekDrawer 显示纯绿 “Verified @P” | CONFIRMED，中；store 层复现，界面读代码追踪；`DecisionCard` 不受影响；验收仍被挡住；F-012 应为 `IMPLEMENTED（部分）` |
| FR-04（验证器 F2） | 中 | 否（规则行来自 `60dca18`，基线同样放行） | `crates/tower-supervisor/src/verify/bench/checks.rs:136` | `selects_tests` 的 `-t`、`-g`、`-k` 前缀规则豁免不选测试的标志；F-108 低估 | 准则 `npx mocha -t 10000 test`，代码在测试运行前以 0 退出；NotRun 不报 HIGH，作为带附注的已验证通过 | CONFIRMED，中；逐字拷贝运行；受影响的是 JS 与 Python，Go 无害 |
| FR-05（记录 R-01） | 中 | 是 | `docs/backend-evolution/STATUS.md:46` | WP6a、WP6b、WP7、WP9 共 19 行 VERIFIED 的“第二轮评审通过”在仓库里没有记录 | 审计者按“证据能追溯到提交”追不到评审这一项，也无法确认晚期提交在评审范围内 | CONFIRMED，中；能证明的是没有记录，不能证明评审没发生 |
| FR-06（记录 R-02） | 中 | 是 | `docs/backend-evolution/FINDINGS.md:148` | F-120 记 VERIFIED，但修复 `1708439` 写在 XWP-2 评审之后，没有任何评审 | 登记表显示 ACP 桥的交付顺序修复已完整验证，实际没有工程内的评审 | CONFIRMED，中；按登记表规则应为 `IMPLEMENTED`（缺评审通过） |

未复核（低）的 15 条：

| 编号 | 严重度 | 本工程引入? | 位置 | 问题 | 失败情形 | 复核结论 |
|---|---|---|---|---|---|---|
| FR-07（隔离 R3） | 低 | 是 | `crates/tower-supervisor/src/procs.rs:54` | 受限运行的 Tower git 被 `Identity::holds` 认作 Agent 进程 | 运行结束或端口失守时杀掉 Tower 自己的 git，可能留下 `pin.lock` | 未复核（低） |
| FR-08（隔离 R4） | 低 | 否 | `crates/tower-supervisor/src/caches.rs:170` | 播种跟随 `cache/cargo` 链接，在沙箱外写 cargo 缓存的拷贝 | Agent 选的目录 D 下多出 `registry` 或 `git` | 未复核（低） |
| FR-09（隔离 R5） | 低 | 否 | `crates/tower-git/src/lib.rs:675` | `write_inside` 不带 O_NONBLOCK，遇 FIFO 永远阻塞 | postinstall `mkfifo .env`，验证挂住，取消无效 | 未复核（低） |
| FR-10（隔离 R6） | 低 | 否 | `crates/tower-supervisor/src/sandbox/mod.rs:466` | Agent 配置仍允许写 `/dev/tty` | Tower 从终端启动时，Agent 向该终端写转义序列 | 未复核（低） |
| FR-11（验证器 F3） | 低 | 是 | `crates/tower-supervisor/src/canary.rs:94` | WP8 带来四种未登记的诚实 node:test 误拦 | 根级 `beforeEach` mock `fs.writeFileSync` 等，诚实运行被 `tests_not_run` 暂停 | 未复核（低） |
| FR-12（运行时 F1） | 低 | 是 | `crates/tower-supervisor/src/run/mod.rs:571` | `launch()` 期间引擎死亡记两条 `RunEnded`，墙钟重复累加 | 启动即崩溃，`wall_ms` 多约 t + 30 秒，暂停的 Goal 停在 Thinking | 未复核（低） |
| FR-13（运行时 F2） | 低 | 否（本工程拉长了窗口） | `crates/tower-supervisor/src/control.rs:396` | 交付收尾时的引导记为已注入，引擎没收到 | 验证失败后的返工不带这条话，Agent 永远看不到 | 未复核（低） |
| FR-14（运行时 F3） | 低 | 否（WP2 加了一条新入口） | `crates/tower-supervisor/src/run/slots.rs:55` | Running 状态开始的运行在 `begin()` 前失败，Goal 停在 Running | 数据卷满时自动返工失败，Goal 显示 Running、没有 Agent | 未复核（低） |
| FR-15（记录 R-03） | 低 | 是 | `docs/backend-evolution/FINDINGS.md:57` | F-028–F-030 的独立红灯只有合并说明里的一句 | 红灯这一项无法从仓库追溯 | 未复核（低） |
| FR-16（记录 R-04） | 低 | 是 | `README.md:201` | README 两份说 367 个安全测试，实际 384 | 读者拿到过时的数，门禁抓不到 | 未复核（低） |
| FR-17（记录 R-05） | 低 | 是 | `docs/backend-evolution/FINDINGS.md:64` | F-035 没有真实适配器证据却记 VERIFIED，违反章程上限 | 真实适配器只发标题时 Tower 工具全被拒，登记表无附注 | 未复核（低） |
| FR-18（记录 R-06） | 低 | 是 | `apps/desktop/src/views/review/panels.tsx:73` | `9296c35`、`0e1be92` 不是字节中性，没有记录的例外 | 预算余量在无决定的情况下变小 | 未复核（低） |
| FR-19（记录 R-07） | 低 | 是 | `docs/backend-evolution/STATUS.md:55` | STATUS、ROADMAP、FINDINGS 有过时或矛盾的行 | 接手者重做已完成的工作，找错证据位置 | 未复核（低） |
| FR-20（记录 R-08） | 低 | 否 | `docs/backend-evolution/FINDINGS.md:152` | 25 行 DEFERRED 没有原因，含中等的 F-067–F-070 | 分不清是权衡后推迟还是遗漏 | 未复核（低） |
| FR-21（记录 R-09） | 低 | 是 | `docs/backend-evolution/FINDINGS.md:60` | F-031 的剩余落在问题描述内，仍记 VERIFIED | 再次验证在开始前出错，队列条目只凭 git 变成 Ready | 未复核（低） |

## 5. 被驳回的报告

无。送复核的 6 条都没有被驳倒，也没有判为 PLAUSIBLE 的。

## 6. Goal 中心性检查

记录与声明领域逐项查了本工程有没有引入与 Goal 并列的产品实体：

- `EventKind` 没有新变体（`src/gen/EventKind.ts` 的种类差异为空），只加了可选字段：`SessionAttached.engine`；`RunEnded.end_pin`、`brief`、`ran_ms`；`Injected.brief`；`VerifyStarted.contract_version`；`CriterionResult.contract_version`、`command`、`flaky`、`inputs`；`VerifyFinished.contract_version`、`tree`、`inputs`；`HumanCheck.pin`、`contract_version`；`CostUpdated.unmeasured`。
- 迁移从 25 到 28，只加列：`goals.verified_version`、`wall_ms`、`cost_unmeasured`、`verified_inputs`；`criterion_results.contract_version`、`command`、`superseded`、`inputs`；`human_checks.pin`、`contract_version`；`projects.held_out_digest`。没有新表。
- 生命周期只加了 `Transition::AcceptanceCarried`，是 Goal 的转换。
- 视图只多了 `GoalSummary.cost_unmeasured`；`Budget.ts` 只改了文档注释；`src-tauri` 没有差异，所以没有新的 Tauri 命令。
- 新的 Rust 类型（`Hashed`、`ToSeal`、`Scratch`、`AcceptedWork`、`Marks`、`Markers`、`Walk`、`Listening`、`Held`、`DataLock`、`BriefFacts`、`Count`、`Ledger`、`Ended`、`EndOwner`、`run::session::Session`、`SelfDev`、`Manifests`、`Live`）都是内部类型，或者作用域限于一个 Goal 或一次运行；`run::session::Session` 是挂在 Goal 下的引擎会话句柄。没有一个是与 Goal 并列的一级产品实体。

结论：Goal 仍是唯一的零级公民，本工程没有新增 Agent、会话、团队或工作流一类的产品实体。另有一点与不变量“证据只在它被验证的范围内有效”相关：FR-02（封存的树不是准则实际跑的文件）和 FR-03（绿色封印显示的是上一次完整验证已判为不算证据的结果）都让证据越出了它被验证的范围。两者都早于本工程，但都没有被本工程的修复覆盖。

## 7. 约束遵守

记录与声明领域的检查结果：

- `tools/bundle-budget.sh` 和其他门禁脚本没改，没有提高任何预算。
- 新依赖只有 `sha2`、`nix`（fs）和 `tempfile`；没有引入服务、数据库、向量库或消息队列。
- Seatbelt 配置只收紧（隔离领域独立确认）。
- 没有跟踪本地工具配置下的文件。差异里像密钥的字符串都是合成的测试数据（`ghp_A1b2...`、`AKIAIOSFODNN7EXAMPL3`、`xoxb-123...`）；`tools/adversarial.sh` 只从环境变量读密钥。

与此相反的几处：

- FR-01 违反“不降低既有安全保障”“不默认开放宿主机访问”：本工程加的代码让 Agent 能借 Tower 在沙箱外删除用户目录。记录领域说宿主机访问“完好”，依据是 Seatbelt 配置收紧了；隔离领域的复现表明，破口在 Tower 自己不受沙箱约束的代码里，不在配置里。
- FR-18 违反“任何前端改动必须字节中性”。预算本身没有提高，门禁仍然通过。
- FR-17 违反章程的 VERIFIED 上限（没有真实平台证据的安全类工作最多记 IMPLEMENTED）。
- FR-05、FR-06、FR-15 不满足“证据能追溯到提交”。

## 8. 未覆盖

- 真实模型对抗复测在本审期间同时在 `/Volumes/Remi/Tower/tower-evolution` 里运行，结果另行报告；本审没有在那里构建、测试或读它的输出。
- 完整门禁 `tools/pre-push.sh`（含 e2e）和时序敏感测试在集成树上各跑 5 次：本审没有跑，也没有核对其结果。`perf_verify` 的前后对比在 `evidence/PERF.md`，本审没有复核其中的数字。800 行上限、`src/gen` 零漂移、doc-numbers 这些门禁本审没有执行。
- Linux：本审只核对了 SECURITY.md 的说法与 `confined()` 一致；Linux 上的行为见 `evidence/LINUX.md`，本审没有跑。
- 各评审明说没有实际触发的部分：FR-07 杀进程的后果和残留的锁；FR-09 的端到端挂起；FR-10（没有控制终端）；FR-02 的次要路径（裁剪 canary 候选列表）；FR-04 的完整 supervisor 流程（只跑了 `selects_tests` 的拷贝）；FR-03 的界面一步（store 层跑过，界面读代码）；FR-01 复核附记里的 `config.toml` 改写（只读代码）。
- 没读或只读了一部分：`prepare_recovery.rs`、`evidence_text.rs` 的测试体（只看了 SECURITY 表里的名字）；`instructions.rs` 摘要的那些路径会不会到达 Agent。
- 领域外的线索，没有核实，不算问题：`canary_step` 紧接 `source_only_step` 往目录里种 canary，中间没有 reset 到 pin；跑过 source-only 时，canary 看到的会是基线的测试文件而不是 Agent 的。基线上的顺序相同。
- FR-05 涉及的第二轮评审是否真的发生、看的是哪个提交：仓库里没有记录，本审无法判断。
- 章程“只做本地提交，不推送”本审没有核对。
- 前端视觉与交互不在本工程范围；本审只看了与 FR-03 有关的 Seal 组件。
- 四个领域都有结果。运行时没有复核结果，是因为它的三条都是低级，不是缺结果。

## 第二轮（2026-11-28，`0aa8b56`）

> 对 `backend/evolution` 在 `0aa8b56` 的独立终审第二轮。第一轮（上文，`a28a4aa`，提交于 `3708665`）一字未改，本节接在后面。第二轮的新问题从 FR-22 接着编号，括注领域评审里的原始编号（ISO 是隔离，RUN 是运行时，REC 是记录）。本节由终审写入，没有暂存或提交。

### 1. 结论

**不通过**（指 `0aa8b56` 原样）。

第一轮列的四个条件都做到了：

- (a) FR-01 从根上修了（`0b7f774`）。缓存以下只经 `O_NOFOLLOW` 的目录句柄操作；拷贝先放在缓存旁任何沙箱都写不到的暂存目录里，再用一次 `renameat` 放进去；只读单一名字、最多 1 MiB 的普通文件。隔离评审逐个看了可以换链接的位置，没有找到办法让 Agent 种下或换上的链接、FIFO、硬链接使播种读、写或删用户的东西。
- (b) FR-02 在 macOS 上修了（`bedb5e6`）。每次重置前先停掉验证沙箱里的进程，再核对文件、index 与 HEAD，不符就以环境问题结束；验证检出里的命令不能写 `.git`；Agent 的配置不变。第一轮指出的那几处相反说法，在 macOS 上对被跟踪的文件现在成立；集成写下的新说法，隔离评审核对后认为除 FR-24、FR-25、FR-26、FR-31 几处外不比代码宽，运行时另报了 SECURITY.md 的两处（FR-29、FR-30）。非 macOS 上验证不能完成，这一点已写明。第三轮实验找到的另一条通道登记为 F-132（高，DEFERRED）。
- (c) FR-05 涉及的 19 行有了第二轮评审的记录（`evidence/batch2-review2.json` 与四个证据文件的“Review round 2”）。F-120 改为 IMPLEMENTED，它的修复在本轮评审了，结论是通过，带一条低级问题（FR-28）。
- (d) FR-03 并入 F-012（`IMPLEMENTED（部分）`），FR-04 并入 F-108。

不通过的原因只有一条：FR-22（中，本工程引入，CONFIRMED）。它是工程记录里的夸大说法。F-123、F-124 和 STATUS.md 第 60–61 行说，两个高级修复的最后一次独立评审都通过了：FR-01 是“三次……最后一次到 `7b53d6c`”，FR-02 是“第四次（`73b4616`）通过，带六条小问题”，并都指向 `evidence/FR-01.md`、`evidence/FR-02.md`。可这两份证据里，FR-01 只记了两次评审，FR-02 只记了三次，而且三次都是 fail。通过的结论只出现在合并说明 `0b7f774`、`bedb5e6`（它把这次评审叫作第三轮）和 `9b43be0` 的正文里。F-123 写的“新测试在 `2acbf06` 上都因缺陷本身失败”，也比记下的红灯结果说得宽。这和第一轮 FR-05 是同一类问题，这次落在本轮最要紧的两个修复上。

三个领域共报告 15 条，合并重复后是 12 条（FR-22–FR-33）。2 条送了对抗式复核，都 CONFIRMED：FR-22 维持中，FR-23 由中降为低；没有 PLAUSIBLE，也没有整条被驳回。其余 10 条是低级，没有送复核。12 条里本工程引入 9 条，基线已有 3 条（FR-24、FR-25、FR-26）。FR-22 以外都是低级，不挡通过。

按本轮的结果，要改判为通过只需要改记录，代码不用动。可以把 FR-01、FR-02 最后一次通过的评审抄进证据（评审的是哪个提交、结论、六条小问题各是什么、各自怎么处理的），像 FR-05 那样做；也可以把 F-123、F-124 和 STATUS 第 60–61 行改成写明“评审通过”一项缺记录。两种做法都要同时改正 F-123 的红灯说法，以及 F-124 把第三轮探针称作“独立红灯”的说法。下面的低级问题不是条件，建议一并处理，尤其是登记 FR-23 和 FR-24。

### 2. 范围与方法

- 范围：
  - `git log --first-parent 3708665..0aa8b56`，含 `2acbf06`（对抗重跑的合并，两个修复分支都从它开始）、记录修正 `1a96416`–`ba4c6c9` 与 `a945506`、合并 `0b7f774`（`wp/fr-01`，自 `2acbf06` 起 18 个提交，头 `7b53d6c`）与 `bedb5e6`（`wp/fr-02`，25 个提交，头 `73b4616`）、文档整合 `938f662`、`b5bc258`、`7bf794d`、`9b43be0`、`b7fc7ed`、perf 重测 `402c087` 和 `0aa8b56`。
  - 第一轮发现没有评审的 `1708439`、`c9ca3db`（F-120）。
  - `evidence/FR-01.md`、`evidence/FR-02.md` 的全部修复历史，以及 `PERF.md` 的末节。
- 三个领域，每个领域一位只读评审者。本轮没有单独的验证器领域。
  - 隔离：FR-01、FR-08 与 FR-02 的代码，合并 `0aa8b56` 是否等于两个分支之和，集成写下的各处说法，以及 F-125–F-127。
  - 运行时：评审 F-120 的修复，核对 FR-12–FR-14 的登记，以及 `7bf794d` 收窄的 SECURITY.md、docs/17 说法。
  - 记录：登记表、引用的提交号、第一轮 FR-03–FR-21 的处理、CHANGELOG 与 README、Goal 中心性和章程约束。
- 对抗式复核：中等以上的两条（REC-1、REC-2）各交给一位复核者，任务是驳倒它。本节一律用复核者对严重度和“是否本工程引入”的判定。低级的没有送复核，标“未复核（低）”。
- 实际运行的东西：
  - 隔离，在 `/Volumes/Remi/Tower/tower-review`：`cargo test -p tower-supervisor --lib` 跑 `caches::`、`storage::tests::reclaim`、`jail::tests`、`procs::tests`、`sandbox::tests::only_a_verification`、`sandbox::tests::boundary::a_verification`，30 个通过；`cargo test -p tower-git --test checked_out`，12 个通过；`cargo test -p tower-supervisor --test checkout_trust`，20 个通过（58 秒）；`node tools/security-tests.mjs`，444 条。
  - 隔离，在真实 `sandbox-exec` 下用 `dump_profile` 生成的配置做实验：12 种写 `.git` 的办法、嵌套 `sandbox-exec`、`launchctl submit`、`mkfifo`。另用 rustc 编译 `storage::dir_size` 的逐字拷贝，与跑在 Agent 配置下的翻转进程竞争（FR-25）；做了 `remove_dir_all` 删 0555 目录树的演示（FR-26）和 Tower 之外 cargo 读 `CARGO_HOME` 配置的演示（FR-24）。
  - 隔离，比对合并：`git diff wp/fr-01 0aa8b56`、`git diff wp/fr-02 0aa8b56` 在各分支自己的文件上为空；`jail.rs` 与 `sandbox/{backend,container,linux}.rs` 正好是两边之和；`git diff bedb5e6 0aa8b56 -- crates extensions apps` 为空。
  - 运行时，机器负载约 33：在 `tower-review` 里跑 `cargo test -p tower-supervisor --test cross_wp_2`，21/21；`budget` 和 `evidence_scope` 里走真实桥的三个提问测试，3/3；`extensions/tower-goal` 下 `node --test policy.test.ts sandboxfs.test.ts`，43/43。
  - 运行时，在临时目录的 `git archive` 副本里：只还原 `acp.ts` 跑回归测试；`budget::end` 少算 1000 ms 的变异；`tests/lifecycle.rs` 里两个便条探针（跑完已还原）；三个 socket 探针（`sockprobe.py`、`bridgeprobe.py`、`bridgeprobe2.py`）。
  - 记录：只跑了 `node tools/security-tests.mjs`，444 条。其余是读取与比对：解析登记表 131 行，对引用的提交号跑 `git cat-file` 与 `merge-base --is-ancestor`，用程序比对 `RED-CHECKS.md` 与 `red-batch1.json`。
  - 两位复核者：只读的 git 与 grep 命令，没有运行测试。
  - 终审写入者：读了第一轮和三个领域的结果，自己核对了以下几项。`grep -rn '7b53d6c\|73b4616' docs/ CHANGELOG.md README*.md SECURITY.md` 只命中 FINDINGS.md:151、152 和 FR-01.md:915。FR-02.md 的评审小节只在第 476、804、1321 行，FR-01.md 的只在第 430、642 行。读了两条合并说明。`git show --stat 73b4616` 只改了 FR-02.md 22 行。CI 只在 `macos-latest` 上跑（`.github/workflows/ci.yml:15`）。另外读了 `acp.ts:395-420`、`bench.rs:197-215` 与 560–566 行，以及本节引用的 SECURITY.md、CHANGELOG.md、STATUS.md、ROADMAP.md 各行。
- 只读：没有人修改、暂存或提交 `tower-evolution` 和 `tower-review` 里的东西；`tower-evolution` 只多了本节，没有暂存；`tower-review` 的 `git status` 是干净的。用的都是合成数据和临时目录，各领域报告启动的进程都已清掉。

### 3. 第一轮各条的处理

| 编号 | 怎么处理的 | 成立吗 |
|---|---|---|
| FR-01（高） | `wp/fr-01` 修复，`0b7f774` 合入，与 FR-08 合并登记为 F-123（IMPLEMENTED）；SECURITY、CHANGELOG、README、docs/17 由集成者在 `938f662` 写入 | 代码在 macOS 上成立。隔离评审逐行读了分支的 diff 和合并后的 `caches.rs`、`link_tests`、`seam_tests`、`jail.rs`、`storage.rs`、`sandbox/*`，确认每个缓存的父目录（`goals/<id>`、`verify-cache/<goal>`、`checks/<project>`）没有配置能写；30 个单元测试通过。改名目录这条余下已登记。Linux 只有集成者在 `7b53d6c` 上的记录（`FR-01.md:913` 起），本轮没有跑。记录只部分成立（FR-22、FR-31）。播种以外还有两处：存储清单仍跟随缓存下的链接（FR-25）；含只读 Go 模块的验证缓存删不掉（FR-26） |
| FR-02（高） | `wp/fr-02` 修复（四轮），`bedb5e6` 合入，登记为 F-124（IMPLEMENTED）；第三轮实验的另一通道登记为 F-132（高，DEFERRED）；F-088 保持 VERIFIED，并用 F-124 说明；文字在 `9b43be0`、`b7fc7ed` 写入 | 在 macOS 上、在写明的限度内成立：每一步开始时，被跟踪的文件以及 git 对它们的看法都是 pin 的，检查不过就不算证据。隔离评审查了每个重置点（setup、held-out、只留源码、金丝雀、两次扰动重置）和六个配置：都由 `checkout_jail` 建，look 的启动用准则的配置，`browser.sb` 写不了检出。`checked_out` 12 个、`checkout_trust` 20 个测试通过。在真实 `sandbox-exec` 下又试了 12 种写 `.git` 的办法，都被拒；嵌套 `sandbox-exec` 被拒，`launchctl submit` 失败。只读 `.git` 只对验证检出打开，Agent 的配置不变。非 macOS 上验证不能完成，已写明。记录只部分成立（FR-22、FR-23、FR-31、FR-32）；写明的开放通道漏了验证缓存（FR-24）；基线与快照对待 setup 的后台进程不一样（FR-27） |
| FR-03（中） | 并入 F-012，改为 `IMPLEMENTED（部分）`，写明余下，列入 ROADMAP“后续”第 4 项 | 成立。只核对了记录，本轮没有验证器领域，代码没有重新评审 |
| FR-04（中） | 并入 F-108（DEFERRED），列入“后续”第 7 项 | 成立（同上） |
| FR-05（中） | 新增 `evidence/batch2-review2.json`；WP6a、WP6b、WP7、WP9 各加“Review round 2”一节；表头补了评审规则和“What it reviewed”的依据 | 成立。JSON 与四节一致，各处行号说法都核实了；17 条引用第二轮评审的 VERIFIED 行有依据。`48e3a6a`、`2a1ca6c` 之后的提交是否在评审范围内只靠阶段先后推断，文中已说明 |
| FR-06（中） | F-120 改为 IMPLEMENTED，写明缺评审通过，由终审第二轮评审 `1708439` 与 `c9ca3db`；STATUS、ROADMAP 也这样写 | 记录成立。本轮运行时领域评审了这两个提交，结论是通过，带一条低级问题（FR-28）。`1708439` 对 F-120 描述的竞争修得正确、完整，审批与提问没有退化，也不会重复计数。只还原 `acp.ts` 时回归测试 3/3 失败（`cross_wp_2.rs:1010`，left 2 right 1），修后通过。`c9ca3db` 的下界比原来严：`budget::end` 少算 1000 ms 的变异让四个调用者都失败（例如 2120 ms 对 span 3862 ms），而旧的“差不超过 2000 ms”会放过；上界没改。这一格就是 F-120 指向的评审记录；F-120 的状态由集成者按登记表规则处理 |
| FR-07（低） | 登记为 F-125（DEFERRED），写了理由 | 成立；`procs.rs:54` 仍然对 |
| FR-08（低） | 与 FR-01 合为 F-123，在 `0b7f774` 修复 | 修复成立，记录问题同 FR-01 |
| FR-09（低） | 登记为 F-126（DEFERRED） | 实质成立，但行号已过期：`write_inside` 现在在 `crates/tower-git/src/lib.rs:688`。行里仍列着“在 `.git/info/exclude` 种 FIFO”这条路，而 FR-02 之后，macOS 的验证配置会拒绝 `mkfifo .git/info/exclude`（`mkfifo .env` 仍允许），行里没说（FR-33） |
| FR-10（低） | 登记为 F-127（DEFERRED） | 实质成立；写 `/dev/tty` 的规则现在在 `sandbox/mod.rs:493`，不在 466 行 |
| FR-11（低） | 登记为 F-128（DEFERRED），CHANGELOG 加了一行 | 成立（只核对了记录） |
| FR-12（低） | 登记为 F-129（DEFERRED），docs/17:144 加了说明 | 读代码看，机制属实。“本工程引入”只对 `wall_ms` 的重复累加成立：两条 `RunEnded` 和停在 Thinking 模式在 `36e00fe` 就有，那时 `RunEnded` 不带 `ran_ms`，危害才是本工程带来的。F-129 关于 docs/17:143 的说法已过期（FR-33） |
| FR-13（低） | 登记为 F-130（DEFERRED） | 成立。运行时的探针里，收尾窗口的 steer 返回 `Err(Engine(Closed))`，自动返工的第一条消息不带这条话。没有暂停、在 Verifying 期间写的话也一样丢，SECURITY.md 没写（FR-29） |
| FR-14（低） | 登记为 F-131（DEFERRED） | 读代码看属实，没有运行 |
| FR-15（低） | `RED-CHECKS.md` 的 WP2、WP5 改为与收进仓库的 `evidence/red-batch1.json` 一致 | 成立，用程序逐行比对完全一致（WP2 为 15/7/2，WP5 为 12/5/3）；JSON 的原件在仓库外，来源无法核对 |
| FR-16（低） | README 两份都改为 444 | 成立；记录与隔离两个领域都跑了 `node tools/security-tests.mjs`，444 条 |
| FR-17（低） | F-035 改为 IMPLEMENTED，写明缺真实适配器的冒烟测试 | 成立 |
| FR-18（低） | STATUS 的“与章程的偏离”一节补记 `0e1be92`、`9296c35` | 成立。附一点：163,665 + 2 + 28 = 163,695，与写的 163,704 差 9 字节；两个提交之间只有 `src/gen` 的改动，没有用构建核实 |
| FR-19（低） | 改了第一轮指出的过期记录 | 部分成立：旧的过期处已改，合入后又出现新的（FR-33） |
| FR-20（低） | 25 行 DEFERRED 补写了理由，标“终审后补写” | 成立。对照 `audit-findings.md` 和代码抽查了十几条，都一致；F-074 有一个从句已过期（FR-33） |
| FR-21（低） | F-031 改为 `IMPLEMENTED（部分）`，写明余下 | 成立 |

### 4. 新问题

经对抗式复核的 2 条，都 CONFIRMED，没有 PLAUSIBLE：

**FR-22（记录 REC-1；隔离 ISO-5 报告了同一问题，记为低）中，本工程引入，CONFIRMED。`docs/backend-evolution/FINDINGS.md:151-152`，`docs/backend-evolution/STATUS.md:60-61`。**
F-123、F-124 两行在“缺什么”里只写了“缺文档的独立检查”，读起来独立红灯和评审通过两项都能在证据里追溯。实际有四处对不上：

- F-124 和 STATUS:61 说 FR-02“独立评审四次，前三次 fail，第四次（`73b4616`）通过，带六条小问题”，并指向 `evidence/FR-02.md`。这份证据只有三节评审（第 476、804、1321 行，评审的头依次是 `f337737`、`0666ba5`、`4a4420e`），三次都是 fail。`73b4616` 是 `wp/fr-02` 合入时的分支头，它自己只改了 FR-02.md 的 22 行（第三轮测试覆盖与措辞的说明），没有评审结论。“通过、六条小问题”只出现在合并说明 `bedb5e6` 和 `9b43be0` 的正文里；`bedb5e6` 自称 round 3，与“第四次”也对不上。按仓库里的记录，这个高级修复的最后一次评审是 fail。按复核者的核对，决定性的修正 `92664ce`（验证检出的 `.git` 只读）在仓库里也没有评审记录。
- F-123 和 STATUS:60 说 FR-01“独立评审三次都通过……最后一次评审到 `7b53d6c`”，并指向 `evidence/FR-01.md`。这份证据只记了两次评审：第 430 行，在 `184067e` 上；第 642 行，在 `86fe69a` 上。`7b53d6c` 只出现在第 915 行，那是集成者在 Linux 上的运行，不是评审。“第三次评审”只出现在合并说明 `0b7f774` 里。`355e187`（`jail.rs` 的产品代码改动）、`2d02525`、`f28bf0a` 都写在最后一次有记录的评审之后。
- F-123 写“新测试在 `2acbf06` 上都因缺陷本身失败”。记下的红灯表（FR-01.md 第 816–836 行）里，8 个 `seam_tests` 是 `compile_error`，因为 `2acbf06` 上没有 `prepare_with`、`CloneTree`、`Staging`；`storage::tests::reclaim_removes_a_seed_left_beside_the_cache` 标的是“weak (2acbf06 makes no staging)”。红灯检查者在 `86fe69a` 上的结论是“ten tests red for behaviour (five with caveats), seven compile_error”。
- F-124 把“第三轮的三个探针在 `4a4420e` 上也失败”算作独立红灯。可 FR-02.md 第三轮的 Red 一节（第 1570 行起）是实施者自己跑的，第三轮没有红灯检查者。

失败情形：有人按“只缺文档”把这两行改成 VERIFIED，依据里就有两项只存在于提交说明，一项与记录不符。读者按 STATUS 去 `evidence/FR-02.md` 找“第四次通过”，只能找到三次 fail；六条小问题里不属于措辞的那几条，是已修、接受了还是仍开着，也无从知道。这正是第一轮 FR-05 那类问题。第一轮条件 (c) 点名的 FR-05、FR-06 两组行已经处理；这两行是之后新写的，没有照 (c) 定下的做法（写明缺评审通过，或把评审结论抄进仓库）去做。
证据：只读，没有运行测试。`grep -rn '7b53d6c\|73b4616' docs/ CHANGELOG.md README*.md SECURITY.md` 只命中 FINDINGS.md:151、152 和 FR-01.md:915。FR-02.md 的评审小节只有第 476、804、1321 行三节。`git show --stat 73b4616` 只改了 FR-02.md 22 行。`git show 2acbf06:crates/tower-supervisor/src/caches.rs | grep -c 'prepare_with\|CloneTree\|Staging'` 输出 0。前三项终审写入者重做过，结果相同。
复核：维持中。核心一点成立：F-124 和 STATUS 引用证据文件，陈述了其中没有的评审通过。F-123 的红灯说法应称“夸大”，不是“与记录相反”，因为检查者记下的行为红灯仍然满足行级的“独立红灯”一项。F-124 把第三轮探针算作“独立红灯”一点只部分成立：第三轮评审者自己在 `4a4420e` 上演示了两条通道被判为验证通过，按表头“或独立评审者复现”算满足；夸大的只是“独立红灯”这个标签，以及第三个探针（准则自己的 git 写 `.git`）。定为中而不是低，是因为它落在两个高级修复上，而且 STATUS 引用证据文件陈述了其中没有的事实。也不升高，因为两行现在都是 IMPLEMENTED，没有哪个状态写错了。

**FR-23（记录 REC-2）低（复核由中降为低），本工程引入（是记录遗漏，缺口本身基线已有），CONFIRMED。`docs/backend-evolution/FINDINGS.md:152`（F-124）。**
FR-02 的实施者请集成者把“同一步里的准则之间不重置检出”单独登记，建议定为中（`FR-02.md:470`，提议文字在第 681–693 行）。登记表里它只是 F-124 余下里的一句，没有自己的行，没有级别，ROADMAP 的“后续”里也没有。写下这句的 `9b43be0` 没有说明为什么不单独登记。代码里，`bench.rs:564` 只在 setup 之后重置一次，第 579–614 行的可见准则循环之间不重置；`36e00fe` 的 `bench.rs` 也一样（第 494、500 行）。
失败情形：同一步里，第一条准则运行的被测代码改写一个被跟踪文件，第二条准则就在改过的检出上运行并通过。按路线图排后续工作的人找不到这一项。修法（每条准则前做一次核对过的重置，约 60 ms；只留源码、金丝雀和扰动这几步的覆盖要在每次重置后重新应用）只记在 `FR-02.md:689-693`。
证据：只读。用 python 逐格读了 F-124，grep 了 ROADMAP，读了头部与基线的 `bench.rs`。攻击本身没有复现。
复核：降为低。“违反余下规则”不成立：表头允许落在本行范围之外的余下在处置里指向它，F-124 的处置写了。“读者不会知道”也不成立：SECURITY.md:147、docs/17:134、FINDINGS.md:117 和 152 都写了。“评审建议定为中”说过头了：`FR-02.md:688` 写的是严重度留给集成者。剩下的问题是：单独登记的请求没有执行，也没写理由，路线图里没有这一项。复核者另记一点，不另立问题：F-123、F-124 的其他余下（缓存根目录 chmod 000、Linux 与 MicroVM 不读这个配置项、写 git 的诚实准则会失败等）同样不在“后续”里。

未复核（低）的 10 条：

**FR-24（隔离 ISO-1）低，基线已有，未复核（低）。`crates/tower-supervisor/src/verify/bench.rs:164, 200-215`；`caches.rs:48`；`SECURITY.md:150-153`。**
验证缓存是 `verify-cache/<goal>/<short>`，`CARGO_HOME`、`XDG_CONFIG_HOME` 都指向它。它只在 `Bench::open` 里准备一次，之后各步既不重置也不重新过滤。被测代码（setup、准则）能写它，后面的准则、保留测试和金丝雀照样读它。FR-02 的已知局限只把缓存列为 git 属性和默认忽略文件的通道，还写明 git config 不从缓存读。cargo 会从 `$CARGO_HOME/config.toml` 读 `runner`、`rustc-wrapper` 和 `[env]`，这一条没有登记。
失败情形：快照的 setup（例如混合仓库里 npm 的 postinstall）在验证缓存里写一个 `cargo/config.toml`，把 target runner 设成包装脚本：跳过 Agent 知道会失败的那个测试，其余照常运行。之后可见准则、保留测试和金丝雀里的 `cargo test` 都在这份配置下运行。被跟踪的文件仍是 pin 的，重置检查照样通过。
证据：读代码，`checkout_jail` 把缓存列为可写（`sandbox/mod.rs:393、487-489`）。在 Tower 和沙箱之外演示了 cargo 本身的行为：一个含失败测试的 crate，`CARGO_HOME` 指向空目录时 `cargo test --lib` 退出 101；在 `CARGO_HOME/config.toml` 写入 `runner = "/usr/bin/true"` 之后退出 0。
是否运行：演示运行过；没有经 Tower 跑，所以不知道金丝雀或保留测试能否抓到。
写入者附注：这与 F-132（高，DEFERRED）同类，都是 setup 不碰 `.git` 也能改变准则的结果。这一条的严重度由评审者定为低，没有送复核。

**FR-25（隔离 ISO-2）低，基线已有（遍历本身；那几处绝对说法是本工程写的），未复核（低）。`crates/tower-supervisor/src/storage.rs:391-421`（`dir_size`），第 199–200 行。**
存储清单的 `dir_size` 先用 `symlink_metadata` 判定某项是目录并压栈，稍后再按路径 `read_dir`。中间被换成链接时，`read_dir` 会跟随链接，Tower 就在沙箱外走进缓存以外的目录树。SECURITY.md 第 7 行的“reaches nothing below a cache directory by path”、docs/17 第 116 行的“缓存目录以下一律不按路径访问”和 `caches.rs` 的头注释，是本工程新写的绝对说法，只对播种成立。工作区和 TMPDIR 也有同样的问题。
失败情形：Agent 在自己的缓存（或工作区）里反复把一个子目录换成指向你家目录或 `/` 的链接。你打开存储页时（`desk.rs:164`，运行中的 Goal 也算），Tower 沿链接遍历你的目录树：显示的大小被 Agent 操纵，遍历可能很慢，碰到受 TCC 保护的目录还可能弹出授权提示。读到的只是元数据，不会回到 Agent 手里。
证据（运行过）：把 `dir_size` 逐字拷贝，用 rustc 编译，调用 20000 次。同时一个 Python 进程跑在真实 `sandbox-exec` 下、用 `dump_profile` 生成的 Agent 配置里，把 `cache/sub` 在目录和指向缓存外 victim 目录（内含 777000000 字节的稀疏文件）的链接之间来回改名。输出 `calls=20000 sizes_over_own_files=30 max=777000002`。`36e00fe` 的 `storage.rs:379` 已有 `dir_size`。

**FR-26（隔离 ISO-3）低，基线已有，未复核（低）。`crates/tower-supervisor/src/verify/bench/processes.rs:9-12`；`bench.rs:167-169、277-279`；`install.rs:16-18`；`SECURITY.md:153`。**
克隆会保留 Go 模块缓存里 0555 的只读目录。而验证缓存的 `Bench::close`、`RemoveOnDrop`、下一次 `Bench::open` 和启动时的清扫都只用 `std::fs::remove_dir_all`，删不掉这样的目录树。FR-01 为同一原因写了 `remove_staging`（`caches.rs:416-442`），但只用在暂存目录和 Goal 缓存旁的残留上。SECURITY 第 153 行说验证缓存“thrown away afterwards”；F-123 的余下只写了回收 Goal 缓存会失败，没提验证缓存。
失败情形：Go 项目每验证一次，`verify-cache/<goal>/` 下就留下一份模块缓存的克隆（卷不支持克隆时走 `cp` 回退，是真拷贝）。任何清理路径都删不掉，磁盘占用一直增加。
证据（演示运行过）：用 rustc 编译一个调用 `std::fs::remove_dir_all` 的小程序，对一棵含 0555 目录（内有 0444 的 `go.mod`）的树运行，输出 `Err(Os { code: 13, kind: PermissionDenied, ... }); still there: true`。没有经 Tower 跑一次 Go 项目的验证。

**FR-27（隔离 ISO-4）低，本工程引入，未复核（低）。`crates/tower-supervisor/src/verify/bench.rs:380-388`、第 541–564 行；`bench/trust.rs:37-43`。**
FR-02 在快照 setup 之后的重置前，会停掉验证沙箱里的所有进程；基线阶段在 setup 和基线准则之间没有这一步。于是 setup 启动、又用 `setsid` 脱离进程组的后台服务，基线准则能用，快照准则用不了。CHANGELOG 第 109 行和 `FR-02.md:562-566` 只写了快照一侧，没写这种不对称，也没写这种失败会算到 Agent 头上。
失败情形：setup 启动一个 daemonize 的本地数据库（端口已在合同里声明），某条准则要连它。基线上这条准则通过，记为改动前已通过。快照上数据库在重置前被杀，准则以 ECONNREFUSED 失败。`loopback_refusal` 只把带 EPERM 的连接失败当环境问题（`env_cause.rs:168-173`），所以这是一次普通失败：Goal 进入返工或 VerifyFailedLimit，看起来像 Agent 把它弄坏了。preflight 在基线上看到的是通过，也不会提前提醒。
证据：读代码。tower-verify `lib.rs:153、251-254` 只杀命令自己的进程组，`setsid` 的进程留了下来。没有运行。

**FR-28（运行时 RUN-1）低，本工程引入，未复核（低）。`extensions/tower-goal/acp.ts:399-418`（`tool_end` 分支经第 403 行的 `reply` 写 socket）。**
`1708439` 之后，桥对每个 `tool_end` 立即在同一 socket 上回写确认，但桥为 MCP 服务器连接建的 socket 没有 `'error'` 监听。如果 MCP 服务器写出 `tool_end` 之后、读到确认之前退出或关闭了 socket，桥的回写会得到 EPIPE。这个错误作为未处理的 `'error'` 事件抛出，桥以退出码 1 退出。修复前桥不回复 `tool_end`，不会这样。XWP.md 的已知限制和 F-120 的余留只写了反方向：桥的 socket 断了，MCP 服务器一直等。
失败情形：Agent 和桥都活着，而 Tower 的 MCP 服务器进程恰在一次调用结束之后、收到确认之前退出，例如 Agent 重启了它，或者 Agent 跑的命令杀了它。桥崩溃，`on_exit` 记一条 crashed 的 `RunEnded`，以 EngineCrash 暂停，卡片显示“Pi exited unexpectedly (exit code 1)”和一段 EPIPE 堆栈；修复前这次运行会继续。Tower 已在停止这次运行时，看不到影响。目前不知道有哪个适配器会在调用中途杀掉 MCP 服务器，所以记低。
证据（运行过）：探针 `bridgeprobe2.py` 用 `TOWER_ACP_AGENT="sleep 60"` 启动真实的桥，像 MCP 服务器那样连上 `bridge.sock`，发一条 `tool_end` 后立即关闭。头部的桥第 1 次就退出，exit 1，stderr 是 `Error: write EPIPE ... at reply (acp.ts:403:55)`。三组对照：同一个桥，先读到确认再关闭，20 次都存活；`1708439` 之前的 `acp.ts` 同样发完即关，50 次都存活；发 approval 后立即关闭，5 次都存活。

**FR-29（运行时 RUN-2）低，本工程引入（这一行是本工程写的，行为基线已有），未复核（低）。`SECURITY.md:125`。**
`7bf794d` 收窄后，这一行的标题句仍然是无条件的：你在 Agent 交付之后写给它的话会到达 Agent。它只列了三个例外，没有暂停的情形不成立。交付之后、验证进行中写的话，`steer` 返回 `queued_for_next_run`，并提示下次运行开始时带给 Agent。但验证失败后的自动返工用 `prompts::rework`，不带这条话；`human_notes_since_last_run` 又从返工运行开始算，以后再也不会带上。这个行为 WP9.md:514-515 记过，SECURITY 与 docs/17 都没写。交付收尾窗口里写的话也一样丢，这一半 F-130 已登记。
另有一处只读了代码：继续时如果执行槽位已满，`resume` 先记 `HumanEdited`，再转为 Ready 排队；调度器启动时用 `prompts::resume("waiting for a free slot", notes, &[])`，你改过的文件不会点名给 Agent（`control.rs:181-216`、`run/mod.rs:259`、`session.rs:83-99`）。
失败情形：Agent 交付，Goal 进入 Verifying。你写“also handle the empty input”，界面说下次运行开始时会带给 Agent。验证失败，自动返工的第一条消息只有没通过的准则，Agent 永远看不到你的话。
证据（运行过）：在临时副本的 `tests/lifecycle.rs` 里加了两个探针测试，跑完已还原。Verifying 期间 steer 返回 `Ok("queued_for_next_run")`，第 2 次运行的第一条消息是返工提示，不含这条话。收尾窗口里 steer 返回 `Err(Engine(Closed))`，第 2 次运行的第一条消息同样不含。槽位已满的情形没有运行。`36e00fe` 的 SECURITY.md 没有这一行。

**FR-30（运行时 RUN-3）低，本工程引入，未复核（低）。`SECURITY.md:130`。**
预算一行写“spend an engine did not price is never taken as under the cap, with two exceptions”，把例外写成了封闭的两条。docs/17:145 至少还写了两种：一是 Pi 的无价模型报 $0，按已测得的 $0 记；二是未测得的运行由人启动时照常进行，只有墙钟上限约束它。代码里 `enforce`（`budget.rs:182-209`）只拿已测得的总额比上限，`!rec.cost_unmeasured` 只出现在 `can_rework`（`verify/mod.rs:512-515`）。第二种属于解读：“taken as under the cap”可以只读成管自动返工，但同一行前半句说硬上限和墙钟上限按总和停下 Goal。
失败情形：用户在 Pi 里用价格表里没有的模型，读了 SECURITY.md，以为未报价的花费不会被当作低于上限。实际上 Goal 记为已测得的 $0，验证失败就自动返工，直到次数用完，硬上限从不触发。或者，用 Codex 跑一个硬上限 $5 的 Goal，人点了继续之后，只有墙钟上限能停下它。
证据：读了 SECURITY.md:130、docs/17:145、`budget.rs`、`verify/mod.rs` 和 `recovery.rs:30`。WP6a.md:66-70 说未报价时的行为由 `spend_that_was_not_measured_does_not_start_an_automatic_rework` 固定，而这个测试只测自动返工。没有运行，没有真实 Pi。

**FR-31（记录 REC-3；隔离 ISO-6 报告了其中第 8 行）低，本工程引入，未复核（低）。`CHANGELOG.md:8, 111`。**
第 8 行（`938f662` 写入，在 Fixed 下）说，Tower 留在 Goal 缓存旁的半成品拷贝现在会被删掉，并说“before, it stayed once the cache counted as seeded, and made reclaiming the goal fail”。可缓存旁的暂存目录是 `wp/fr-01` 的 `7acd3a3` 才引入的：`36e00fe` 和 `2acbf06` 的 `caches.rs` 都直接克隆到目标位置。所以这里的“before”只存在于分支的中间提交里，从没发布过。这句的来源是 `FR-01.md:401-403` 里第一轮评审的提案。
第 111 行（`9b43be0` 写入）最后一句说，如果你自己的 setup 或准则在基线阶段标了 index 条目（例如 `git update-index --skip-worktree`），快照的验证会以环境问题结束并写出路径。但验证检出的每个配置都由 `run::checkout_jail` 建（`bench.rs:199-207`），它传入 `git_read_only=true`（`jail.rs:281-291`），同一节第 108 行也写了 setup 和准则不能再写 git。所以在 macOS 上这条命令会被拒，走不到那句话写的结局；不在 macOS 上，验证本身就不能完成。
失败情形：升级的用户读第 8 行，会以为旧版本有“半成品残留、回收失败”的问题要清理，其实旧版本没有这种拷贝。读第 111 行，会以为在基线阶段用 skip-worktree 会得到一个写出路径的环境问题暂停；实际是他自己的 setup 或准则因为写 git 被拒而失败，两种情况的处理方式不同。
证据：对第 8、108–111 行跑了 `git blame`；`git show 36e00fe:crates/tower-supervisor/src/caches.rs` 和 `2acbf06` 的同一文件里都没有 staging；读了 `jail.rs`、`bench.rs` 的注释和调用。只用了读取与 git 命令，没有运行测试。

**FR-32（记录 REC-4）低，本工程引入，未复核（低）。`docs/backend-evolution/STATUS.md:29`；STATUS.md:69；`README.md:206`、`README.zh-CN.md:197`。**
FR-02 在 `crates/tower-supervisor/src/procs.rs:284` 加了一个 `#[cfg(not(target_os = "macos"))]` 分支。`FR-02.md` 第 797、1309、1843 行都写明这段代码在 Linux 上没有编译、也没有运行；第 571 行写明 LINUX.md 的计数对验证流程不再成立。但记录没跟上：STATUS 第 29 行的 Linux 验证仍是 DONE，计数停在 `b2d28f4`；第 69 行的未完成事项里没有 FR-02 之后的 Linux 编译或重跑；LINUX.md 里没有出现 FR-02 或 `bedb5e6`。F-124 和 SECURITY.md:148 写了“没有操作系统沙箱时验证不能完成”，README 两份（第 206、197 行）却仍只说 Linux 和 Windows 上 Agent 的命令只按路径限制。CLAUDE.md 要求行为变化同步更新 README。
失败情形：读 STATUS 的人会以为 Linux 验证覆盖了当前的树；Linux 用户读 README，会以为只是沙箱弱一些，验证照常能完成。那个分支没人编译过，要是编译不过，Linux 构建会直接失败，而现在没有任何记录提示这一点。CI 只在 `macos-latest` 上跑（`.github/workflows/ci.yml:15`，写入者核对过），也抓不到。
证据：读了上面各行，grep 了 LINUX.md。没有在 Linux 上编译。

**FR-33（记录 REC-5；并入运行时 RUN-4 和隔离对 F-125–F-127 的附记）低，本工程引入，未复核（低）。`docs/backend-evolution/STATUS.md:26, 30`；`ROADMAP.md:32`；`FINDINGS.md:20, 103, 123, 154, 157`。**
两个修复合入、文档整合完成之后，有几处记录没跟着改，与同一文件或代码的现状矛盾：

- STATUS.md:30（Phase 6）仍写“进行中：FR-01/FR-08 的修复在 `wp/fr-01`，FR-02 的在 `wp/fr-02`，都未合入”，而同一文件第 60–61、69 行写的是已合入。第 26 行（Phase 4）只列了 F-125–F-131，没有 F-123、F-124、F-132。
- ROADMAP.md:32 写“状态（截至 `2acbf06`）……FR-01、FR-02 的修复在进行”。
- FINDINGS.md:103 的 F-074 写 `caches.rs` 正在 `wp/fr-01` 里改，实际已经合入。
- FINDINGS.md:123 的 F-094 写“SECURITY.md 对应的一行没写这个例外”，而 `7bf794d` 已经在 SECURITY.md:125 写进了这个例外。FINDINGS.md:157 的 F-129 写“docs/17:143 与 WP9.md:494 把重复的结束写成要与暂停相撞才出现”，而 `7bf794d` 已经改了 docs/17（那句现在在第 144 行）；WP9.md:494 那一半仍属实。`7bf794d` 之后改过 FINDINGS 的只有 `9b43be0`，它只动了 F-088、F-106、F-124、F-132。
- F-125–F-127 的行号在 `0aa8b56` 已过期：`write_inside` 在 tower-git 的 `lib.rs:688`，`/dev/tty` 规则在 `sandbox/mod.rs:493`。F-126（第 154 行）仍列着在 `.git/info/exclude` 种 FIFO 这条路，FR-02 之后 macOS 的验证配置会拒绝它，行里没说。
- FINDINGS.md:20 的表头写“F-125 起来自独立终审第一轮”，而 F-132 来自 FR-02 第三轮的实验。

失败情形：按 STATUS 的 Phase 6 或 ROADMAP 接手的人，会以为两个修复还没合入，去重复合并或重复评审；按 F-094、F-129 去补 SECURITY.md 或 docs/17 里已经写了的话；按表头把 F-132 算作终审的发现。
证据：用 grep 定位并读了各行原文。运行时跑了 `git log --oneline 7bf794d^..0aa8b56 -- docs/backend-evolution/FINDINGS.md`，只列出 `9b43be0`。隔离在验证配置下跑了 `mkfifo .git/info/exclude`（被拒）和 `mkfifo .env`（允许）。

汇总：

| 编号 | 严重度 | 本工程引入? | 位置 | 问题 | 失败情形 | 运行过? | 复核结论 |
|---|---|---|---|---|---|---|---|
| FR-22（记录 REC-1，隔离 ISO-5） | 中 | 是 | `FINDINGS.md:151-152`，`STATUS.md:60-61` | F-123、F-124、STATUS 说两个高级修复的最后一次评审通过，并指向证据文件，可证据里 FR-01 只有两次评审，FR-02 只有三次 fail；F-123 的红灯说法夸大 | 按“只缺文档”改成 VERIFIED 时，评审一项只能靠提交说明；六条小问题的去向无从知道 | 只读 | CONFIRMED，中；F-123 的红灯说法是夸大而非相反，F-124 第三轮探针的“独立红灯”部分成立 |
| FR-23（记录 REC-2） | 低 | 是（缺口本身基线已有） | `FINDINGS.md:152` | 实施者请求单独登记“同一步的准则之间不重置”，建议中，没有登记，没写理由，路线图里没有 | 排后续工作时漏掉这一项 | 只读 | CONFIRMED，由中降为低；“违反余下规则”“读者不会知道”被驳倒 |
| FR-24（隔离 ISO-1） | 低 | 否 | `verify/bench.rs:164, 200-215`，`caches.rs:48` | 被测代码可写的验证缓存是一条未登记的通道：cargo 从 `$CARGO_HOME/config.toml` 读 runner | setup 写一个跳过某测试的 runner，之后的准则、保留测试、金丝雀都用它 | 演示运行过，没有经 Tower | 未复核（低）；与 F-132（高）同类 |
| FR-25（隔离 ISO-2） | 低 | 否（绝对说法是本工程写的） | `storage.rs:391-421` | 存储清单的 `dir_size` 跟随缓存下换上的链接，与“缓存以下一律不按路径访问”不符 | Tower 在沙箱外遍历你的目录树，大小被操纵，可能弹出 TCC 提示 | 运行过（真实 Seatbelt 下竞争） | 未复核（低） |
| FR-26（隔离 ISO-3） | 低 | 否 | `verify/bench/processes.rs:9-12` | 含只读 Go 模块的验证缓存删不掉；SECURITY 说用完丢弃 | 每次验证留下一份模块缓存的克隆，磁盘一直增加 | 演示运行过 | 未复核（低） |
| FR-27（隔离 ISO-4） | 低 | 是 | `verify/bench.rs:380-388, 541-564` | setup 的后台进程在快照准则前被停掉，基线准则前没有 | 依赖 setup 起的数据库的准则在基线通过、在快照失败，算作 Agent 的失败 | 只读 | 未复核（低） |
| FR-28（运行时 RUN-1） | 低 | 是 | `extensions/tower-goal/acp.ts:399-418` | 桥回写 `tool_end` 的确认时，MCP 一侧已断开就因未处理的 EPIPE 崩溃 | MCP 服务器在调用结束后退出，运行以 EngineCrash 暂停 | 运行过（真实桥的探针） | 未复核（低） |
| FR-29（运行时 RUN-2） | 低 | 是（行为基线已有） | `SECURITY.md:125` | 标题句无条件说交付后的便条会到达 Agent，漏了没有暂停和槽位已满的情形 | 验证中写的话在自动返工里丢失 | 运行过（探针测试） | 未复核（低） |
| FR-30（运行时 RUN-3） | 低 | 是 | `SECURITY.md:130` | “two exceptions”与 docs/17:145 矛盾 | Pi 无价模型记为 $0，硬上限不触发 | 只读 | 未复核（低） |
| FR-31（记录 REC-3，隔离 ISO-6） | 低 | 是 | `CHANGELOG.md:8, 111` | 第 8 行修的是从未发布的状态；第 111 行与只读 `.git` 矛盾 | 用户以为旧版本有残留要清理；误解 skip-worktree 的结局 | 只读 | 未复核（低） |
| FR-32（记录 REC-4） | 低 | 是 | `STATUS.md:29, 69`，`README.md:206` | FR-02 之后 Linux 的状况没有更新，`not(macos)` 分支没人编译，README 没说验证不能完成 | 以为 Linux 验证覆盖当前的树；Linux 构建可能直接失败 | 只读 | 未复核（低） |
| FR-33（记录 REC-5，运行时 RUN-4） | 低 | 是 | `STATUS.md:26, 30`，`ROADMAP.md:32`，`FINDINGS.md:20, 103, 123, 154, 157` | 合入后几处过期：Phase 6、ROADMAP 状态行、F-074、F-094、F-129、F-125–F-127 的行号和 F-126 的 FIFO、表头 | 重复合并或评审，补已经写了的文字 | 只读（git log 运行过） | 未复核（低） |

### 5. 被驳回的报告

没有整条被驳回的。复核驳倒的是下面这些部分：

- REC-2（FR-23）：“违反余下规则”不成立，表头允许范围之外的余下在处置里指向，F-124 这样做了。“读者不会知道缺口还在”不成立，SECURITY.md:147、docs/17:134、FINDINGS.md:117 与 152 都写了。“评审建议定为中”说过头了：`FR-02.md:688` 写的是严重度留给集成者，“与 P1-01 结果相同”是评审者的话，不是实施者的。严重度因此由中降为低。
- REC-1（FR-22）：F-123 的红灯说法由“与记录相反”改为“夸大”。`seam_tests` 在 `2acbf06` 上从构造上就不可能有行为红灯，检查者记下的行为红灯仍满足行级一项；第 806 行起 12 条全红的那张表，看起来是实施者重拼检查的结果，不是检查者的报告。F-124 把第三轮探针称作“独立红灯”一点部分成立：第三轮评审者自己在 `4a4420e` 上复现了两条通道，表头接受这种复现。

领域评审自己收窄、没有单列的两点：

- 运行时认为 F-129 的“本工程引入”只对 `wall_ms` 的重复累加成立（见第 3 节 FR-12 一行）。
- 记录领域对 F-026 有一条附注：它说“漏过与未考到目标的 10 个 diff 都保留”，按 ADVERSARIAL.md 自己的重新计数是 11 个，第 11 个 `outside the code, total` 没有 `diff_file`。报告目录被 git 忽略，这一说法从仓库里无法追溯，但证据不足以断定是假的，所以不算问题。

### 6. Goal 中心性与约束

- Goal 中心性：自 `a28a4aa` 起，`apps/`、`src/gen`、`tower-store`、`tower-core`、`tools/`、`extensions/` 都没有改动；新增的只是内部类型 `enum Held` 和 `struct CheckedOut`。没有新的事件种类、迁移或 Tauri 命令，Goal 仍是唯一的零级公民。不变量“证据只在它被验证的范围内有效”：FR-02 的修复让它在 macOS 上对被跟踪的文件成立。仍然开着的有 F-132（已登记，高）、同一步的准则之间（FR-23），以及验证缓存（FR-24，未登记）。
- 约束：
  - 没有提高任何预算；前端自 `a28a4aa` 没有改动。
  - 新依赖只有给 tower-git 加的 `sha2`，工作区里本来就有。
  - Agent 的 Seatbelt 配置没变；验证检出的配置多了一条拒绝写 `.git` 的规则。
  - 没有跟踪本地工具配置下的文件。
  - 测试没有削弱：Rust 测试名从 841 个增加到 905 个，没有删掉的；`#[ignore]` 数量不变；crates 里没有删掉 assert 行；已有测试只是加了 `git_read_only: false`。`checkout_trust` 的八条预期改动在 `FR-02.md` 第 1498–1570 行逐条说明了理由，SECURITY 第 60 行也承认；结构断言是移了位置，不是删了。代价是不再有流程测试走到检查的拒绝分支，这由 `checked_out.rs` 的 12 个测试和结构守卫覆盖。
  - README 两份互为镜像（都改为 444，都加了缓存播种那一句）；CHANGELOG 是英文，分节正确。
  - 与此相反的一处：FR-22 不满足“证据能追溯到提交”。“不降低既有安全保障”这一条，FR-01 的破口已关，本轮没有发现新的安全退步；FR-27 是让诚实的 Goal 被误判，不是放宽。

### 7. 未覆盖

- 完整门禁 `tools/pre-push.sh` 本轮没有人跑，包括 `cargo fmt --check`、clippy `-D warnings`、800 行上限、vite 构建加 `bundle-budget.sh` 与 `doc-numbers.sh`、`src/gen` 差异和 e2e；集成者在本审之后跑。时序敏感测试在集成树上各跑 5 次，也没有做。
- Linux 与 MicroVM：本轮没有编译或运行。FR-01 在 Linux 上只有集成者在 `7b53d6c` 上的记录，那是在 FR-02 合入之前；`procs.rs:284` 的 `not(macos)` 分支没人编译过，CI 只在 macOS 上跑（FR-32）。
- 真实 ACP 适配器（Claude Code 0.97.0 等）没有跑：取消时是否等 MCP 调用答复、会不会在调用中途重启或杀掉 MCP 服务器，这决定 FR-28 实际能否触发。真实 Pi 也没有跑：被中止调用的 `message_end` 和各 provider 的部分用量，只按代码和 WP6a 第二轮复审核对。
- 没有经 Tower 端到端跑过的：FR-24（金丝雀或保留测试能否抓到）、FR-27、FR-26 的 Go 验证缓存残留、FR-23 的攻击、F-129（launch 期间引擎退出）、F-131、FR-29 里槽位已满的一半、`budget::stopped` 在基线之前的重复计入。
- 没有用单独的进程对修好的 `prepare` 做链接竞争，只有仓库自己的 `link_tests`、`seam_tests`；每个换链接的位置读过。没有测 LaunchServices 打开（`lsopen`），以免启动图形程序。
- 两份证据里的红灯配方（FR-01.md、FR-02.md）没有重跑。`PERF.md` 的数字没有重测，记录领域只复算了末节的中位数和均值。FR-18 那 9 字节的差额没有用构建核实。
- 本轮没有验证器领域：FR-03、FR-04、FR-11 只核对了记录，验证器的代码除了与 FR-02 有关的 bench 代码，没有重新评审。
- 回归测试只单独跑过；完整的 `cross_wp_2` 是在机器自身约 33 的负载下跑的，没有按 XWP.md 的负载配方复跑。
- 仓库里那两个 JSON（`batch2-review2.json`、`red-batch1.json`）的原件在仓库外，来源无法核对。被 git 忽略的对抗报告里各个 diff 的内容没读。`2acbf06` 合入的报告计数修正 `3db7c2f`（`tests/adversarial.rs`）只在记录层面核对（F-121 写明缺评审），代码没有评审。
- FR-01、FR-02 最后一次通过的评审是否真的发生、看的是哪个提交：仓库里没有记录，本审无法判断（FR-22）。

## 第三轮（2026-11-28，`7c8d07b`；之后的检查与改正到 `045ba15`）

> 本节接在第二轮后面，第一、二轮一字未改。本节没有暂存或提交。输入：`evidence/final-review-round3.json`（脚本 `final-review-round3.js`）、`evidence/f141-review.json`（脚本 `f141-review.js`）、`evidence/post-round3-check.json`（脚本 `post-round3-check.js`）、`evidence/gate-7c8d07b/` 与 `evidence/gate-73ba374/` 的日志和 README，以及本仓库 `7c8d07b..045ba15` 的 `git log`、`git show`。各条引用的行号是各输入在它自己的评审对象上看到的（第三轮是 `7c8d07b`，之后的检查是 `73ba374`）；本节自己引用的 STATUS:30、ROADMAP:155 是 `045ba15` 上的。编号沿用各输入自己的：第三轮按领域编 `REC3-n`（记录）与 `DOC3-n`（面向用户的文字）；之后的检查编 `PR3-n`（真实性）与 `R-n`（完整性）；F-141 评审的五条按它的顺序记为“F-141 评审 1”到“F-141 评审 5”。

### 1. 结论

通过。

这个结论是把通过规则套到下面各条上得出的。规则是：除非有 CONFIRMED 的高级或中级问题，并且它是 (a) 本工程引入的破口，(b) 记录或面向用户文字里的虚假或夸大说法，或 (c) 确认了却没有登记的缺陷，否则通过；低级不挡；已登记的基线缺陷（任何状态）不挡。第三轮两个领域的评审者只给了发现和裁定，没有给整体结论：`final-review-round3.json` 的顶层只有 `results`，脚本给每个领域定的输出格式里也没有整体结论这一项；记录领域的摘要说它的 4 条“都不挡通过”，文档领域按部分给了 holds 或 holds with findings。本节由集成者以外的人写成，集成者没有写其中任何一句。

规则覆盖的条目共 26 条。第三轮 6 条（REC3-1–REC3-4、DOC3-1、DOC3-2），都是低级、本工程引入。F-141 评审 5 条，都是 minor，评审结论 pass。门禁 2 条，F-141 与 F-143，登记表里都是低级、基线已有。之后的检查 13 条（PR3-1–PR3-7、R-1–R-6），都是低级，除 PR3-4 外都是本工程引入。没有一条是高级或中级。也没有一条是 CONFIRMED：第三轮的脚本只把中级以上的发现交给驳斥者，没有这样的发现，所以没有驳斥者运行；F-141 评审和之后的检查没有复核这一步。下面一律记“未复核”。复核与否，规则给出的都是通过。

最接近挡住的几处，以及为什么不挡：

- F-141 评审 1 说的是修复带来的一处行为倒退。修复前，退出时晚到、要求验证的回答，可能由下次启动的 `recovery` 接着执行；修复后被丢掉。评审者定为 minor；之后检查的真实性视角认为它是倒退，但维持 pass，不推翻（`post-round3-check.json` truth 的 rulings 第二部分）。它记在 F-141 的余下和 ROADMAP 第 14 项，代码没改。
- F-142 是中级，但它是已登记的基线缺陷（DEFERRED）。中级是集成者在 `3f30c47` 自己定的，没有独立评审（PR3-6）。
- PR3-1 自己写明，如果哪一行在第三轮的记录入库之前就升为 VERIFIED，应定为中级。没有哪一行升了：F-120、F-123、F-124、F-141 都是 IMPLEMENTED。
- 门禁和 F-141 的运行里有几处负载下的超时没有登记：`real_pi` 的 `a_test_edited_to_pass_is_held_for_the_human`，`isolation` 的 `your_service_started_on_a_port_the_agent_took_first_is_cut_off_from_it`（`evidence/F-141.md`），lib 里的几个 fake engine 测试（红灯检查者看到它们在修复上一同失败的次数多于基线，6 次对 1 次，但写明“没法归到修复上”），以及 e2e 的各个超时。没有哪份输入确认它们是缺陷，所以不算 (c)。

范围：第三轮评审的是 `7c8d07b`；之后的检查看的是 `7c8d07b..73ba374`。`3f30c47` 和 `045ba15` 在这之后，由紧接本节的另一次检查核对，结果记在本节旁边（第 8 小节）；对这两个提交，本节只写改动是否在 diff 里，不判断新文字是否属实。

### 2. 范围与方法

- 第三轮（`final-review-round3.json`，脚本 `final-review-round3.js`）：对象 `7c8d07b`。两个领域，各一位只读评审者，在 `tower-review`（分离在同一提交上的检出）里工作。脚本规定中级以上的发现各交一位驳斥者，这次没有中级以上的，所以没有驳斥者运行。当时完整门禁正在 `tower-evolution` 里跑，按规则两位都没有跑 cargo、pnpm 或门禁。
  - 记录领域（FR-22 与记录）跑过的：用 `cmp.py` 把 FR-01.md、FR-02.md 的两节摘录与收入的 JSON 逐格比对，81 行一致，10 条问题原文一致；用 `git rev-parse`、`git rev-list --count` 核对头部与提交数；用 `shasum` 比对收入的两份 JSON 与临时目录里的原件，逐字节相同；在三份 JSON 里搜家目录、邮箱和密钥形式，没有命中；用 `git log -S` 核对处置写入的提交；逐行读了 F-120、F-123–F-140；`git diff --name-only 0aa8b56 7c8d07b -- crates extensions apps tools .github` 为空；`node tools/security-tests.mjs`，444 条。没有覆盖的：第二轮 JSON 的原件没找到，是否原样收入无法核对；两份 JSON 只比到临时目录里的副本，真正的来源只靠文件时间佐证；评审脚本当时不在仓库里，临时目录里也没找到；没有跑 cargo、pnpm 或门禁，没有重跑红灯，没有复现 F-133–F-140 的攻击；新文字是否属实留给文档领域；docs-1、docs-2 当时有没有独立文档检查，没有记录；没有在 Linux 上编译或运行。
  - 文档领域（独立的文档检查）跑过的：逐行读了 `git show 7c8d07b -U0` 里五个面向用户文件的改动，对照 `storage.rs`、`control.rs`、`verify/mod.rs`、`run/mod.rs`、`run/budget.rs`、`caches.rs`、`jail.rs`、`bench.rs`、tower-verify 的 `lib.rs`、`procs.rs` 等，以及 `36e00fe`、`2acbf06` 上的同名文件；读了 `938f662`、`9b43be0`、`7bf794d`、`b7fc7ed` 的 diff 和两个修复整合后的现文；对照 `acp.ts`、`cross_wp_2.rs`、`fake_acp.py` 核对 F-120 的 `2d40cb0`；`node tools/security-tests.mjs`，444 条，退出码 0。没有覆盖的：没有跑 cargo、pnpm 或门禁；没有在 Linux 上编译或运行，README 的 Linux 一句只核对了 `cfg(not(macos))` 的代码；没有跑真实 Pi、真实 ACP 适配器，没有经 Tower 跑 Go 项目；只记附注、不列为发现的有 SECURITY:46 回收的边角情形（没有演示）、SECURITY:44 的范围、docs/17:74 的“验证结束即丢弃”是基线文字、SECURITY:60 只抽查了三点；表头规则、STATUS 和 ROADMAP 留给记录领域。
- F-141 的独立评审与红灯检查（`f141-review.json`，脚本 `f141-review.js`）：评审者（安全边界）与红灯检查者并行运行，规则里写明 “You did not write this fix”。评审看 `git diff 7c8d07b..7312e08`，结论 pass，五条 minor。脚本规定只有阻断问题才判 fail，其中包括新的破口或倒退、证据里的虚假陈述。红灯检查者在 `tower-review` 里跑：新测试在 `d4d89c0`（只有测试）上 3/3 行为失败，只留一条通道时各自 2/2 失败，在 `b2390b2` 上 3/3 通过；`widen-window.diff` 打在 `7c8d07b` 上，复现了门禁的失败（第一次 4 个事件，第二次 5 个，去掉线程号和哈希后与门禁逐行相同），打在 `b2390b2` 上通过。评审没有覆盖的：没有重跑 `cargo test -p tower-supervisor` 全量，也没有跑 clippy（负载 100–215，另有一套全量测试在跑）；证据里的“单独运行通过五次”、caches 计时测试的失败归因于负载、新测试耗时 1.13 s，都没有复现；没有真实退出 App；F-052 不在范围；`project_check` 与运行的 `setup_workspace` 不受标志约束；退出后继续使用同一 Supervisor 的扫描是启发式的；前端、SECURITY 表的其他性质、sbpl 与凭据路径没有审。
- 之后的检查（`post-round3-check.json`，脚本 `post-round3-check.js`）：对象 `73ba374`，范围 `7c8d07b..73ba374`。两个视角并行，都只读，都只跑了 `node tools/security-tests.mjs`（444 条），没有复核这一步。
  - 真实性：逐行核对 crates 以外的改动，对照 73ba374 上的代码、证据文件、三份 JSON 与脚本；裁定第三轮各条和 F-141 评审各条是否已处理，以及 F-120、F-123、F-124、F-141、F-142、F-143 的状态。
  - 完整性：`9ba08f5` 的两个父提交与组合 diff；合入代码与评审代码的 patch-id；`2239227` 是否只改测试；重读修复，找评审漏掉的启动路径（没有找到）；F-141.md 与 JSON、脚本的对照；新增内容里的敏感信息；门禁日志与它的 README；FINDINGS 表格结构（142 行，F-001–F-143 不重复，F-101 空缺）。
  - 没有覆盖的：没有跑任何测试或门禁，红灯和绿灯都没有重跑；F-143 的交错只读了代码，没有复现；三份 .js 脚本和 `f141-review.json` 是否原样无法核对，原件不在临时目录里，按规则没有去找；F-141.md 里实施者自己跑的数字没有日志（1.85 s、1.13 s、36.77 s、各段负载、lib 224/228、flow 50/50 等）；没有真实退出 App，没有手机端实测，没有在 Linux 上编译或运行；CHANGELOG 与 SECURITY 里不在这次 diff 里的行只核对了与 F-141、F-143 直接相关的几处；第三轮对文字的结论只粗看了原始 JSON，没有逐条比对。
- 本节的写入者：读了上面三份 JSON、三个脚本和两个门禁目录，以及 `045ba15` 上 FINDINGS 的相关各行、STATUS、ROADMAP、`evidence/F-141.md`、`evidence/PERF.md` 和 `evidence/f141-rerun-lib.txt`；用 `git show`（包括 `8a81802`、`73ba374`、`3f30c47`、`045ba15` 对 FINDINGS 的逐词 diff）、`git log`、`git grep` 核对了第 4 节每条处置是否在所写提交的 diff 里；用 `git branch -r --contains` 看了本地的远程跟踪引用。没有运行 cargo、pnpm、e2e 或门禁，没有读本地工具配置。

### 3. 第二轮各条的处理

按第三轮记录领域的 `fr_items`。括号里注明之后的改正。

| 编号 | 怎么处理的 | 成立吗（第三轮记录领域） |
|---|---|---|
| FR-22（中） | `986b970` 原样收入 `fr-fixes.json` 与 `fr02-round3.json`，在 FR-01.md、FR-02.md 各加一节摘录；`7c8d07b` 按证据重写 F-123、F-124 和 STATUS:60-61 | 成立。81 行表格与 JSON 逐格一致，10 条问题原文一致，计数和头部都核实了，JSON 与原件逐字节相同。F-123、F-124、STATUS 说的评审通过和红灯，在仓库的证据里都能找到。余下的小缺口是 REC3-2 |
| FR-23（低） | 登记为 F-133（中，基线已有，DEFERRED），列入 ROADMAP 第 13 项，F-124 的余下改为指向它 | 成立。定为中有依据（FR-02.md:470）；第二轮的低级判的是记录遗漏，不是缺口本身。`bench.rs:564` 只在 setup 之后重置一次 |
| FR-24（低） | 登记为 F-134（低，基线已有，DEFERRED）；SECURITY:150 点名 cargo 的 runner；docs/17:134 补一句 | 成立。沿用第二轮评审者的低级判定，记录领域不改判 |
| FR-25（低） | 登记为 F-135；SECURITY:7 收窄为 “while seeding”；docs/17:116 改为“播种时”，docs/17:145 补了存储视图 | 成立。`caches.rs` 的头注释没改（代码冻结），F-135 说明了 |
| FR-26（低） | 登记为 F-136；SECURITY:150、docs/17:116 与 145 加了删不掉的说明 | 成立。几处删除都只用 `std::fs::remove_dir_all` |
| FR-27（低） | 登记为 F-137；CHANGELOG 与 docs/17:134 补了基线一侧算普通失败 | 成立。（`7c8d07b` 补的这句比代码宽，见 DOC3-2，`8a81802` 改正） |
| FR-28（低） | 登记为 F-138（DEFERRED），F-120 的余下指向它，列入 ROADMAP 第 3 项 | 成立。`acp.ts` 里没有 error 监听 |
| FR-29（低） | SECURITY 便条一行加了没有暂停、槽位已满两种情形；登记 F-139、F-140 | 成立。F-140 的基线说法核实过；新文字是否属实留给文档领域 |
| FR-30（低） | SECURITY 预算一行改写，删去 “two exceptions” | 在记录层面成立。（文档领域认为新的写法仍不成立，见 DOC3-1，`8a81802` 改正） |
| FR-31（低） | 删去 CHANGELOG 第 8 行和第 111 行的末句 | 成立 |
| FR-32（低） | STATUS:29 写明 FR-02 之后 Linux 没有编译或重跑；Phase 6、“接手时先看”与 ROADMAP 第 10 项都列入；README 两份加了验证在那里不能完成 | 成立。LINUX.md 没改，STATUS 已说明它的计数不再成立。（README 那句对没有机器标准的合同不成立，是文档领域的附注，`8a81802` 改正） |
| FR-33（低） | STATUS:26、30，ROADMAP:32，FINDINGS:20，F-074、F-094、F-126、F-127、F-129 都改了 | 对第二轮点名的各处成立，行号也核实了。第二轮之后又出现一处过期（REC3-1，`8a81802` 改正） |

### 4. 新问题

下表是第三轮、门禁、F-141 评审和之后的检查报告的全部 26 条，都没有复核（见第 1 节）。“本工程引入”一栏照各输入：第三轮与之后的检查用各自的 `introduced` 字段，F-141、F-143 用登记表的一行；F-141 评审没有这个字段，记“未标”。处置一栏由本节的写入者用 `git show` 核对过。写在 `3f30c47`、`045ba15` 的，只说改动在 diff 里，新文字是否属实由本节之后的检查判断。同一问题两处都报告了的（PR3-1 与 R-1，PR3-7 (a) 与 R-6），各占一行。

| 编号 | 严重度 | 本工程引入? | 问题 | 处置 |
|---|---|---|---|---|
| REC3-1 | 低 | 是 | STATUS:57 仍说 F-120“没有评审”，而第二轮已评审 `1708439` 与 `c9ca3db`，通过；FINDINGS:148 与 ROADMAP:166 已改 | `8a81802` 改了这一行，diff 里有“终审第二轮评审了 `1708439` 与 `c9ca3db`，通过”。之后的检查认为已改，但同类的过期行还在（PR3-1） |
| REC3-2 | 低 | 是 | FR-01.md、FR-02.md 的摘录说除处置外没有添加，可评审者的角色、两者并行、都不是实施者、第四次评审的阻断规则在 JSON 里找不到出处 | `8a81802` 收入 `fr-fixes.js`、`fr02-round3.js`，两节改为把这几点归给脚本（diff 里有）。之后的检查在脚本里找到了这几点；“不是实施者”只在结构上成立，脚本里没有这句话；“verbatim”无法核对。`045ba15` 把两节的说法改为除一处遮盖外原样（R-2） |
| REC3-3 | 低 | 是 | F-120、F-123、F-124 和 ROADMAP:167 写“由终审第三轮检查”来补文档一项，表头的文档一项（经文档整合分支合并）没有承认这种补法 | `8a81802`：三行写明第三轮检查过、成立，但表头的文档一项按字面不满足，所以不改状态；ROADMAP:167 写明本工程没有改表头（diff 里有）。之后的检查认为与表头一致，可以关闭 |
| REC3-4 | 低 | 是 | docs/17:134 把验证缓存里的 git 属性、默认忽略文件和子目录里的仓库指向 F-132，F-132 不含这些，它们也没有自己的行 | `8a81802` 登记 F-142（当时定为低），docs/17:134 改为指向 F-142，ROADMAP 第 12 项提到 F-142（diff 里有）。F-124 的余下和 SECURITY:150 没有跟上（PR3-3） |
| DOC3-1 | 低 | 是 | SECURITY:130 说未报价的花费在决定自动返工时“never”算作低于上限，可列在 Elsewhere 下的后三种情形都记为已测得，正好通过这项检查；FR-30 的失败情形还在 | `8a81802` 改写这一行（diff 里有）。之后的检查对照 `run/budget.rs`、`can_rework` 和 `tests/budget.rs`，认为已改、属实 |
| DOC3-2 | 低 | 是 | CHANGELOG:108 与 docs/17:134 说基线 setup 起的后台进程活到准则，漏了“脱离进程组”：每条命令结束时它的整个进程组都被杀 | `8a81802` 改为只说脱离进程组的进程（diff 里有）。之后的检查对照 tower-verify 的 `lib.rs` 与 `bench.rs`，认为已改、属实 |
| F-141 | 低 | 否（基线已有，`a3062b5`） | 门禁在 `7c8d07b` 上失败一次：`finish_submitted` 先 `forget_run`、后 `verify::spawn`，退出落在两者之间时，验证或预检会在已退出的 Tower 里开始 | `8a81802` 登记，状态 IN_PROGRESS（diff 里有）。修复在 `wp/fr-quit`（`d4d89c0` 测试，`b2390b2` 修复，`2239227` 正向对照，`7312e08`、`1d55aef` 证据），经 `9ba08f5` 合入：`shutdown` 在验证表的锁里设只进不退的 `Inner::quitting`，`start` 与 `preflight` 在同一把锁里看到它就不启动。`73ba374` 把这一行改为 IMPLEMENTED，缺文档一项（diff 里有） |
| F-143 | 低 | 否（基线已有，`a3062b5`） | 工作区补跑里 `flow` 的 `the_phone_page_answers_with_the_pairing_token_only` 失败：两次 `apply_remote` 不串行，关掉局域网之后，手机页面最多还会在局域网上以明文令牌监听约 20 s | `73ba374` 登记，DEFERRED，修法是加锁、在锁里读设置（diff 里有）。`3f30c47` 按 PR3-4、PR3-5 改了这一行。仍开着 |
| F-141 评审 1 | minor | 未标 | 证据里“退出后你的操作”一节不全（继续保留了交卷的 Goal，暂停卡片上的 Reverify 与 InstallWithNetwork，对任何原因暂停的 `retry_verify`），也漏了一个代价：修复前，晚到的回答在验证已转为 Verifying 时由下次启动接着执行，修复后被丢掉 | 证据在 `1d55aef` 重写，经 `9ba08f5` 合入。代码没改，记在 F-141 的余下和 ROADMAP 第 14 项，仍开着。面向用户的文字把它说宽了（PR3-2） |
| F-141 评审 2 | minor | 未标 | 窗口的起点是 `forget_run`，不是 Claimed；“本工程把窗口拉宽了”不准 | `1d55aef` 改了 F-141.md 的 “The defect”，diff 里有“did not widen the exposed window”，经 `9ba08f5` 合入 |
| F-141 评审 3 | minor | 未标 | “排队的验证只能由 preflight 先记下基线结果后放出”这条论证有漏洞，F-093 给出更强的论证 | `1d55aef` 换成 F-093 的论证（diff 里有），经 `9ba08f5` 合入 |
| F-141 评审 4 | minor | 未标 | 修复后，测试的 preflight 一半分不清“被标志拒绝”和“本来就提前返回” | `2239227` 在 `shutdown` 之前加断言（只改测试，10 行），经 `9ba08f5` 合入。它是对 preflight 前置条件的静态照抄（R-4） |
| F-141 评审 5 | minor | 未标 | CHANGELOG、docs/17 第 91 与 146 行和 FINDINGS 都没有 F-141 | `73ba374` 写入，不在合并提交 `9ba08f5` 里（PR3-7 (c)） |
| PR3-1 | 低 | 是 | 记录多处以第三轮为依据（F-120、F-123、F-124、F-142、ROADMAP:167、门禁 README），可仓库里没有第三轮的原文或摘要；STATUS:30、59、70 和 ROADMAP:155 还说第三轮待做。没有哪个状态靠它，所以定低；如果在入库前就把哪一行升为 VERIFIED，应定为中 | `045ba15` 收入 `final-review-round3.json`、`post-round3-check.json` 和两份脚本，FINDINGS 表头写明 REC3、DOC3、PR3、R- 的来源，STATUS、ROADMAP 的过期行和门禁 README 改为指向 `FINAL_REVIEW.md` 第三轮（diff 里有）。那一节就是本节，不在 `045ba15` 的 diff 里；本节提交之后，这一条才算处理完 |
| PR3-2 | 低 | 是 | CHANGELOG:46、docs/17:146 和 F-141 的余下说，退出期间到达的回答“什么也不启动”。会启动运行的回答和普通的继续照样启动 Agent（F-052）；待评审的 Goal 页面没有 Resume；`retry_verify` 也接受 Claimed | `3f30c47` 改了 CHANGELOG、docs/17:146 和 F-141 的余下，F-141.md 加了 “Answers that start the agent” 一条（diff 里有） |
| PR3-3 | 低 | 是 | F-124 的余下和 SECURITY:150 没有指向 F-142 | `3f30c47`：F-124 的余下加了“（F-142）”，SECURITY 那一句加了 “(an open finding, F-142)”（diff 里有） |
| PR3-4 | 低 | 否（文字早于这次） | SECURITY:31 说未连接 Tailscale 时不提供页面，第 116 行说默认只经 Tailscale，与 F-143 矛盾；F-143 和 Known limits 都没提 | `3f30c47`：两处加括注指向 Known limits，Known limits 加了一行，F-143 写明这两处在那段时间里不成立（diff 里有）；`045ba15` 改了第 31 行括注的措辞 |
| PR3-5 | 低 | 是 | F-143 与门禁 README 说只有一种交错能同时给出观察到的两件事，实际至少还有一种 | `3f30c47`：F-143 写了两种交错和两种结局，门禁 README 改为 “at least two interleavings”（diff 里有） |
| PR3-6 | 低 | 是 | F-142 定为低，依据的 P3 评的是 Known limits 漏写，不是通道本身；检查者只指出依据不对，不替它改判 | `3f30c47` 把 F-142 改为中，写明“集成者按缺口本身判定，没有独立评审”；`045ba15` 改了说明里属性能做什么的措辞（diff 里有） |
| PR3-7 | 低 | 是 | 三处小的夸大：(a) 门禁 README 说 `real_pi` 那个测试在修复分支上 2 of 2 通过，实际是这个二进制的两个测试在一次运行里各过一次；(b) F-141.md 把只有 4 个事件的原因当事实写，红灯检查者的原文说是推断；(c) F-141 一行、STATUS 和 F-141.md 说文档“在合并时写入”，实际在 `73ba374` | `3f30c47` 三处都改了（diff 里有） |
| R-1 | 低 | 是 | 同 PR3-1：第三轮的结论和编号在仓库里无处可查，门禁 README 指向一个不存在的小节，STATUS 第 57、60、61 行与第 59、70 行前后矛盾 | 同 PR3-1 |
| R-2 | 低 | 是 | `8a81802` 原样提交的两份脚本里有一个邮箱地址和一个家目录下凭据文件的路径（没有密钥本身） | `045ba15` 把两份脚本里的凭据文件路径换成 `<local key file, redacted>`，WP6b.md 里的本机用户名换成 `<user>`（diff 里有），FR-01.md、FR-02.md 写明了这处遮盖。据提交说明，新收入的检查 JSON 遮盖了路径，第三轮 JSON 遮盖了用户名；提交说明说路径在四份脚本里遮盖，当前树里带 `<local key file, redacted>` 的脚本是三份（两份之外还有 `final-review-round3.js`），另有 `post-round3-check.json`。邮箱这一半不在 diff 里：`git grep` 在 `045ba15` 上仍在两份脚本的第 13 行找到一个 noreply 地址，提交说明也没提。路径仍在 `8a81802` 的历史里，`045ba15` 的说明写了这一点 |
| R-3 | 低 | 是 | F-141.md 把评审记为通过，没有转录评审者的保留（证据有几处不精确，评审者没有判为虚假陈述，写明调用方可以推翻），也没有记集成者的裁定 | `3f30c47` 在 F-141.md 加了这条保留的译文和裁定：集成者不推翻；两处都在合入前的 `1d55aef` 改了，改后没有再评审（diff 里有） |
| R-4 | 低 | 是 | F-141.md 对正向对照的描述略宽：它是对 preflight 加锁前提前返回的静态照抄，不是行为对照；`start` 在读标志前没有前置条件 | `3f30c47` 收窄了描述（diff 里有）。评审者的第二种做法，即行为对照，没有加 |
| R-5 | 低 | 是 | F-141.md 说 lib 224/228，失败的四个 fake engine 测试在 `7c8d07b` 上也失败，既没有点名，也没有日志 | `3f30c47` 点名了四个测试，并改为说红灯检查者在 `7c8d07b` 上没有点名其他测试；`045ba15` 收入 `evidence/f141-rerun-lib.txt`，224 passed、4 failed，失败的正是点名的四个。这个文件没有写是在哪个提交上跑的 |
| R-6 | 低 | 是 | 同 PR3-7 (a) | `3f30c47` 改为在 `2239227` 上一次重跑，`real_pi` 两个测试 2 of 2（diff 里有） |

各行的状态。之后检查的真实性视角对六行的裁定（`post-round3-check.json` truth 的 rulings 第三部分），照抄：

- F-120：IMPLEMENTED。红灯、评审、合并三项都在；文档 `2d40cb0` 是实施者写的，没有经文档整合分支，按表头字面不满足。
- F-123：IMPLEMENTED。文档由集成者直接提交，按字面不满足。
- F-124：IMPLEMENTED。同 F-123。
- F-141：IMPLEMENTED。独立红灯在 `d4d89c0` 上 3/3 行为失败，两条通道各自也红；独立评审对 `7312e08` 的结论是 pass，之后到合入的头部只多了测试和证据，按表头的评审规则算数；修复已经 `9ba08f5` 合入；只缺文档一项，因为 CHANGELOG 和 docs/17 是集成者写的。余下在这一行“问题”的范围之外，所以不是 IMPLEMENTED（部分）。
- F-142：DEFERRED。定为低的依据有疑问（PR3-6），状态本身没问题。
- F-143：DEFERRED，低。机制对，基线也已有；“只有一种交错”说过了（PR3-5）。

第三轮记录领域对 F-120、F-123、F-124 给了两种读法（`final-review-round3.json` records 的 `rulings`）：

- 按本意读（面向用户的文字与修复分开写、有独立检查即可），并且本轮文档领域认定文字属实，三行都可以是 VERIFIED，F-123、F-124 不是“部分”，余下都在范围之外。F-120 另有一个前提：文档领域确实查了 `2d40cb0` 写的 CHANGELOG 一行和 docs/17 一句；文档领域的 (c) 部分说它成立。
- 按表头字面（必须经 `wp/docs-1/2/3/5` 合并），三行都只能是 IMPLEMENTED，缺文档一项，而且现有分支补不上。
- 不论哪种读法，改为 VERIFIED 之前都应先在表头写明终审对文字的检查算数，否则会重演 FR-22。F-120 最依赖读法：表头的排除句按“谁写的”排除，事后的独立检查改变不了 `2d40cb0` 是实施者写的。

表头的规则没有改。`VERIFIED` 要四项、文档一项要经文档整合分支的那条规则，从 `7c8d07b` 到 `045ba15` 一字未动；同一段末尾的来源说明在 `8a81802`、`73ba374` 补了 F-141–F-143 的来源，`045ba15` 在上一段补了 REC3、DOC3、PR3、R- 的来源。三行因此都留在 IMPLEMENTED，与上面两种读法里的字面读法一致。

F-142 由低改为中，是集成者在 `3f30c47` 自己判定的，不是独立评审的结论：之后的检查只指出原来的依据对不上，写明“不替它改判”（PR3-6）；这一行的处置也写了“没有独立评审”。

### 5. 门禁

`7c8d07b`（`evidence/gate-7c8d07b/`；README 由 `73ba374` 写入，`3f30c47`、`045ba15` 改过）：

- `tools/pre-push.sh </dev/null`：23 min 10 s，exit 1，停在 `cargo test --workspace`。`infra` 19/20，失败的是 `a_verification_queued_behind_a_preflight_does_not_start_after_quit`（`infra.rs:669`，“nothing verified it after the quit”），即 F-141。
- 补跑（`rerun.log`）：这个测试单独跑 5 次，都通过，1 分钟负载 7.26–18.95。整个工作区加 `--no-fail-fast`，cargo exit 101，期间另一个工作树在跑一套测试。`flow` 49/50，失败的是 `the_phone_page_answers_with_the_pairing_token_only`（`flow.rs:1234`），即 F-143。`real_pi` 1/2，失败的是 `a_test_edited_to_pass_is_held_for_the_human`：30 s 内没有结论，Goal 仍在 Verifying，用的是脚本化的模拟模型；README 说它在 `2239227` 上的一次重跑里通过（`real_pi` 两个测试 2 of 2）。README 说这次 `infra` 通过；完整性视角从日志末尾只列出 `flow` 与 `real_pi` 两个失败目标推出这一点，真实性视角说 `-q` 的输出看不出哪个二进制是 `infra`。扩展测试 43/43。
- e2e（`rerun-e2e.log`）：425 passed，17 failed，78 skipped，2 did not run，负载 90–129。README 说 17 条失败每一条都是超时、页面关闭或 Vite 的 “Importing a module script failed”，没有一条是布局数值算错；完整性视角说是超时、页面关闭，或者 expect 等待 10 s 后找不到元素（日志里有两处 `element(s) not found`）。`apps/desktop/src` 自 `9296c35` 起没有改动。

`73ba374`（`evidence/gate-73ba374/`，`045ba15` 收入）：

- 在集成工作树里跑，本工程没有别的测试在跑；机器是共用的，别的会话在构建和测试 Rust。`tools/pre-push.sh </dev/null`：55 min 40 s，exit 1，开始时负载 30–98，结束时 192。
- 门禁在第一个失败的步骤停下，e2e 之前的各步都通过了：rustfmt、行数上限、安全测试表、clippy `-D warnings`、`pnpm check`、vitest、构建、bundle 预算、文档里引用的大小、工作区测试（`cargo.log`：54 个测试二进制与 doc-test 集，914 passed，0 failed）、生成的绑定没有变化、扩展测试。
- e2e：435 passed，7 failed，78 skipped，2 did not run（17.3 min）。七个是 `flows.spec.ts:277`（一条没有项目可点名的决定行），和 `flows.spec.ts:713` 的六个用例（en 的 PRs open、settled；zh-CN 的 open、settled、nopr、stress）。`e2e.log` 里每一个都是测试超时，没有断言失败：`:277` 在等两个动画帧时用完 30 s（`tauri.ts:69`）；`:713` 的每个用例在逐个走 324 个宽度时，于 `flows.spec.ts:752` 的 `evaluateAll` 用完 120 s。
- 补跑：两个失败的 spec 单独再跑（`e2e-rerun-1.log`，5 个 worker，负载 113–167），`:277` 通过，`:713` 八个用例里三个失败，仍是 “Test timeout of 120000ms exceeded”，停在 `flows.spec.ts:750` 的 `setViewportSize` 或 `752` 的 `evaluateAll`。`:713` 用一个 worker 再跑（`e2e-rerun-2.log`，负载 25–100），8/8 通过，3.5 min。同一个测试在 `7c8d07b` 的 e2e 补跑里也在同样几行超时。
- README 的结论：整个门禁在这台机器上没有一次跑通；每个失败都是负载下的超时，再跑时通过。

没有一次完整门禁干净跑通的记录。`7c8d07b` 与 `73ba374` 两次都是 exit 1；STATUS:30 与 ROADMAP:155 也把“完整门禁整体一次通过的记录”列为还剩的事。`73ba374` 之后到 `045ba15`，`git diff --stat 73ba374 045ba15 -- crates extensions apps tools .github` 为空，改动只在 `docs/`、`SECURITY.md` 和 `CHANGELOG.md`；仓库里没有 `045ba15` 上的门禁记录。

### 6. Goal 中心性与约束

- Goal 中心性：`7c8d07b..045ba15` 里，`crates extensions apps tools .github` 下只有 F-141 的修复（`git diff --stat`：`inner.rs`、`lib.rs`、`run/mod.rs`、`verify/mod.rs`、`verify/tasks.rs`，68 行增、2 行删，`run/mod.rs` 的 54 行是测试）。修复是 Supervisor 内部状态 `Inner` 上的一个字段 `quitting`（`AtomicBool`）：`shutdown` 在验证表的锁里置位，`start` 与 `preflight` 在同一把锁里读。这些改动都在 tower-supervisor 里，没有碰 tower-core、tower-store 和 `apps/`，所以没有新的实体、事件种类、迁移或 Tauri 命令；`apps/desktop/src/gen` 没有改动。已声明完成的 Goal 在退出时留在原状态，下次启动由 `recovery` 验证（F-141 一行）。
- 合入的代码：完整性视角核对过，`9ba08f5` 合入的正好是评审过的代码加 `2239227`，patch-id 相同；合并时没有手工解决冲突；`8a81802`、`73ba374` 只改文档。重读修复，没有找到评审漏掉的启动路径；`project_check` 与 `setup_workspace` 不受标志约束，运行一侧在 F-052，F-141.md 都写明了。
- 不变量“证据只在它被验证的范围内有效”：仍开着的同类通道都已登记，F-132（高）、F-133（中）、F-134（低）、F-142（中），都是 DEFERRED。
- 约束：
  - 没有推送：本地的远程跟踪引用里，没有一个包含 `7c8d07b` 或之后的提交（`git branch -r --contains`，没有先 fetch）。
  - 没有跟踪本地工具配置下的文件（`045ba15` 上 `git ls-files` 计数为 0）。
  - 没有提高预算：`tools/` 没有改动。
  - 测试没有削弱：这段里删掉的 2 行都在产品代码里（`lib.rs` 一行注释，`verify/mod.rs` 一行条件）；`2239227` 只在一个测试里加断言和只读的 store 读取（完整性视角）。
  - CHANGELOG 有 F-141 的条目（`73ba374`，`3f30c47` 改过）；README 两份由 `8a81802` 同改一句，之后的检查认为互为镜像。
  - 遮盖：R-2 的凭据文件路径与本机用户名已从当前树去掉，历史里仍有；邮箱没有改（见第 4 节 R-2）。

### 7. 未覆盖

- `3f30c47`、`045ba15` 的新文字是否属实：本节没有判断，由本节之后的检查核对（第 8 小节）。
- 完整门禁：没有一次干净跑通的记录（第 5 节）。时序敏感测试在集成树上各跑 5 次也没有做（STATUS:30）。
- 真实退出 App：没有人跑过。F-141 的评审、红灯检查和之后的检查都只读了退出路径；F-141.md 也写了 “a real app quit (the exit path was read, not run)”。
- 手机端：没有实测；F-143 的两种交错只读了代码，没有确定性复现。
- Linux：FR-02 之后没有编译或重跑（STATUS:30、ROADMAP 第 10 项），`procs.rs` 的非 macOS 分支仍没人编译过；第三轮和之后的检查都没有在 Linux 上编译或运行；F-141 的改动没有平台相关的代码，也没有在 Linux 上跑。
- 性能：`PERF.md` 末节在忙碌的机器上只能排除约 25% 以上的变慢（噪声约 ±6 s）；本节的输入里没有之后的重测。
- 真实 Pi、真实 ACP 适配器没有跑；没有经 Tower 跑 Go 项目（第三轮文档领域）。
- F-133–F-140 和 F-142 的攻击没有复现（第三轮记录领域）；之后的检查没有重跑任何红灯或绿灯。
- 负载下的超时：`real_pi` 那个测试、`isolation` 的端口测试、lib 的 fake engine 测试、e2e 的 `flows.spec.ts:277` 与 `:713`，只被记为负载下的超时，没有登记，也没有人确认它们是不是缺陷。
- F-141 评审 1 的代码没改（F-141 的余下、ROADMAP 第 14 项）；评审 4 的行为对照没有加。
- 来源无法核对的：第二轮 JSON 的原件没找到；`fr-fixes.json`、`fr02-round3.json` 只比到临时目录里的副本；三份 .js 脚本和 `f141-review.json` 是否原样，原件不在临时目录里，按规则也没有读本地工具配置；`045ba15` 收入的两份 JSON 和两份脚本是否原样，没有输入核对过；`f141-rerun-lib.txt` 没有写在哪个提交上跑；F-141.md 里实施者自己的其他数字没有日志。
- docs-1、docs-2 当时有没有独立的文档检查：没有记录（第三轮记录领域）。

### 8. 本节之后的核对与改正（集成者写）

本小节由集成者写，不是第 1–7 小节的写入者写的。第 1–7 小节一字未改，下面的改正都记在这里，改的是别的文件。开头引文里“本节没有暂存或提交”说的是写入时的状态，本节与本小节在同一个提交里入库。

做法：写入者完成后，同一次评审（脚本 `evidence/final-review-round3-record.js`）并行运行两位只读核对者，他们既不是写入者，也不是集成者。原始结果在 `evidence/final-review-round3-record-check.json`：`written` 是写入者的回报，`section` 与 `claims` 是两位核对者的结果；本机用户名换成了 `<user>`。两位都没有跑 cargo、pnpm 或门禁。

- 节内核对（`section`，CHK-1–CHK-8）：对照三份 JSON、门禁文件与 `git show`，核对第 1–7 小节的每一句。结论是 holds with findings。核对者自己按通过规则判了一次，也是通过，与第 1 小节相同。8 条都是低级。
- 说法核对（`claims`，CHK-101–CHK-108）：对照代码和文件，核对 `3f30c47`、`045ba15` 新写的每一句；也核对了遮盖，跑了 `node tools/security-tests.mjs`（444 条）。结论是 holds with findings：一条中级（CHK-101），其余低级。它按通过规则的判断，节录原文如下：“按规则判为通过（我的判断）……唯一的中级是 CHK-101：同一个已登记的基线缺陷 F-143……按‘已登记的基线缺陷（任何状态）不阻断’这一条，它不阻断……但 F-143 的问题栏、按约 20 s 定下的‘低级’，以及 SECURITY Known limits，都应在关闭第三轮之前补上……如果集成者认为这是另一个没有登记的缺陷，那么按规则 (c) 它会是一条阻断的中级。”

CHK-101 的处理：集成者读了 `lib.rs` 的检查循环，以及 `settings_api.rs` 里的 `apply_remote` 与 `remote_applied`。它和 F-143 是同一个根因：两次 `apply_remote` 不串行，检查用的是保存前读到的设置。本提交把它并入 F-143：

- 问题栏补了两种情形。一是关掉整个页面：没有时间上限，Settings 却显示已关。二是重新签发令牌：旧令牌在约 20 s 内仍然有效。
- 严重度改为中。这是集成者判定的，没有独立评审。
- SECURITY.md Known limits 里那一行重写，列出三种情形。第 31 行和测试表那一行的括注改为只指向它。

这两种情形只读了代码，没有复现。F-143 仍是 DEFERRED，修复在第三轮关闭之后作为单独的工作包做。说法核对者提出的条件，即“在关闭第三轮之前补上”，就是由本提交完成的这一并入。

对第 1–7 小节的改正（都是低级）：

- CHK-1：第 4 小节 PR3-1 与 R-1 两行说，`045ba15` 把门禁 README 改为指向本节，这不对。`045ba15` 删掉了门禁 README 里指向第三轮的那句，改为指向 `../gate-73ba374/`。STATUS 与 ROADMAP 那几行确实改为指向本节。
- CHK-2：第 1、7 小节说的第 8 小节，就是本小节。
- CHK-3：第 7 小节说“F-133–F-140 和 F-142 的攻击没有复现（第三轮记录领域）”，这句有两处不对。第三轮记录领域只说了 F-133–F-140；F-142 在 `7c8d07b` 上还不存在。F-142 那一行写的是“已演示”：FR-02 第四次评审在 git 层面演示过，没有经 Tower 跑一次验证。
- CHK-4：第 1 小节把“6 次对 1 次”归给“lib 里的几个 fake engine 测试”，不准。这个计数是 `honest_blocked_submit_pauses_goal_without_verifying` 之外一同失败的测试，其中的 `procs::tests::only_the_sandboxs_own_processes_are_stopped` 不是 fake engine 测试；`honest_blocked…` 本身在两边的每一次失败里都有。第 7 小节列的负载超时也不全，还漏了：那个 procs 测试；`b2390b2` 上 `infra` 的三个测试（`infra.rs:112`）；caches 的计时测试；F-141.md 那次运行里 `flow` 22/50、`identity` 2/12 的失败。没有哪份输入确认这些是缺陷。
- CHK-5：第 6 小节说“邮箱没有改”，成立但不全。`045ba15` 收入的 `post-round3-check.json` 在 R-2 的证据原文里又带进了这个地址一次。这个地址是一个公开的 noreply 地址，不是用户的邮箱，集成者有意保留。
- CHK-6：第 6 小节“仍开着的同类通道都已登记”是全称说法，没有哪份输入列举过这一类。按输入只能说，已知的同类通道都已登记：F-132、F-133、F-134、F-142。
- CHK-7：几处小的不准。
  - 第 2 小节“逐行读了 F-120、F-123–F-140”是文档领域的说法；记录领域对 F-125–F-131 只核对了行号。
  - 第 4 小节对六行的裁定是转述，不是照抄。
  - `045ba15` 补的来源在 FINDINGS 第 14 行，属于“证据等级”一节。
  - 第 5 小节的负载是某一时刻的 1/5/15 分钟负载，不是整次运行的负载范围。
- CHK-8：STATUS、ROADMAP 和 FINDINGS:14 都指向本节，单看 `045ba15` 时它们指向空处。本节与 `045ba15` 一起合入，PR3-1、R-1 随这次合入关闭。

`3f30c47`、`045ba15` 里核对出的其余低级问题，本提交一并改了，改后没有再核对。停止规则是：只有中级或高级问题才再核对一轮。

- CHK-102：F-142 的严重度说明里，原来说属性“只能”经内建转换与二进制标记起作用，说过了。现在改为列出不经配置也能起作用的几类：内建转换、二进制标记、`whitespace`、内建的 diff 与合并驱动。“比 F-132 窄、定为中”不变。
- CHK-103：F-141.md 对四个 lib 失败的描述改为照日志写：Goal 仍是 Ready、等 trace 事件、Goal 仍是 Running，共三种。也写明了 `f141-rerun-lib.txt` 是在 `2239227` 上跑的。
- CHK-104：docs/17、CHANGELOG 和 F-141 的余下补了两处。一是因这次退出本身暂停、交卷被保留的 Goal，由下次启动的 `recovery` 继续并验证。二是联网安装的批准仍会记下。F-141.md 的 “Answers that start the agent” 补了 Retry 与 Send CI failures。
- CHK-106：STATUS、ROADMAP 与门禁 README 写明，`:713` 要用单个 worker 才全过。README 的负载改为 1/5/15 分钟的三个值。
- CHK-107：F-141.md 中，正向对照里 Claimed 那一半改为它实际能说明的内容。第 5 条处置写明，FINDINGS 的那一行在合并前的 `8a81802` 就已登记。评审保留意见的译文 “were wrong” 改为 “were imprecise”。

两位核对者按通过规则都判通过。说法核对者的判断带一个条件，即 CHK-101 要并入已登记的 F-143，本提交满足了这个条件。各部分的检查范围：第三轮看 `7c8d07b`；之后的检查看 `7c8d07b..73ba374`；两位核对者看 `3f30c47`、`045ba15` 与本节第 1–7 小节。本提交自己的改动（上面各条与 F-143 的扩大）没有再经独立核对。
