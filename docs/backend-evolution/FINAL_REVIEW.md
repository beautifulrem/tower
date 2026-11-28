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
