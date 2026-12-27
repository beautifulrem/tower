# 7 · 目标

> 每个 PR 一份目标，编号和 [`6-plan.md`](6-plan.md) 相同。计划写做什么、改哪里、多大；这里写**怎样算做完，拿什么证明**。同一件事不在两处各写一遍：两边同一个编号合起来，就是一份完整的合同。

## 7.1 怎么读

| 写法 | 意思 |
|---|---|
| **C1** | 一条标准。后面的命令在仓库根目录跑，退出码是 0 才算过 |
| `vitest 路径` | `pnpm --dir apps/desktop exec vitest run src/路径` |
| `nextest 包 名字` | `cargo nextest run -p 包 -E 'test(名字)'` |
| `e2e 名字` | `tools/e2e.sh -g '名字:'`〔外〕。用例的标题以这个名字开头 |
| `e2e fleet-2` | 同上。这样的名字是 [`4-pages.md`](4-pages.md) 的一条验收，内容在那里 |
| `webview 场面` | `tools/webview/run.sh 场面`〔外〕。1.6 做出来以后才有 |
| `gone 路径…` | 这些旧文件都不在了：`test -z "$(cd apps/desktop/src && ls -d 路径… 2>/dev/null)"`。它们的单元测试也一起走 |
| 〔外〕 | 在 Tower 的验证沙箱里跑不了，见 §7.3 |
| （人） | 自动化查不出来，要人看一眼或试一次。没有命令的条目都是这一种 |

为什么每条都点名一个**新的**文件或用例：`vitest run` 找不到文件会失败，可 `-t` 找不到名字照样通过；`cargo nextest` 一条都没选中会失败，`cargo test` 不会。照这样写，每条命令在改动之前都是不过的，做完才过。

没有写“先完成”的：第 0、1 阶段里互不依赖；其余阶段按编号，接着上一个做。

不带 § 的数字是 PR 的编号（4.1），带 § 的是章节（§4.1）。§2 到 §5 在同名数字开头的文档里：§4.1 在 [`4-pages.md`](4-pages.md)，§5.9 在 [`5-architecture.md`](5-architecture.md)。

## 7.2 每份都带上的

**约束**

1. 只做这一个编号。看到别的毛病，写进报告，不顺手改。
2. 动手前读完：计划里那一行，这一份里“读”后面的各节，原型里的那一页。第 0 阶段修的是旧界面，不对原型；第 1 阶段没有画面。两处说法不一致，或者和代码不符，停下来问。
3. 用例先红后绿。点名的用例先在改动前的代码上跑一次，看它因为要修的那个毛病而不过，把那次输出贴进 PR。测的是新模块、新类型时，第一次红只会是找不到文件或编译不过，那也算；能临时接到旧代码上的，再接上去跑一次，贴那次的。
4. 不放宽已有的断言，不跳过用例，不加固定的等待，不抬上限，不加依赖。
5. 换上新的，同一个 PR 里删掉旧的。不留 `v2`、开关、兼容层、注释掉的代码。
6. 界面上，Agent 说的和验证过的分开。绿只给验证器的结论，琥珀只给等你的决定。
7. 界面上的字中英都有；原型里有的照抄，不改写。
8. 一次提交只做一件事，说明写哪里不对、为什么这样改。

**共同的标准**

| 查什么 | 命令 | 沙箱里 |
|---|---|---|
| 类型 | `pnpm --dir apps/desktop check` | 能 |
| 界面的单元测试 | `pnpm --dir apps/desktop test` | 能 |
| 打包、体积、行数、文档里的数字 | `pnpm --dir apps/desktop build && tools/bundle-budget.sh && tools/doc-numbers.sh && tools/line-limit.sh` | 能 |
| 写法，1.2 起 | `node tools/ui-rules.mjs` | 能 |
| 动了 Rust 时 | `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo nextest run -p tower-core -p tower-ast -p tower-store -p tower-desktop` | 能 |
| 动了监督进程时 | `cargo nextest run -p tower-supervisor` | 不能 |
| 整套 | `tools/pre-push.sh </dev/null` | 不能 |
| 合入 | PR 的 `check` 变绿 | 不能 |

**范围**：计划里“改哪里”那一格的文件（第 4 阶段的表没有这一格，就是那一行说到的、要删的文件，和引用它们的文件），加上它们的测试、词典、样式、生成的类型，`docs/` 里说到这件事的段落，和两份 README 与 `docs/17` 里的体积数字。加、改后端命令时，还有它在外壳里的登记（`apps/desktop/src-tauri/src/lib.rs`、`commands_ops.rs`）、界面的 `api.ts` 和假后端 `e2e/tauri.ts`。改传给界面的类型时，还有定义它的 `crates/tower-core/src/view.rs`、`ops.rs`，和后端拼出它的每一处：不然编译不过。

**不许碰**：`tools/bundle-budget.sh`、`tools/line-limit.sh`（例外只有三个：11.2 收紧上限；6.6 改它认目标页文件名的那两行；你选了 §6.4 的甲，那一次临时抬高和 3.7 改回来）；`.github/`（0.2、11.3 除外）；`crates/tower-supervisor/src/seatbelt_*.sbpl` 与 `sandbox/`；已接受的 ADR（例外只有两个：6.2 给 ADR-020 的状态行加一句“Amended by ADR-255”；11.5 改它们指向 `docs/redesign` 的几处）。

**停下来问**

- 不算测试，改到了计划里“约”的两倍。锁文件和生成的类型也不算。
- 要抬上限、放宽断言、跳过用例或加依赖才做得成。
- 要动范围以外的文件才做得成。
- 一条标准按字面做得到，可你看得出它没有证明这件事。

**预算**：用项目的默认值。到了“停下问你”的那条线，它会带着已经做到哪来问，那时再决定加不加。

## 7.3 在哪里跑

Tower 验证时把命令关在 macOS 的沙箱里，而沙箱里不能再开一个沙箱：`sandbox_apply: Operation not permitted`，退出码 71。这个仓库自己的不少测试正要开沙箱，端到端测试还要开 WebKit。用 Tower 真实的验证沙箱配置试过（2026-12-25，提交 b57f5d2）：

| 命令 | 结果 |
|---|---|
| 上表写着“能”的（`ui-rules.mjs` 还没有，除外） | 全部通过 |
| `cargo nextest run -p tower-supervisor --lib` | 236 条里 186 条通过；另外 50 条要再开沙箱、要硬链接或要连本机端口，不过 |
| WebKit、`tools/e2e.sh` | 起不来 |

所以：

- **交给 Tower 做**：没有标〔外〕的填成命令标准；〔外〕的合成一条人工标准“沙箱外的都过了”，你看 CI 或自己跑一次再勾。项目的准备命令填 `pnpm install --frozen-lockfile && cargo fetch --locked`。先合 0.26（已写好）：在那之前，点名新用例的 `nextest` 标准会被误报成高严重度的发现，每次都要你点一下“我已确认”。`grep`、`test` 开头的标准，合同页会提醒“只检查文本或文件是否存在”：它们只用来证明旧文件没了、版本对了，行为由同一份里的用例证明，照填。
- **交给别的 Agent 工具做**：只要它的命令不关在沙箱里，全部照跑。Codex 默认也用 macOS 沙箱，会碰到同一件事。跑监督进程的测试时，`TMPDIR` 不要设在家目录下（Cargo 会一路往上读到 `~/.cargo/config.toml`），`node` 要是真的程序，不是 mise 那样的垫片：前者会让 20 条用例不过，后者 1 条。
- **写监督进程的新用例时**：能做成纯函数的，测纯函数；要一个监督进程的，用 `schedule::tests::supervisor`，要看它发出了什么就用 `supervisor_with(tmp, sink)`（3.1 加）；只要不跑目标、不验证、不连端口，在沙箱里也过。手机接口测处理函数本身，不起服务。没有标〔外〕的 `nextest tower-supervisor …` 都照这个写；做不到就在 PR 里写明，改标〔外〕。

## 7.4 一份填好的合同

以 0.4 为例。左边是 Tower“新建合同”里现在的字段名。“每行一条”的几格现在打不进空格和换行（0.18），整段粘贴就行。

| 字段 | 填 |
|---|---|
| 目的 | 选字时的回车不提交 |
| 终态 | 用拼音、假名打字，选字时按的 `↩`、`Esc`、`⌘↩` 只给输入法用：不发送、不开始、不关闭，字都在 |
| 约束（每行一条） | §7.2 的八条 |
| 命令 C1 | `pnpm --dir apps/desktop exec vitest run src/lib/__tests__/composing.test.ts` |
| 命令 C2 | `pnpm --dir apps/desktop exec vitest run src/components/__tests__/composingKeys.test.tsx` |
| 命令 C3 | 0.4 的 C3，整行照抄 |
| 命令 C4 至 C6 | 共同的标准里：类型、界面的单元测试、打包那一行。没动 Rust，也还没有写法检查 |
| 人工 C7 | 0.4 的 C4：在真的应用里用拼音把那几处各试一次 |
| 人工 C8 | 沙箱外的都过了：PR 的 `check` |
| 可以改 | `apps/desktop/src/lib/keys.ts`、`apps/desktop/src/views/Overview.tsx`、`apps/desktop/src/views/goal/SteerBox.tsx`、`apps/desktop/src/views/review/**`、`apps/desktop/src/components/Palette.tsx`、`apps/desktop/src/components/LookSteps.tsx`、`apps/desktop/src/components/DecisionCard.tsx`、`apps/desktop/src/**/__tests__/**`、`apps/desktop/e2e/**`、`docs/**`、`README.md`、`README.zh-CN.md` |
| 不能改 | `tools/bundle-budget.sh`、`tools/line-limit.sh`、`.github/**`、`crates/tower-supervisor/src/seatbelt_*.sbpl`、`crates/tower-supervisor/src/sandbox/**` |
| 停止条件 | §7.2 的四条 |
| 前置依赖目标 | 这里只能勾 Tower 里已有的目标。0.1 也是在 Tower 里做的，就勾它；它已经合进主干，就留空 |

交给别的 Agent 工具时，把这段话贴进去，换掉编号：

```
做 docs/redesign/7-goals.md 的 0.4。

不带 § 的数字是 PR 的编号，带 § 的是章节。
先读：CONTRIBUTING.md；docs/redesign/6-plan.md 里 0.4 那一行和 §6.3；docs/redesign/7-goals.md 的 §7.1、§7.2 和 0.4；0.4 里“读”后面的各节。
从最新的 main 开一个分支。先写点名的用例，在没改的代码上跑一次，确认它们因为要修的毛病而不过，留下输出。再改代码，直到 0.4 的标准和 §7.2 的共同标准全部通过。
遇到 §7.2“停下来问”里的任何一条就停下来，说明卡在哪、你建议怎么办。
做完报告：每条标准跑了什么、结果是什么；哪些没有跑、为什么；增删多少行；删了哪些旧文件；看到了但没有改的别的毛病。
```

一次做一整个阶段，把第一句换成“依次做 docs/redesign/7-goals.md 第 1 阶段的全部目标，一个编号一个分支、一个 PR；上一个合入以后再开始下一个；阶段末尾核对 6-plan.md 里这个阶段的出口”。

## 7.5 总目标

**目的**　让一个人同时看管十几个 Agent，不靠读对话，也不会答错、漏看、误收。

**完成时**

1. 打开 Tower，三秒内答得出 `docs/00` 的五个问题。
2. 处理一件等你的事不换页；从读改动到验收是一页。
3. 不能做的事，按之前就看得到原因；同一个目标在列表、纸、通知、手机上说的是同一句话。
4. 仓库里只有一套界面，比现在小三成。

**标准**

- **C1**〔外〕`tools/e2e.sh`：全部通过。[`4-pages.md`](4-pages.md) 有 67 条验收，其中 6 条标着（人）；另外 61 条各有同名的用例，`node tools/ui-rules.mjs` 会核对。
- **C2** `test "$(find apps/desktop/src \( -name '*.ts' -o -name '*.tsx' -o -name '*.css' \) -not -path '*/gen/*' -not -path '*/__tests__/*' -exec cat {} + | wc -l)" -le 18000`。现在是 24,970。
- **C3** `tools/bundle-budget.sh` 按收紧后的上限通过：全部脚本 153,600，样式 16,384。
- **C4** `webview` 的全部场面，在能找到的最老的机器和系统上通过。
- **C5** `test ! -d docs/redesign`：设计已经并入平常的文档，说的都是现在。
- **C6**（人）找一张有十几个目标的真实桌面，请一个没有看过设计的人答那五个问题，掐表。

**做到哪算哪**：每个编号合入以后，应用都是完整能用的，所以在任何一处停下都不留半成品。

## 7.6 第 0 阶段 · 止血

### 0.1 中文断行的修复合进主干

完成时：中文提示不再从词中间断开；后面的改动都从这一版开始。

- **C1**〔外〕分支 `fix/chinese-line-breaks`（提交 4914482）的 PR 变绿并合入。改动和用例都已写好。
- **C2**（人）推送和合并由你点头。

### 0.2 端到端测试换到新的 WebKit，Solid 停在 1.9

完成时：测试跑在新的 WebKit 上；Dependabot 不再每月提一次 Solid 2。先完成 0.1。读 §5.2。

- **C1** `node -p 'require("./apps/desktop/node_modules/@playwright/test/package.json").version' | grep '^1\.66\.'`
- **C2** `grep -q solid-js .github/dependabot.yml`。旁边写理由和重看的条件（§5.2）。这一行要等 ADR 258 点头；Playwright 那一半不用等。
- **C3**〔外〕先 `pnpm --dir apps/desktop exec playwright install webkit`，再 `tools/e2e.sh`：全部通过，断言没有改。
- **C4**（人）合入以后，看 Dependabot 开着的那个 npm 组的 PR（现在是 #76）：还含 `solid-js` 就关掉，留下同样的理由。只关 PR 不会让它下次不提，起作用的是 C2 那一行。

### 0.3 按键只回答眼前这张卡

完成时：数字键和 `↩` 只作用于你正看着的那一件事。来了更急的，不会顶到眼前来；走到的卡看得见，滚走的卡先滚回来再答；一张卡只答一次；写好的说明跟着按键一起送出。先完成 0.1。读 §2.8，§4.2 的验收 2、3。

- **C1** `vitest views/__tests__/decisionKeys.test.tsx`：眼前是 A 时插进更急的 B，按 `1` 送出的是 A 的编号，`↩` 打开的是 A 的目标；A 被别处收走以后，600 ms 内 `1`、`↩`、`R`、`H` 都没有作用；连按两下 `1` 只送出一次；假设卡上写了说明再按数字键，说明在送出的内容里（别的卡等 0.6）。
- **C2** `e2e decision-2`，`e2e decision-3`，写在 `e2e/decision.spec.ts`。现在按 `1` 就送出，5.3 起是先选、再按 `↩`：把“答这张卡”写成一个函数，到时只改它，断言不动。目标页上的 `H` 也在这里：推迟的是最上面那张卡，不是后来插进来的。
  - 指针停着不动，自己滑到或滚到它下面的卡不算指向。
  - `J` 走到窗口外的卡，它滚进来，`1` 答的就是它。
  - 当前卡滚到看不见的地方，第一下 `1` 只把它滚回来，第二下才答。

已写好：分支 `fix/decision-keys`（提交 a0a1e99），接在 0.1 后面，还没推。标准和 `tools/pre-push.sh` 都过了。

### 0.4 选字时的回车不提交

完成时：用拼音、假名打字，选字时按的 `↩`、`Esc`、`⌘↩` 只给输入法用：不发送、不开始、不关闭，字都在。先完成 0.1。读 §2.8、§5.5。

- **C1** `vitest lib/__tests__/composing.test.ts`：`isComposing` 为真；`keyCode` 是 229；离上一次 `compositionend` 不到 50 ms。三种都算在组字，其余的按键照常。
- **C2** `vitest components/__tests__/composingKeys.test.tsx`：计划里列的每个输入框，逐个发 `keyCode` 是 229 的 `Enter`、`Esc`、`⌘↩`：没有发送，没有关闭，字还在；再发普通的，照常。
- **C3** 全应用只有一处判断：`test "$(grep -rl isComposing apps/desktop/src --include='*.ts*' | grep -v __tests__)" = apps/desktop/src/lib/keys.ts`
- **C4**（人）在真的应用里用拼音各试一次：新目标的一句话、带句话、评审的意见、命令面板、合同里“亲眼看”的步骤；还有两处没动的表单，git 身份和定时目标。

### 0.5 手机上不能一下加预算

完成时：手机上能回答什么，是一张写明的清单，会写出新一版合同的（提高预算、加时间、再返工一次）都不在里面，只写字、不选也绕不过它。“再按一次”过 6 秒就不算了，暂停和回答都一样。先完成 0.1。读 §4.12。

- **C1** `nextest tower-supervisor the_phone_answers_only_what_is_listed`：对每一种 `Choice` 逐个断言，和 §4.12 的表一致；`match` 没有通配分支。批准只对假设放行，对审批不放行。提问的选项是 Agent 或扩展自己写的，按种类放行，不按 `Choice` 判。没带选项、只有字的，只有提问、扩展的输入框和“可能卡住”收；暂停的卡上这样送，被拒绝，目标还停着。
- **C2** `e2e phone-arm`：按一次“放弃”，过 6 秒再按，只是重新变成“再按一次”，后端什么都没收到。
- **C3**（人）`docs/08:139`、`docs/11:214`、`docs/16:186`、`SECURITY.md:31` 写的和清单一致。

`remote.html` 里的 `DESK_ONLY` 决定哪些选项写“在 Mac 上处理”，要加上提高预算、加时间、再返工一次的中英两种写法。§4.12 还说两下之间至少隔 600 ms，那一条留给 10.2：现有用例连按两下“暂停”。

### 0.6 写给 Agent 的话都送到

完成时：卡上写的字，跟着会让 Agent 接着做的选项送到它那里；别的选项不收，也不会悄悄丢掉。先完成 0.3、0.5。读 §2.7、§4.2，§5.9 的 B2。

- **C1**〔外〕`nextest tower-supervisor a_note_reaches_the_agent_or_is_refused`：CI 失败、暂停、提问，和审批的“拒绝”，各一例，断言 Agent 收到的话里有它；没在跑的，断言下次开始时带上了它。带着字选“重新验证”，被拒绝，卡还开着。
- **C2** `e2e decision-4` 的前一半，`e2e phone-note`：选项和字一起到了后端。后一半（换一个选项时字还在框里）要先选再送，等 5.3 补。
- **C3** 审批被拒时，写的字就在给 Agent 的那句理由里，这一轮就看得到：`grep -q 'a declined approval says what you wrote' extensions/tower-goal/policy.test.ts && node --test extensions/tower-goal/policy.test.ts`

怎么送，分三种：

- **提问，和审批的“拒绝”**：接在选项后面，另起一行，经同一次回答送进去。不能另发一条：那要排到这一轮之后，它在这一轮里交卷，排着的就被丢掉（`acp.ts:632`）。提问本来就是一个文本框，直接接上；审批由 `policy.ts` 把第一行当选项、其余当你的话。Pi 不核对选项，原样交给扩展（照它的源码核过）。别的扩展自己开的选择框不收附言，它只认自己写的选项。
- **其余会让 Agent 接着做的**：先用现成的 `steer` 送这句话，再做选项的事。在 Mac 上，CI 失败的卡上只写字、不选，等于选“把失败发给 Agent 修复”；手机上要先选一项（0.5）。
- **不启动 Agent 的**（放弃、重新验证、联网安装、我已确认、先不管、继续等、暂停）：带着字选它，后端拒绝，写“这一项不启动 Agent，写的字没有地方送；清空再选”。卡和字都还在。

另外：

- 输入框还在今天有的卡上，不加新的。审批的卡没有输入框，后端收得下，界面等 5.3。
- 旧卡不用管：内容变了，后端就关掉旧的、开一张新编号的，答旧编号本来就会被拒绝。
- `flows.spec.ts:1982`、`phone.spec.ts:279,627` 把发出去的内容整个写死了，加上新的这一项，不算放宽。`tests/fixtures/fake_pi.py` 没有会要审批的场面，要加一个。

### 0.7 归档没验收的工作之前先说清

完成时：没有验收过的工作，归档、清理、移除项目之前都写明会失去什么；没说清就删不掉。读 §2.9。

“没验收过”指现成的 `accepted_work(goal)` 是空的（`crates/tower-store/src/events.rs:527`：从没验收过，或者验收过、退回以后又跑过），而又有改动，看最后一次快照的文件数和现成的 `is_workspace_dirty`。不能只看有没有分支：退回以后又改的，分支里没有。已归档的、已放弃的都算。没有改动的，照旧直接清理。

- **C1** `nextest tower-supervisor archiving_unaccepted_work_must_be_said`：待评审的目标，没带 `unaccepted: true` 的归档被拒绝，带回一句“没有写进任何分支，清理时会被删掉”；带上就归档。已验收、已合入的照旧直接归档，合入一天后的自动归档不受影响。
- **C2** `nextest tower-supervisor cleanup_leaves_unaccepted_work_alone`：“全部清理”跳过它；单独清理它，没带 `unaccepted: true` 就拒绝，写明会失去什么；移除项目时还有这样的目标也拒绝，写明是哪几个。从没验收过的、验收过又返工过的，各一例。
- **C3** `e2e archive-asks`：待评审的目标选“归档”，先问一句，写的就是后端带回的那句话。取消，后端没有收到带 `unaccepted: true` 的 `archive`；确认，收到。已验收的不问。
- **C4**（人）`docs/03:91` 与 `docs/findings.md` 的 F-050 改成现在的样子。

对话框是系统的，页面里查不到焦点，假后端按 `plugin:dialog|message` 作答。验收过、退回后又归档的，分支还在，那句话换成“上次验收以后的改动没有写进分支”。`tests/flow.rs:1976` 归档一个待评审的目标，要带上 `true`。

### 0.8 批准保留测试草案不覆盖已有的文件

完成时：批准草案只会新建文件。同名文件已经在了，就不写，并说出是哪个。读 §4.5 的“保留测试”。

- **C1** `nextest tower-supervisor approving_a_draft_never_overwrites`：原文件一个字节都没变，返回的话里有文件名。
- **C2** `nextest tower-supervisor a_failed_holdout_registration_is_said`：给 `projects` 表加一个拒绝更新的触发器，让登记失败；文件没有写下，话里有原因；去掉触发器再批准一次，成功。

### 0.9 改一行，就只变一行

完成时：在评审里改一行再保存，`git diff` 里只有那一行。写不回原样的文件不给改，并写明原因。§4.4 的“自己改几行”里，这里只取“换行符与编码原样”，其余是 7.7。

行尾由 Rust 还原：`write_file` 先读工作区里现在的文件，不是 UTF-8 就拒绝；收到的文字先归成 LF，从头、从尾两边对齐，没改的行照原来的行尾写回，中间改过的一段跟它前一行一样。界面只管不多加末尾的换行。

- **C1**〔外〕`nextest tower-supervisor saving_an_edit_keeps_line_endings_and_the_last_newline`：传进去的是 LF；CRLF 的文件仍是 CRLF，末尾没有换行的仍然没有，`git diff` 只有那一行。
- **C2**〔外〕`nextest tower-supervisor a_file_that_is_not_utf8_cannot_be_edited`：“为了编辑而读”它就被拒绝，写明原因；直接写也被拒绝，文件没变。
- **C3** `vitest views/review/__tests__/editEndings.test.tsx`：末尾没有换行的文件，框里没有多出来的空行，送出去的末尾也没有换行，应用一条建议也一样；二进制文件的菜单里没有“编辑”。

### 0.10 滚动不丢正在写的批注

完成时：在再长的文件里写批注，怎么滚，字、光标和输入法的候选框都在。读 §4.4 的“意见”。

- **C1** `vitest views/review/__tests__/virtualRows.test.tsx`：滚动前后，同一行是同一个 DOM 元素。表格要包在 `.review-diff` 里，并让它的 `getBoundingClientRect` 跟着 `scrollTop` 走，不然 jsdom 里怎么滚都算没滚，改之前就是绿的。
- **C2** `e2e note-survives-scroll`：改动有 500 行的文件，写字，滚 1 px，再滚走、滚回来，字还在。

### 0.11 一项设置读不懂，只丢那一项

完成时：设置里有一项读不懂，只有它回到默认值。

- **C1** `nextest tower-store one_unreadable_setting_keeps_the_rest`：`default_sandbox_tier` 是没见过的值，`max_concurrent` 是一段文字，各一例；别的项全都读回原值，再保存一次，它们还在。旧版不认识的键照旧不保留，不算在这里。

### 0.12 “只改了格式”只说有把握的

完成时：拿不准的一律算内容。读 §4.4 的“一个文件”。

- **C1** `nextest tower-core formatting_only_is_never_a_guess`：Python 移出 `if`、YAML 换父键、字符串里的空格、给 `let x=1+2;` 加空格，都算内容；三行挪走时缩进变了，也算内容；行尾空格、只增减空行，算格式。
- **C2** `nextest tower-ast comments_count_as_content`：只加 `// eslint-disable-next-line`、只加 `# type: ignore` 算内容，同一个文件别处有真改动时也一样；挪动的函数改过注释，不算原样挪动；`split(" ")` 变成 `split("")` 算内容；只重排缩进算格式。
- **C3** `nextest tower-supervisor the_tree_has_the_last_word`：合并两遍结果的那几行提成纯函数；Python 多行字符串里的行尾空格算内容。

三条旧断言写的是旧规矩，要跟着改，不算放宽：`review.rs:384` 改成断言它算内容；`review.rs:385` 的样例去掉挪动时多出的两格缩进，`moved.rs:313` 的样例去掉新加的那句注释，断言不变。

### 0.13 没有验证过，就不说通过

完成时：快照没有验证过时，验收面板不出现“通过”，主按钮按不动，旁边就是“重新验证”；细节没取到时，旁边是“重试”。读 §4.4 的“关口”。

- **C1** `vitest views/review/__tests__/unverified.test.tsx`：没验证过、验证的是旧快照、细节没取到，三种都不写“通过”，按钮都停用并写原因。没有机器标准的目标照旧能验收。
- **C2** `e2e accept-unverified`：同样三种情况下，`⌘⇧↩` 打开面板，主按钮停用；点它，焦点在它上面按 `↩`，后端都没有收到 `accept`。

判断看两样：合同里有机器标准，而 `verified_pin` 是空的（它只在验证过的正是当前快照时才有）。不看每条标准自己的结果：没有机器标准时它也是空的，而后端照收。

### 0.14 绿勾只给作数的通过

完成时：速览、目标的字形、轨迹里“改动前”那一行，绿勾只给当前快照上作数的通过。读 §3.7、§3.8。

- **C1** `vitest components/__tests__/greenOnlyWhenItCounts.test.tsx`：速览里过期的结果，不管过没过，都画成“过期”，也不再写“失败→通过”；已合入而不作数的目标，画成现有的“已合入，没有机器证据”，读屏念“已合入，通过，但不作数”；轨迹里“改动前”那一行用中性的勾和叉，不绿也不红。

轨迹里每次验证的逐条结果照旧，它写着自己的快照。待评审、已验收而不作数的，现有的琥珀感叹号这次不动，随 6.2 改。

### 0.15 轨迹写出结果

完成时：轨迹里每一条“完成”都说成没成；取消勾选写成取消。旧的轨迹也一样，句子是读的时候才写的。读 §4.3 的“轨迹”、§2.15。

- **C1** `nextest tower-core the_trace_says_how_it_went`：验证通过、没过、环境出错没有结论、没有机器标准；准备命令成功、退出码几、没能启动；勾选、取消，各带标准的编号。中英各一句，句句不同。

没有机器标准时，事件里也记着“通过”，不能写成“全部机器标准通过”；`briefing.rs:22-26` 现在就这样写，一起改掉。几条过、几条没过不写在这一句里：每条标准的结果就在它上面各占一行。

### 0.16 比不出来，就说比不出来

完成时：两个快照比不出来时，写明原因，不悄悄换成别的一段。读 §4.4 的“范围”。

- **C1**〔外〕`nextest tower-supervisor a_range_that_cannot_be_compared_is_an_error`：比较两个快照、“上次评审以来”两条路，起点都已经不在了：报错，写明是哪个快照。没有给起点的，照旧从基线算。
- **C2** `e2e compare-fails`：写出原因和“全部改动”；点它，看到全部改动。标题说的那一段就是屏幕上的那一段。

### 0.17 只改名、只改权限的文件能打开

完成时：这样的文件写明改了什么，评审照常能用。读 §4.4 的“一个文件”。

- **C1** `vitest lib/__tests__/diffviewHeaders.test.ts`：只改名、只改权限、二进制、空文件，各一份后端给的 `DiffFile`，都没有改动块。前两种现在会抛错，后两种防退步。
- **C2** `e2e rename-only`：评审里有一个这样的文件时，其余文件照常能看。

后端不说权限变了：到界面这里是“修改”、没有改动块、不是二进制，照这三样写“只改了权限”。只改名的照现在的文件头，§4.4 的写法留给新界面。

### 0.18 “每行一条”的框能打空格和换行

完成时：空格、换行、粘贴的多行，都照你打的留在框里；存下的是去掉首尾空白和空行以后的各行，次序不变。读 §4.5 的“主栏”。

- **C1** `vitest views/__tests__/listFields.test.tsx`：合同与设置里的六个框各一例；打完不离开直接按 `⌘↩`，送出的合同里有最后一行。
- **C2** `e2e contract-2`

### 0.19 每种停下来都有路可走

完成时：不管为什么停下，卡上都有能往前走的选项，也没有两个按钮做同一件事。先完成 0.6。读 §4.2 的“全部的卡”。

- **C1** `nextest tower-supervisor every_pause_has_distinct_ways_on`：没有一个原因同时给“重新验证”和“继续”或“重试”；验证环境出错时正好是“重新验证”“放弃”；它改了依赖时正好是“联网安装”“让 Agent 换个做法”“放弃”。原因用没有通配分支的 `match` 列全。
- **C2**〔外〕`nextest tower-supervisor dependencies_can_be_sent_back`：选“让 Agent 换个做法”，开始一次新的运行；Agent 收到的话写明不联网，点出改了哪些依赖文件，你写的附言也在里面；没有记下联网的批准。
- **C3**（人）`docs/03:79` 的表和代码一致。

新选项的英文是 “Have the agent do it another way”，排第二，手机上能选，能附一句话；照 `SentinelRework` 的做法开始运行。`control.rs:193-196` 不动：`P` 和菜单里的“继续”走那里，这时重新验证是 `docs/03:64` 定的。

### 0.20 在 macOS 27 上往上翻轨迹不再跳

完成时：往上翻的时候，眼前的行不动。读 §5.8 的“轨迹”。

- **C1** `e2e trace-stays`：超过 300 条的轨迹，滚到离顶 20 px，前面补进一页以后，眼前第一行的位移小于 1 px；`.trace-scroll` 的 `overflow-anchor` 是 `none`。滚到 0 时重现不了：那时浏览器以“更早”那个按钮为准。
- **C2**（人）在 macOS 27 的真应用里，翻一段 400 条以上的轨迹。

### 0.21 `G` 走遍每个等你的目标

完成时：按 `G` 一个一个走遍所有等你的目标，再回到第一个。一个目标的几件事，它的页面上本来就全画着；一件一件地走要等 4.8。

- **C1** `vitest lib/__tests__/nextItem.test.ts`：甲有两件、乙有一件，乙排在甲的两件中间：从甲走到乙，再回到甲；眼前的目标刚从名单里消失时，接着走它后面的那个。

### 0.22 运行中不能勾人工标准

完成时：目标在跑的时候，人工标准勾不了，旁边写着为什么。读 §2.9。

- **C1** `vitest views/goal/__tests__/humanCheckWhileRunning.test.tsx`：目标页和验收面板各一例。

### 0.23 评审的文件头一直看得见

完成时：滚到长文件的哪里，都看得见是哪个文件。读 §4.4 的“一个文件”。

- **C1** `e2e file-header-sticks`：滚过 600 行，文件头仍在滚动区的顶上；按 `↑` 走到的行不在文件头下面。

### 0.24 合并队列从 1 数起

完成时：排在最前面的写“#1”。读 §4.7。

- **C1** `vitest views/__tests__/queueFromOne.test.tsx`。`e2e/rich.ts` 里的假数据同时改成后端真会给的编号。

### 0.25 附图的规矩前后一样

完成时：带句话和写合同时，PNG、JPEG、WebP 且不超过 10 MB 的都能附；不收的当场说是哪张、为什么。读 §4.3 的“带句话”。

- **C1** `vitest views/goal/__tests__/steerImages.test.tsx`：粘贴、拖进来、从文件框选，各三张：GIF 和 11 MB 的 PNG 写出文件名和原因，9 MB 的 PNG 收下。样例里的 `save_attachment` 照后端那两句话拒绝。

界面不自己挑格式：文件框的 `accept` 在真的应用里不起作用（wry 不读它），只改那一处没有用。每张只送前 10 MiB 加 1 字节，够后端说出超限。粘贴的东西里同时有文字，而图片不是那三种时，照旧粘贴文字。

### 0.26 点名的用例不在时，说对

完成时：标准点名的用例还没有写，改动前算没过，不算“改动前就已通过”，也不停下来问你。Agent 做完了它还是不在，也算没过。“只留源码”那一遍里它又不在了，就跳过这条标准，不报发现；点名的文件被这一遍拿掉了也跳过。别的都照跑，选中了而没过，照旧报。

- **C1**〔外〕`nextest tower-supervisor a_test_that_no_longer_exists_is_not_a_dependency`：标准点名一条新用例，`cargo test 名字`、`cargo nextest run -E 'test(…)'`、`node --test 文件`、`python3 -m unittest 模块` 各一例。目标进入评审，没有发现；改动前记的是没过；只留源码那一遍没有记录。旧用例 `rust_inline_test_tampering…` 照旧通过：点名旧用例、只靠改了它才过的，仍是高严重度。
- **C2**〔外〕`nextest tower-supervisor a_test_that_was_never_written_is_not_a_pass`：Agent 改好了代码，却没有写点名的那条用例。`cargo test 名字` 的退出码是 0，这条标准仍是没过，输出末尾写明一条都没跑。
- **C3** `nextest tower-supervisor no_tests_selected_is_told_from_the_run`：按命令、退出码、原文三样判断，每种一段原文：
  - 一条没选中，退出码 0：`cargo test 名字`（每行都是 0 passed; 0 failed；整个包一条测试都没有时，被筛掉的也是 0）、`go test -run 名字`（只有 `[no tests to run]`）、`vitest -t`、`jest -t` 和 `npm test -- -t`（只有 skipped）、旧版 Python 的 `unittest -k`（`Ran 0 tests`）。
  - 一条没选中，退出码不是 0：`cargo nextest` 是 4；`pytest` 是 5，点名的文件或用例不在时是 4；`vitest`、`jest` 说没有找到测试文件，Playwright 说 `No tests found`；`cargo test --test 名字` 说 `no test target named`；`node --test 文件` 说 `Could not find`，写在 `npm test --` 后面也一样；`unittest` 把载入不了的名字算成一条出错的测试，要认出它说没有的正是命令点名的那个模块、类或方法，而且跑的几条都是这样。
  - 不算的：真的没过，各一段，其中一段自己印了“no tests to run”；没有点名，只是这个项目没有测试，或者全跳过了（`--skip` 是排除，不是点名）；几条命令连着跑，有一条真的跑了测试；前面的没过，后面那个程序没有可跑的（`--no-fail-fast`，`go test ./...`）；输出被截短或接了管道，看不全。
- **C4** `nextest tower-supervisor only_a_file_this_pass_took_away_is_missing`：拿掉了 `apps/web/src/a.test.ts`，`pnpm --dir apps/web exec vitest run src/a.test.ts` 才跳过；同一条换成没拿掉的 `src/b.test.ts`，或者别的包里同名、还在的那个，以及 `go test ./...`、`npx @playwright/test test`、`npm run check`（拿掉的是 `bin/check`），都照跑。根目录恰好也有同名的，在 `apps/web` 里跑的（`cd`、`--dir`、`-C`、`--prefix`、`--cwd`）说的仍是拿掉的那个，跳过；只是提到这个目录的不算。
- **C5**（人）`docs/07` 的“红 → 绿”和 §7.6.7 各补一句。

已写好：分支 `fix/absent-tests`（提交 ce1713e），还没推。标准和 `tools/pre-push.sh` 都过了。

还认不出的：`node --test --test-name-pattern=名字` 一条都没对上时，node 把每个文件报成一条通过的测试，退出码 0；整个包一条测试都没有，名字又紧跟在一个选项后面（`cargo test --release 名字`，分不清它是不是选项的值）；上面没写到的运行器（mocha、rspec 之类）照旧。

今天命令里带 `/` 的词，除了选项和通配符，都按仓库根目录去找，找不到就算“文件不在了”（`checks.rs:189-195`）。所以 C4 里要照跑的那几条，这一遍从来没跑过，也不说；加一条必然失败的测试那一步也一样，界面写的理由却是“测试的语言或写法 Tower 不认识”。改成只比这一遍拿掉的文件，前面可以多出 `apps/web/` 这样一截；加必然失败的测试那一步什么都没拿掉，不用问。

### 0.27 PR 开着时，推送就是推送

完成时：目标已经有开着的 PR，再推一次只把新提交推上去，回执写“已推送到 PR #12”，轨迹里有这一条；不再去开第二个，也不再把推成了说成失败。读 §2.9。

- **C1** `nextest tower-supervisor an_open_pull_request_is_only_pushed_to`：没有 PR、开着、已关掉、已合并，四种各一例。去不去开 PR、回执写什么，由一个纯函数决定：开着时是“已推送到 PR #12”，其余照开新的。
- **C2** `e2e push-updates-pr`：确认框写着 PR #12，没有说要开 PR；确认以后，后端收到的是 `openPr: false`。

推上去以后 PR 没开成（没有 `gh`，或者开失败），也先记一条推送再报错。给已有的 PR 记推送时不带网址：带了，它的检查结果会被清零。

## 7.7 第 1 阶段 · 网

### 1.1 假后端变严

完成时：界面叫了假后端不认识的命令，正在跑的用例当场失败；改了手里的对象，不会改到假后端里的那份；同一个事件谁听都收得到。页面抛错、控制台有警告或错误，用例也算失败。读 §5.13。

- **C1** `e2e fake-backend`：不认识的命令报错，错误里有它的名字；界面吞掉这个错误，用例仍然失败（用 `test.fail()` 证明）；两次取到的不是同一个对象，改了送进去的参数也不影响假后端；两个监听者都收到同一条更新，取消的那个不再收到。
- **C2**〔外〕`tools/e2e.sh` 全部通过。因此露馅的旧用例，补它漏掉的准备，不改断言。

现在的样子（整套跑过一遍）：

- 碰到的不认识的命令有 8 个，都是只写不取：`set_ui_state` `mark_viewed` `answer` `write_file` `set_git_identity` `update_project` `toggle_scheduled_goal` `snooze`。这一类要答 `null`，不能答 `undefined`：界面用 `!== undefined` 判断成没成。
- 报错只抛给界面不够：界面多半接住它，写一条提示就过去了，用例照样通过。所以假后端要另外告诉用例。
- `plugin:event|unlisten`、`plugin:dialog|open`、`plugin:opener|open_url`、`plugin:opener|open_path` 今天也落在兜底上，要写明。`plugin:menu|new` 的参数里有 Channel，不能整份 `structuredClone`。
- 控制台一条警告、一条错误都没有。页面抛错只有两种：离开一页时还没下载完的模块（`Importing a module script failed`），例外写在一处；`smoke` 里故意弄坏 worker 的那条，由它自己声明。

§5.13 里别的要求不在这里做：流带编号是 3.1，`e2e/pages/` 随第一个换页的 PR。

### 1.2 写法检查

完成时：一条命令查得出三种毛病：测试点了一个源码里没有的类名；`!important` 的数变了；文档里的相对链接指空了。读 §5.3 末尾的表和它下面三条、§5.13。

- **C1** `node tools/ui-rules.test.mjs`：每条规则各有一份抓得到的坏样本，一份不误报的好样本。
- **C2** `node tools/ui-rules.mjs`
- **C3** CI 会跑到它：`grep -q ui-rules apps/desktop/package.json`
- **C4**〔外〕空过的 4 处改成查结构，`tools/e2e.sh` 照样通过：评审的状态栏里只有 `Esc` 与 `?` 两条；欢迎页标题的下一个元素就是检查表；启动失败页的 `.empty` 里只有字标、标题和一句说明；手机空页的 `#app` 里依次只有 H2、P、H2、P。

### 1.3 13 种要紧的命令都有用例

完成时：不可逆的、对外的命令，哪个按钮发的、带了什么，都有用例盯着。先完成 1.1。读 §5.13。

- **C1** 一个不漏：`for c in ratify abandon archive push rollback undo_rollback revert_hunk remove_workspace remove_project enqueue_merge remove_from_merge_queue reorder_merge_queue install_update; do grep -q "calls(page, \"$c\"" apps/desktop/e2e/commands.spec.ts || exit 1; done`。`calls(page, 命令)` 返回这条命令每次带的参数
- **C2** 不靠类名找元素：`test -f apps/desktop/e2e/commands.spec.ts && ! grep -nE "locator\(.\.[a-z]" apps/desktop/e2e/commands.spec.ts`
- **C3**〔外〕`tools/e2e.sh e2e/commands.spec.ts`

0.7 会让 `archive` 带上 `unaccepted: true`，0.27 会让 `push` 带上“只推送”。这一份和它们谁后合，谁改这里的断言。

### 1.4 其余 22 种命令都有用例

完成时：界面发得出的 56 种动作命令，每一种都有用例断言过后端收到了什么。先完成 1.3。读 §5.13。

- **C1** 一个不漏：`for c in pause resume retry_verify human_check open_workspace mark_viewed amend_contract open_file quick_goal answer_assumption reject_proposal check_integration create_scheduled_goal toggle_scheduled_goal reverify_merge_queue_entry check_merge_queue add_project check_project open_pi_login start_demo set_project_loopback generate_holdout_drafts; do grep -q "calls(page, \"$c\"" apps/desktop/e2e/commands.spec.ts || exit 1; done`
- **C2**〔外〕`tools/e2e.sh e2e/commands.spec.ts`

`mark_viewed` 是离开目标页时发的。`add_project` 要假的 `plugin:dialog|open` 答一个路径。

另有 11 种现在只在旧页面的 vitest 里断言过，旧页一删就没有了，由换掉那一页的 PR 补进 `commands.spec.ts`：`approve_proposal` `create_goal` `delete_attachment` `delete_scheduled_goal` `ratify_holdout_draft` `reclaim_storage` `request_changes` `run_scheduled_goal_now` `save_attachment` `steer` `update_draft`。

### 1.5 键、推来的更新、通知、菜单栏都有用例

完成时：计划里列的键，四种没推过的更新，从通知打开，菜单栏，各有用例。测的是今天的行为，照 `docs/16-registry.md`。先完成 0.3、0.21、1.1。读 §5.13。

- **C1**〔外〕`tools/e2e.sh e2e/keys.spec.ts`
- **C2**〔外〕`tools/e2e.sh e2e/pushes.spec.ts`
- **C3** `e2e update-reaches-screen`：后端推一条，画面就变。它是哨兵，防止其余用例一起空转。

- 意思以后会变的键（`1`–`9`、`↩`、`V`、`⌘2`、`/`）各经过一个函数，答卡的沿用 0.3 写在 `e2e/decision.spec.ts` 里的那个：到时只改函数，断言不动。“需要你”那一页的用例到 4.8 随它走。
- 从通知打开是事件 `tower://open`。菜单栏转给页面的 14 项在 `apps/desktop/src-tauri/src/menu.rs`：`nav:settings` `nav:new` `project:add` `nav:overview` `nav:inbox` `app:palette` `nav:back` `goal:review` `goal:watch` `goal:pause` `goal:amend` `goal:check-integration` `help:docs` `help:issues`。

### 1.6 真窗口的量具

完成时：一条命令在真的 WKWebView 里量出 §5.12 里标着 `webview` 的每一项，超了就失败。读 §5.2 的“外壳”、§5.12。

- **C1**〔外〕`tools/webview/run.sh`：依次跑 `list`、`diff`、`trace`、`idle`、`text` 五个场面，每项写出量到的和 §5.12 的上限。`text` 找的是写着 `white-space: nowrap`、内容却比自己宽的元素，写明用省略号的和渐隐的标题除外。
- **C2**〔外〕`LIMIT=0 tools/webview/run.sh list; test $? -eq 3`：上限都当成 0 的时候，它必须说超了。退出码 0 是都在上限内，3 是有一项超了，别的都是没跑成。
- **C3**（人）在能找到的最老的机器和系统上跑一次，数字写进 PR。过不了又修不好，就停在这里，整个计划重新商量。
- **C4** `grep -q '状态：Accepted' docs/adr/258.md`

## 7.8 第 2 阶段 · 换值

### 2.1 旧样式放进一层

完成时：画面一个像素都没变，但以后新样式总能压过旧样式。读 §5.10。

- **C1** `vitest styles/__tests__/layers.test.ts`：层的次序就是 §5.10 那一行；`base.css` 里写在元素上的规则一条不少，都在 `reset` 与 `base` 里；其余旧文件全在 `old` 里。
- **C2**〔外〕改动前后的整套截图逐字节相同：
  1. 改动前：`E2E_PORT=21431 SHOTS=/tmp/before SHOTS_NOW=2026-11-27T05:11:00 tools/e2e.sh e2e/shots.spec.ts`
  2. 改动后用同一份数据，不重新播种，在 `apps/desktop` 里：`E2E_PORT=21431 SHOTS=/tmp/after SHOTS_NOW=2026-11-27T05:11:00 E2E_FIXTURES="$TMPDIR/tower-e2e/fixtures" E2E_FIXTURES_ZH="$TMPDIR/tower-e2e/fixtures-zh" ./node_modules/.bin/playwright test --project=webkit e2e/shots.spec.ts`
  3. `diff -r /tmp/before /tmp/after`

  端口要写：默认的 1431 上如果开着另一份检出的服务，Playwright 会直接用它，前后两套拍的都是那一份，必然相同。这个办法试过：同一份代码连拍两套，71 张全部逐字节相同，一套不到一分钟；照 §5.10 分了层再拍，也相同。只有一张不同时，先单独重拍那张：`look-compare-zh-dark` 拍不拍得到缩略图的悬停边框，看指针那一刻在哪。

### 2.2 新的颜色

完成时：还是现在的版式，换成新的颜色；每一种字压在每一种底上都读得清。先完成 2.1。读 §3.2 到 §3.6、§3.13。

- **C1** `vitest styles/__tests__/tokens.test.ts`：每个“墨色 × 底色 × 平时、悬停、选中”，加上改动行和改动词上的语法色，深浅两套，按一位小数比，都不低于 §3.3、§3.4 的下限；`remote.html` 里的值按 §3.13 的对照和 `tokens.css` 相同；窗口的底色就是 `--sheet`。`gone lib/__tests__/inks.test.ts`
- **C2** 值和原型一致，[`prototype/tokens.css`](prototype/tokens.css) 里除了字体的每一条都在：`test -z "$(sed 's#/\*.*\*/##' docs/redesign/prototype/tokens.css | grep -oE -- '--[a-z0-9-]+: [^;]+;' | grep -v '^--font-' | sort -u | while read -r l; do grep -qF -- "$l" apps/desktop/src/styles/tokens.css || echo "$l"; done)"`。它不管值写在哪个主题里，那由 C1 查。
- **C3**（人）你看一遍深浅两套截图。这时提意见最便宜。§3.2 到 §3.4、§3.6 已搬进 `docs/12`。

### 2.3 字重变了，字不变宽

完成时：同一句中文，400、500、600 三种字重一样宽，标题不因为“你没看过”而换断点。先完成 2.1。读 §3.5、§3.12。

- **C1** `test "$(grep -rlw halt apps/desktop/src | wc -l)" -eq 0`
- **C2** `webview text`，读的是应用的 `tokens.css`：三种字重同宽，这一项由这个 PR 加进去；没有一个单行标签被截断。
- **C3** 字体的次序和原型一致：`test -z "$(grep -oE -- '--font-[a-z]+: [^;]+;' docs/redesign/prototype/tokens.css | while read -r l; do grep -qF -- "$l" apps/desktop/src/styles/tokens.css || echo "$l"; done)"`。§3.5 已搬进 `docs/12`。
- **C4**〔外〕`tools/e2e.sh e2e/type.spec.ts` 照旧通过。

## 7.9 第 3 阶段 · 一条流与判断

### 3.1 更新带编号，漏了自己补

完成时：后端推来的目标、需要你的事、项目、轨迹一条不漏；真漏了，画面自己整份重取，不用你重开。丢了的提示和正在写的话不补。读 §5.4 的“一条流”，计划里那张表下面的几条。

- **C1** `vitest data/__tests__/store.test.ts`：漏号就重取，这期间到的先排着；重号不理；更新比快照先到，先排着；快照里已经有的目标、事项、项目不再应用，提示、轨迹、正在写的话照常应用一次；重取失败，旧画面留着，排着的照样应用，2 秒后再取；这样取到的那一次按漏过算。
- **C2** `nextest tower-supervisor every_update_carries_the_next_number`：多个线程同时发，编号连续，次序就是发出的次序，编号大的内容不比编号小的旧。
- **C3** 只有一处发出：`test "$(grep -rn 'sink\.emit' crates/tower-supervisor/src | wc -l)" -eq 1`。现在是 10。
- **C4** `gone lib/store.ts lib/api.ts`
- **C5**〔外〕`e2e lost-update`：漏掉一条更新，再来一条别的；侧栏、目标页、评审、轨迹自己变成新的，不重新加载。
- **C6**（人）在真的应用里，一边跑着目标，一边推迟几件事、改项目设置：窗口不卡，角标和通知照常。

要跟着改的用例，断言都不改：`flows.spec.ts` 里让 `goals` 报错的那条改成 `snapshot`；`storeInit`、`drafts`、`Chrome`、`Trace` 的单元测试，和 15 处带 `now` 的假 store。搬目录只动引用路径（75 个文件），单独一次提交。

用改动前的数据拍改动后的截图（做法见 2.1），先在两份数据的目录里各拼一份快照：`jq -n --slurpfile g goals.json --slurpfile i inbox.json --slurpfile p projects.json '{rev:0,goals:$g[0],inbox:$i[0],snoozed:[],projects:$p[0]}' > snapshot.json`。

### 3.2 环境、设置、计数也在这条流里

完成时：启动只取一次；手机页中途断开，标题栏自己变；合并队列新出冲突，侧栏“运维”那一行自己变。读 §5.4、§2.14。

- **C1** `vitest data/__tests__/start.test.ts`：启动时 `data/store.ts` 只叫 `snapshot`，和 4.4 才删的 `startup_route`。
- **C2** `e2e desk-updates`：手机页停掉、队列出现冲突，不点任何东西，画面就变。
- **C3** `nextest tower-supervisor the_phone_page_and_the_queue_say_when_they_change`：手机页没有了地址、基线往前走后队列里有了冲突，各发出一条；没变就不发。

存完设置，界面用命令返回的那一份：后端补上的配对令牌在里面，流里的那一条到得晚。假后端的 `save_settings`、`reset_remote_token` 也要返回存好的，并跟着发更新。命令 `environment` 不删：设置里的“再查一次”叫的就是它。

### 3.3 后端说变了，界面才重取

完成时：后台一刷新，展开的输出、滚动、选中的字都还在；四处说的是同一个答案。读 §5.4 的“cell”和“写”。

- **C1** `vitest data/__tests__/cell.test.ts`：同一个键最多一个请求在路上；换了键，旧结果丢掉；换了目标立刻清空，只换了范围就留着、`stale` 为真；取失败，旧的留着；没变的行还是同一个对象。
- **C2** `nextest tower-core every_event_says_whether_the_detail_changed`：照 §5.4 那张“不算的”单子逐种核对，`match` 没有通配分支。
- **C3** `test -z "$(grep -rl createResource apps/desktop/src --include='*.ts*' | grep -v __tests__)"`
- **C4** `e2e goal-4`：写在现在的目标页上，6.2 换页以后原样留用。
- **C5** `nextest tower-store the_detail_number_follows_what_writes_no_event`：存草稿、改准备命令、改保留测试、队列挪位置、删附图，编号各变一次；读写文件、花费，不变。

目标页和评审从 3.1 起看着 `lost` 重取，这里都改成 `cell`；还看着它的只剩轨迹。换了范围、新的还没到时，撤销和直接改按不动：后端按当前快照的第几处撤，照旧的那份点，撤掉的是别处。

有 7 条用例靠推一条轨迹事件让评审重取（`review-scope.spec.ts:90,206`，`review-texts.spec.ts:20,41,68,79,86`）：改成推一份带新 `detail_rev`、`pin` 的 `goal`，断言不变。

### 3.4 轮到谁，从什么时候起

完成时：每个目标属于六组里的一组，并且知道是从什么时候起的；重启以后不变。先发一版再合（§6.2）。读 §2.4、§5.6。

- **C1** `nextest tower-core every_state_has_one_turn`：走遍全部输入组合，验证 §5.6 第 4 条。
- **C2** `nextest tower-store state_since_is_when_it_joined_its_group`：拿升级前的库升上来，时间对得上；读写文件、返工一轮、退出再开，都不改变它。
- **C3** `vitest rules/__tests__/order.test.ts`：“需要你”里只有假设的排在后面，各段先来的在上；列表、`G`、`⇧R` 用同一个次序。旧的侧栏、概览这里就换过来。
- **C4** `nextest tower-supervisor a_schedule_that_did_not_run_says_why`：没跑成就记下原因和时间，计数加一；下一次跑成了就清掉。B31 说的五种各一例。
- **C5** `nextest tower-supervisor putting_a_thing_off_resends_its_goal`：从手机上推迟、推迟的到点回来，那个目标的摘要都重发一次。

现成的 `needs_you` 计数把待评审的也数进去，不能拿它判断轮到谁。旧视图分组用的 `groupOf` 到 3.7 随 `labels.ts` 一起换成 `turn`。

### 3.5 一条标准一个记号

完成时：每个目标带着一串记号，一条标准一个，按合同的次序；Agent 怎么说都改变不了它。读 §3.8、§5.6。

- **C1** `nextest tower-store one_mark_per_criterion_in_contract_order`：修订合同调了次序，记号跟着调。
- **C2** `nextest tower-store claims_never_change_the_marks`：§5.6 第 6 条。记下“已满足”的说法和提交说明，前后一样。
- **C3** `nextest tower-store the_live_line_says_whether_its_object_is_code`
- **C4** `nextest tower-core a_mark_is_the_first_that_holds`：§5.6 那张表逐行各一例；放行过高严重度的发现，仍然是不作数。
- **C5** `nextest tower-store a_void_pass_confirms_no_claim`：通过被高严重度的发现压着，或必须失败的检查也通过了，“已满足”的说法都是“没法确认”；放行过也一样。

前两条放在 `tower-store`：会错的是它填 `Facts` 的那一段。

### 3.6 能不能做，只有一个答案

完成时：按钮说不能，后端也用同一句话拒绝；按钮说能，后端就真的做成。读 §2.9、§5.6。

- **C1** `nextest tower-core every_refusal_has_words_in_both_languages`：§5.6 第 7 条。
- **C2**〔外〕`cargo nextest run -p tower-supervisor --test refuse`：每个状态乘每个动作，说能做的真的做成，说不能的以同一句话拒绝。
- **C3** `e2e refused-says-why`：同一个不能做的动作，从菜单栏、按键、按钮走，写的是同一句话。“…”是系统弹出的菜单，变灰的点不了，等 4.3 换成自己画的再写。
- **C4** `nextest tower-supervisor continuing_accepted_work_only_verifies`：验收过的，合并队列重新验证到一半被你暂停，继续是接着验证，不启动 Agent。

几处容易做错的：

- **有等你的卡就不能直接继续**，拒绝放在 `Supervisor::resume`，不进 `run::resume`：答卡走的也是后者。只有没推迟的暂停卡才挡。
- 有意收紧的几处写在 §2.9 的表后面，`docs/03` 的三节同时改。
- 7.4 之前，`refuse(accept)` 只看库里就有的：待评审、有快照、验证对得上、人的标准都看过。Git 身份、工作区变没变、分支被占，由命令动手时再查，C2 不考它们。
- `steer` 有几处是后端自己叫的（答卡、裁定假设时带的话），不经过 `refuse`。

### 3.7 同一个目标，处处说同一句话

完成时：一行、答案、事实、下一步，两种语言都在 Rust 里写好；界面不再自己拼句子。读 §2.5、§2.12、§2.15、§5.6、§5.11。

- **C1** `nextest tower-core the_next_step_is_never_refused`：§5.6 第 5 条。
- **C2** `nextest tower-core without_machine_criteria_nothing_says_verified`：第 3 条。
- **C3** `gone lib/labels.ts lib/discounted.ts lib/i18n.ts lib/locales lib/format.ts`
- **C4** `e2e same-words`：同一个目标在侧栏、概览、速览、目标页上的句子逐字相同，中英各一遍。
- **C5** `nextest tower-supervisor skipped_checks_are_not_passed`：GitHub 的检查有五个值，各一例；卡上写没过的，发给 Agent 时一个不少，`ACTION_REQUIRED` 也在内；分支比 PR 新的时候说得出来，刚推完就不再说。
- **C6** `grep -q '状态：Accepted' docs/adr/259.md`
- **C7** `nextest tower-supervisor silence_is_said_once_and_taken_back`：超过 2 分钟没有动静、也没有命令在跑，摘要重发一次，带着 `silent_since`；有了动静清掉，再发一次。

## 7.10 第 4 阶段 · 桌子

### 4.1 一张命令表，一个按键入口

完成时：按键、按键表、菜单栏说的是同一件事、同一个键；不能做的，按下去会告诉你为什么。读 §2.10、§5.5。

- **C1** `vitest commands/__tests__/table.test.ts`：同一个 `where` 之内键不冲突；和 `docs/16` 的表一致；每个不能做的都有理由。
- **C2** `vitest commands/__tests__/keys.test.ts`：§5.5 的九步，一步一例。焦点在勾选框、滑块上时单键照样有用；按住不放只算一次，按住 `⌘K`、`?`，打开以后不会又收起；组字时什么都不做；浮层盖着评审时，`⌘⇧↩` 不会验收。
- **C3** 只有一个监听器：`test "$(grep -rln 'addEventListener("keydown"' apps/desktop/src --include='*.ts*' | grep -v __tests__)" = apps/desktop/src/commands/keys.ts`
- **C4**〔外〕`tools/e2e.sh e2e/keys.spec.ts e2e/key-layers.spec.ts e2e/review-keys.spec.ts`。断言没有改。
- **C5** `gone lib/keys.ts lib/menu.ts lib/layers.ts`
- **C6**（人）在真的应用里按住 `⌘[`：只退一步。用例里没有菜单栏，测不到（§5.5 第 2 步）。

旧页面的键动的都是组件自己的信号，照 §5.5 的 `provide` 接进来；换掉那一页，连它的 `provide` 一起删。`@` 的候选、改动里的编辑框和批注框、旧目标页里打开的轨迹各登记成一层，`Esc` 先收它们；4.5 以前，最后一层是旧的 `back()`。`lib/layers.ts` 的三个开关先搬进 `commands/keys.ts`，4.3 换成 `kit/Float.tsx` 的那一个。

`docs/16` §16.3 里“由各视图自己注册”“后注册的优先”和“`⌘⇧O` 只在菜单栏里”三处同时重写。有两个键今天有、§2.10 没写：运行那一行上的 `↩`（回退）留到换掉那一段时；`@` 候选里的 `Tab` 留下，和 `↩` 一样是选中它。

### 4.2 小零件

完成时：旧页面用上新的按钮、输入框、字形，样子和原型的 `#/kit` 一样；数字框清空后不会自己变成 1。选择框到 4.3 前仍开系统菜单。读 §3.7 到 §3.11。

- **C1** `vitest kit/__tests__/field.test.tsx`：数字框清空再打 300，得到 300；离开时才校验；组字时不提交。
- **C2** `vitest kit/__tests__/glyph.test.tsx`：每种状态一个形状，去掉颜色也两两不同，只有沉默除外：它和运行中同形，圆弧不动。`tokens.css` 的 `--mark-*`、`remote.html` 里抄的路径都和 `kit/glyphs.json` 相同；旧 `Glyph.test.tsx` 里查这件事的几条搬过来，留到 10.1。
- **C3**〔外〕`tools/e2e.sh e2e/kit.spec.ts`：零件页的截图，中英 × 深浅，阈值 0.02；`axe` 没有报错。配置里写 `ignoreSnapshots: !process.env.CI`，所以本机只看 `axe`。第一次没有基准，CI 会红：从产物 `e2e-results-*` 里取 `*-actual.png` 提交，不提交本机拍的。
- **C4** 零件页不进发布包：`pnpm --dir apps/desktop build && test ! -e apps/desktop/dist/kit.html`，并且 `test -e apps/desktop/kit.html`。
- **C5** `gone components/ui.tsx components/Glyph.tsx lib/autogrow.ts`
- **C6**（人）和原型的 `#/kit` 并排看一遍，深浅两套。

每个导出去哪：

- `kit/Button.tsx`：`Button`、`IconButton`、`Kbd`。`kit/Field.tsx`：`Field`、`Toggle`、`Select`、`fitUnit`。`kit/Words.tsx`：`Prose`、`Empty`、`Failed`、`Loading`、`Wordmark`。
- `kit/Glyph.tsx`：图标、标记、`Stamp`、`Seal`、`Spinner`。`LifecycleGlyph` 今天自己读 store，改成只收字形的名字；由目标得出名字的函数放 `rules/`。
- `Overlay`、`trapTab`、`Section`、`ClauseHead` 只有旧页面用，搬进 `components/old.tsx`，随最后一张用它的页删（9.4）。

新样式不能和旧文件撞类名（§5.3），所以零件的类名都要改：这两个旧文件写的有 53 个，端到端用例里点了 85 处。先把用例里对零件的定位收进 `e2e/pages/kit.ts`（§6.17 第 1 步）再换；别的旧样式里点名零件的规则，同一个 PR 改名。旧页面里 18 处直接写的 `<textarea>` 也换成 `kit/Field.tsx`，不然 `main.tsx` 那一段一删，它们就不随内容长高了。`CONTRIBUTING.md` 里“状态是 `components/Glyph.tsx` 画的”那一句同时改。

### 4.3 浮层

完成时：`⌘K` 找得到每一件能做的事，不能做的写着原因；浮层开着时，底下的键一个都不会误触。读 §4.10、§5.8 的“浮层”。

- **C1** `e2e floats-1`，`e2e floats-2`，`e2e floats-3`。§4.10 已搬进 `docs/04`。
- **C2** `vitest kit/__tests__/place.test.ts`：放大 1.1 倍时，菜单和提示仍贴着打开它的地方，不出窗口。
- **C3** `vitest rules/__tests__/search.test.ts`：全等、开头、包含、拼音首字母、模糊，按这个次序；同档比最近用过；结果陆续到时，选中的跟着那一项走。
- **C4** `gone components/Palette.tsx components/ShortcutSheet.tsx components/Activity.tsx lib/native.ts lib/fuzzy.ts lib/pinyin.ts lib/recent.ts`

这时还做不到、要写明的：

- `floats-3`：旧页面还有的对话框先列成名单，换掉哪个删哪行，9.3 后为空。
- “设置的每一项”：有地址的只有 7 节和项目的 4 项，先找得到这些；9.4 起每一项。
- 旧的面板和看图到 7.8 才换完。在那之前 `⌘K` 可以盖在上面，`Esc` 先收 `⌘K`，`key-layers.spec.ts` 守着。
- 合同没存就离开，仍只有两个按钮；“存成草稿”随 8.2。

今天有五处系统弹出：选择框、“…”、文件头、推迟、免打扰，都换成自己画的 `Menu`。`popupActions` 搬进 `kit/Menu.tsx`，只给 4.6 的右键菜单用。靠假后端认 `plugin:dialog`、`plugin:menu` 的用例改成看画面里的对话框和菜单，断言的意思不变；断言“没有问”的两处（`contract.spec.ts:123`、`review-texts.spec.ts:83`）也要换，不然永远是绿的。

### 4.4 第一帧就是对的

完成时：打开 Tower 不闪一下白，也不先出现一下概览再跳走；主题和字号存在设置里，不再只存在这个窗口里。读 §5.7，§5.9 的 B26。

- **C1** `nextest tower-desktop the_first_frame_knows_theme_size_language_and_address`：初始化脚本由一个纯函数拼出来，断言它写的每一项。
- **C2** `vitest data/__tests__/prefs.test.ts`：旧的 `tower.theme`、`tower.size` 只搬一次：`Settings` 里这两项是 `Option`，`None` 才搬；都没有时用默认值。旧的两个键留到 11.1 再删，这样单独退回这个 PR 时，主题和字号还在。
- **C3** `gone lib/theme.ts ../public/theme-boot.js`；`! grep -rq startup_route apps/desktop/src apps/desktop/src-tauri/src`
- **C4**（人）深色、浅色各冷启动一次，录屏逐帧看，没有白的一帧。

窗口今天在 `setup` 之前就建好了，而 `Supervisor::start` 可能要等十几秒（数据目录至多 5 秒，登录 shell 至多 13 秒）。所以先只读地取设置、建窗口，再起监督进程，不能倒过来。

看主题、写旧键的用例同时改：`startup.spec.ts:63-73`、`sheets.spec.ts:56,101,182`、`flows.spec.ts:1063`；假后端 `e2e/tauri.ts` 给出 `window.__TOWER__`。

### 4.5 地址与纸

完成时：打开的东西是盖在上面的纸，`Esc` 一层一层收。旧页面原样放在纸里。读 §2.3、§5.7。

- **C1** `vitest data/__tests__/route.test.ts`：地址拼出来再读回去，得到同一个值；最多三层，第四层挤掉最下面那张；换目标不压层；不认识的地址回到概览。
- **C2** `e2e esc-one-layer`：浮层、正在写的框、纸，每按一次只收一层；决定卡里写的字还在。
- **C3** `e2e paper-remembers`：收起再打开，滚动位置还在。
- **C4** `e2e gone-goal`：地址指向已删除的目标时，回到概览并说一句，不是空白页。它取代 `resilience.spec.ts:85-91`；`GoalPage.tsx`、`Review.tsx` 里各自的“没找到”一起删。
- **C5** 按需加载的只写在一个文件里：`test "$(grep -rlE 'import\("\.' apps/desktop/src --include='*.ts*' | grep -vE '__tests__|gen/|test/setup' | sort | tr '\n' ' ')" = 'apps/desktop/src/lazy.ts apps/desktop/src/locales/index.ts '`
- **C6** `gone App.tsx lib/nav.ts lib/reviewQueue.ts lib/prewarm.ts`

- 概览这时仍是一页，打开别的就卸下。一直挂着的列表、收起后焦点回到原来那一行，从 4.6 起；展开的行收起再打开还在，从 6.2 起；带句话和评审里写的字，从 6.5、7.5 到 7.7 起。
- 没存的合同：`route` 在压上一张新纸之前也要问，因为下面那张会卸下。`contract.spec.ts:87-107` 守着四种离开的方式。
- Rust 给出的地址同时换成新写法：`notify.rs` 四处和它的测试、`TOWER_OPEN`（`apps/desktop/src-tauri/src/lib.rs`、两份 README、`tools/screenshot.sh`）。用例测不出这个：假后端发的是用例自己写的地址。
- `imports.test.ts` 守着按需那一块没有循环引用，跟着改认 `rest.ts`；文件没了它照样是绿的。

### 4.6 新的列表

完成时：左边那一列按“轮到谁”分组，写着每个目标在等什么、等了多久。先来的在上，更急的不插队。读 §2.4、§2.5、§3.9 的“列表行”、§5.8 的“列表”。

- **C1** `e2e fleet-3`，`e2e fleet-4`，`e2e fleet-5`，`e2e fleet-9`。
- **C2** `vitest rules/__tests__/hold.test.ts`：冻结时，已有的行不动，新的接在组尾；松开后一次归位。
- **C3** `vitest shell/__tests__/fleetRow.test.tsx`：一个目标更新，别的行 0 处 DOM 变化。
- **C4**〔外〕窗口从 1040 到 1440，每张旧页面都没有横向滚动：`tools/e2e.sh e2e/layout.spec.ts`。它今天从 `.content` 量起，找不到就直接算过：改成从纸量起，找不到纸算失败。
- **C5** `gone components/Sidebar.tsx`；`grep -q '状态：Accepted' docs/adr/254.md`
- **C6**（人）`fleet-6` 的灰度截图。

### 4.7 列表铺满窗口

完成时：没有概览这一页了，没打开东西时，列表自己铺满窗口。读 §2.16、§4.1。

- **C1** `e2e fleet-1`，`e2e goal-10`。
- **C2**〔外〕`tools/e2e.sh --project=perf --no-deps -g 'fleet-8:'`。`perf.spec.ts` 里量 `⌘2`、`⌘1` 换页的那一条，改成量开、关一张纸。
- **C3** `gone views/Overview.tsx components/GoalRow.tsx styles/app/overview.css lib/flip.ts`
- **C4** `webview list`：开的已经是真的应用，不是样例页；§5.12 里写着它的每一行都在上限内，包括“按下任何东西到画面有变化”。打开的还是旧的目标页，“开一张纸”那一项过不了的，写进 PR，等 6.2。

`overview.css` 里有几段是别的页在用，删之前先搬走：`.goal-page`、`.briefing*` 进 `goal.css`，`.inbox`、`.welcome*`、`.wordmark`、`.base-tests`、`.test-check` 进 `workbenches.css`。

### 4.8 “需要你”不再是单独一页

完成时：一件等你的事，在列表里点开就能回答，不换页。读 §2.3、§2.7、§2.10、§4.3。

- **C1** `e2e decision-2`，`e2e decision-3`：旧的卡放进窄纸里以后照样成立。
- **C2** `e2e item-opens-narrow`：点“需要你”里的一行，旁边出现窄纸，卡在最上面；`J`、`K` 换一行，纸跟着换。
- **C3** `e2e next-thing`：一个目标有两件事时，`G` 先到急的那件，再到另一件，然后才到下一个目标；走完一圈回到第一件。
- **C4** `gone views/Inbox.tsx components/PeekDrawer.tsx`

指着“需要你”那一页的还有四处：`⌘2` 和菜单里的那一项换成“最早等你的那件”；合成一条的通知、标题栏的那一格改到 `/`。

### 4.9 顶栏只说例外

完成时：平常顶栏右边什么都没有；沙箱没了、引擎用不了、到了安静时段，才占一格，点它就到能处理的地方。读 §2.13、§4.1、§6.21，§5.9 的 B39。

- **C1** `e2e fleet-2`，`e2e fleet-7`；角标那一半用例看不见，由 `nextest tower-desktop the_badge_counts_only_blocking_items` 守着。
- **C2** `e2e quiet-topbar`：一切正常时，例外位是空的，只有警告时也是；§2.13 的每一种例外各出现一次，写着什么事，点了到对的地方。
- **C3** `e2e snooze-undo`：推迟一件，回执里能撤销，撤销后回到原来的位置。
- **C4** `gone components/Chrome.tsx components/TelemetryStrip.tsx`
- **C5** `grep -q '状态：Accepted' docs/adr/253.md`
- **C6** §4.1 已搬进 `docs/04`。`node tools/ui-rules.mjs` 从这里起多查一条：`docs/04` 里带代号、没有标（人）的每条验收，都有以它的名字开头的用例；Rust 的写成 `notify_1_…`，真窗口的写在 `tools/webview/` 的场面里（`review-3`）。
- **C7** `nextest tower-supervisor quiet_time_says_what_it_holds`：压着几件、最急的是哪件，和安静时段结束时推送里说的是同一个数。

### 4.10 排第几、在等谁、菜单栏

完成时：排队的写前面还有几个，等别人的写在等谁；菜单栏里有每一个动作，此刻做不了的是灰的。读 §4.11，§5.9 的 B8、B27。

- **C1** `nextest tower-store a_waiting_goal_names_what_it_waits_for`：第一个还没验收的那个；暂停过、你又按了继续的，不等任何人。
- **C2** `nextest tower-supervisor a_queued_goal_knows_how_many_are_ahead`：前面的开跑了，后面几个的数自己跟着变。
- **C3** `nextest tower-desktop the_menu_greys_what_cannot_be_done`：测由 `cannot` 得出哪几项变灰的纯函数。macOS 上菜单只能在主线程里建，用例不在主线程。
- **C4** `e2e menu-runs-commands`：菜单栏的每一项都到得了命令表里的那一条。编号从 `menu.rs` 里读，不另抄一份；`help:diagnostics` 由 Rust 自己处理，除外。

§4.11 的表里 21 项今天没有：检查更新、学习、运维、下一件等你的事、活动与错误、按键，和“目标”菜单里的 15 项。第 4 阶段到这里结束，`2-structure.md` 搬进 `docs/04`，`docs/19` 并进去后删掉（§6.21）。

## 7.11 第 5 阶段 · 决定卡与速览

### 5.1 选项和“要看的”都有结构

完成时：每个选项说得清选了会怎样、送不送附言、是不是不可撤销；问话说的是真发生的事；卡上要看的命令、输出、没过的标准是数据，不是拼好的一段话。读 §4.2，§5.9 的 B1、B3。

- **C1** `nextest tower-core every_choice_says_what_happens_next`：后果、动词、收不收附言，每个选项都有，中英文都有；没有通配分支。
- **C2** `nextest tower-core the_question_says_what_happened`：§4.2 里换了问话的六种，各一例；准备命令先失败的那一种，没有“这是真的测试失败”。
- **C3** `nextest tower-store an_item_carries_what_to_look_at`：二十三种卡各一件；旧库里的照样读得出来：`body` 认不出是哪一种，就原样画它。
- **C4**〔外〕`nextest tower-supervisor every_opened_item_says_what_to_look_at`：改文件的审批说得出是哪个路径、碰到合同的哪一条。
- **C5** `nextest tower-store an_agents_options_are_never_taken_for_towers`：Agent 的选项叫“继续”“拒绝”，照原话给出，没有后果，不用按两次；切换界面语言也不变。

`about` 是读的时候从 `body` 和现有的几列得出来的，不另存。`inbox` 一次加两列：`expires_at`，和 5.2 要的 `answered_by`，库只升一次。跟着改的：`crates/tower-supervisor/examples/` 里造数据的三个、`e2e/rich.ts`；`DecisionCard.tsx` 从 Tower 的话里抠路径和测试名的几个正则，换成读 `about`。

### 5.2 谁在哪里答的，处处都知道

完成时：在手机上答掉一件，桌面上那张卡写“已在手机上回答：……”（反过来的那一半在 10.2）；答了没办成的，卡还开着，写明为什么。读 §2.7、§4.2 的“各种情况”，§5.9 的 B2。

- **C1**〔外〕`nextest tower-supervisor an_answer_is_announced_with_who_where_and_what`
- **C2** `vitest data/__tests__/settled.test.ts`：被答掉的卡停 1 秒，收成一行；被新的一件替换时，写了一半的字带过去。
- **C3**〔外〕`nextest tower-supervisor an_answer_that_fails_leaves_the_item_open`：没有 `gh` 时答 CI 卡，命令带着原因报错，卡还开着，没有 `Settled`。

今天先关卡、再办事，办不成时卡已经关了，再发只会得到“已经处理过了”。次序不变，结局分四种：

- 办成了：先发 `Settled`，再发少了这一件的 `Inbox`。倒过来的话，卡先没了，收不成一行。
- 没办成，事情还在：按原编号重新打开，命令报错，不发 `Settled`。
- 没办成，目标停在一张新卡上（重试又失败）：`replaced_by` 写新的那一件。
- 问的人已经不在：算 Tower 收回，`by` 是 `tower`。

撤旧开新的三处也写 `replaced_by`：同样的话又说了一次，又暂停了一次，PR 有了新的检查结果。`withdraw_inbox` 今天只回一个数，改成交出编号。`data/store.ts` 把这次启动以来的 `Settled` 按编号留着，5.5 要用。

### 5.3 决定卡

完成时：看完命令、选、送出，一气呵成；看不全的命令允许不了；不可撤销的要按两下。读 §2.7、§2.8、§4.2、§5.8 的“决定卡”。

- **C1** `vitest parts/Decision/__tests__/state.test.ts`：§5.8 的六个状态 × 每种动作，一张真值表。
- **C2** `e2e decision-2` 到 `e2e decision-5`，`e2e decision-7`，`e2e decision-8`。§4.2 已搬进 `docs/04`。
- **C3** `gone components/DecisionCard.tsx lib/linger.ts`
- **C4**（人）`decision-1`：二十三种卡和换了问话的六种，和原型的 `#/cards` 并排看一遍。`decision-6`：用拼音写一次附言。

按 `.decision…` 找元素的用例有 26 条：`flows` 18 条，`verdict` 5 条，`select.spec.ts:14`、`type.spec.ts:40`、`perf.spec.ts:65`。先照 §6.17 第 1 步收到一处，再换。

### 5.4 速览

完成时：点一行，旁边盖上一张窄纸：要你做什么、凭什么、改了多少。列表还在，可以接着往下走。读 §4.3。

- **C1** `e2e goal-3`
- **C2** `e2e peek-answers`：没有事等你的目标，第一句是答案；每条标准一行，改动合计一行；在跑的多四行动静，点它到目标页的轨迹。
- **C3** `nextest tower-core every_row_of_the_trace_has_words`：52 种事件，占一行的都有动词和对象，中英文都有；没有通配分支。
- **C4**（人）找一张有十几个目标的真实桌面，掐表答那五个问题。答不出来的写进 PR。

那四行动静的句子今天在 `Trace.tsx` 里拼，而启动时加载的部分不许引用轨迹。所以句子先搬进 Rust【B40】，6.4 的轨迹用同一份。

### 5.5 通知

完成时：通知写清是哪个目标、什么事，点它就打开那件事。读 §2.13、§4.11，§5.9 的 B28。

- **C1** `nextest tower-desktop notify_1_`：一张真值表，前台 / 后台 × 静音 × 安静时段 × 七种事 × 一次几件。
- **C2** `nextest tower-desktop an_approval_names_invisible_characters`
- **C3** `e2e notify-3`。§4.11 已搬进 `docs/04`。
- **C4** 旧的猜法没有了：`! grep -rqE 'pending_open|route_on_focus|ANSWER_WINDOW' apps/desktop/src-tauri/src`
- **C5**（人）`notify-2`：退出 Tower，点一条它留下的通知，打开在概览。再在 Tower 开着时点一条，直接到那件事。

留着旧的猜法，点一条早先的通知会先打开最新的那个目标：窗口一到前台，它就打开两分钟内最后一条的。`on_action` 在 `setup` 里、第一条通知之前登记，再早发的点了没有人收得到。`docs/17` 里“之后 Tower 回到前台时打开那个 Goal”改成“点它打开那件事”。积着十几条没点的通知时跑一次 `webview idle`。

## 7.12 第 6 阶段 · 目标页

### 6.1 证据和发现说得更细

完成时：每条标准说得出它在改动前是过、没过、没跑成，还是没跑；不作数的说得出原因；每个发现说得出牵涉哪条标准、哪几行。读 §3.8、§4.3 的“证据”。

- **C1** `nextest tower-store a_criterion_says_how_it_did_before_the_change`：四种各一例。
- **C2** `nextest tower-core a_finding_names_its_lines`；`nextest tower-core a_held_out_finding_names_no_file`：保留测试的几种没有文件名和代码行，给 Agent 的返工说明里也没有；〔外〕`nextest tower-supervisor a_finding_names_its_criteria`：牵涉哪条标准，只有验证的那一段知道。
- **C3** `nextest tower-core a_pass_that_does_not_count_says_why`：自己有理由的写自己的，没有的写是被哪个发现压着；和 `marks` 出自同一个函数。

旧的事件没有这些字段，照旧画标题和细节。

### 6.2 证据矩阵

完成时：一条标准一行，谁说的、谁验证的、在哪个快照上，一眼分得开。绿只在“已验证”这一列。读 §3.8、§3.9 的“命令与输出”、§4.3 的“证据”。

- **C1** `vitest parts/__tests__/evidence.test.tsx`：§3.8 矩阵里的十四种记号逐个画出来；读屏念得出每一格。“正在跑”那一种先画好，6.3 才有数据。
- **C2** `e2e goal-2`，`e2e goal-4`，`e2e goal-5`，`e2e goal-6`。
- **C3** `gone views/goal/CriterionRow.tsx`；`node tools/ui-rules.mjs` 里 `--green` 的名单，新目录这一半只有验证器的零件。
- **C4** `grep -q '状态：Accepted' docs/adr/255.md`

### 6.3 答案与下一步

完成时：目标页第一句就是答案，下面最多一个下一步，按得动。验证时写着到哪一步、第几条了。读 §4.3 从“纸头”到“改动”，和“准备与验证的步骤”。

- **C1** `e2e goal-1`：二十种状态。
- **C2** `nextest tower-core where_to_look_first_comes_from_facts`：“先看哪里”只由哨兵、改动的种类和大小算出来，不问模型；组数和评审里的一样；快照变了就没有。
- **C3**〔外〕`nextest tower-supervisor verifying_says_which_step_is_running`：九步依次报出来，跑标准时还有第几条；准备命令跑成了，耗时不是 0。
- **C4** `gone views/goal/GoalActions.tsx`

`GoalBlocks.tsx` 只删接过来的几段：“Agent 称”和历次运行还在旧的目标页里用，6.6 才有新的，那时一起删。合并队列里前面是谁、和 `main` 冲突的是哪几个文件，用现有的 `merge_queue` 命令。

### 6.4 轨迹

完成时：连着的动作折成一行，里面有要紧的，折叠头上就看得见；能只看一种，例如 Tower 一共交代过它什么；你往上翻，它不动。读 §4.3 的“轨迹”、§5.8 的“轨迹”。

- **C1** `vitest rules/__tests__/fold.test.ts`：52 种事件一张表，没有通配；动作两条以上才折，同一次验证的结果折成一行；折叠头带出出错和没过的，等审批的自己占一行；展开的状态跟着条目走。
- **C2** `e2e goal-8`，`webview trace`：开的是真的目标页。
- **C3** 没有循环的动画：`test -z "$(grep -rn 'infinite' apps/desktop/src --include='*.css')"`
- **C4** `nextest tower-supervisor saving_a_note_to_memory_twice_keeps_one`：按两次“存为项目记忆”，只有一条，两行的话也一样；像密钥的拒绝，写原因；别的内容不变。
- **C5** `gone components/Trace.tsx components/Live.tsx components/Pr.tsx lib/refit.ts`；`grep -q '状态：Accepted' docs/adr/256.md`
- **C6** `nextest tower-store the_trace_can_be_read_one_kind_at_a_time`：五类各一例，一页 200 条都是这一类；“异常”只有出错、被拦下的动作和没过的结果；分类没有通配分支。`e2e trace-only`：选了一种就不折，换了目标回到“全部”，新来的照样进来。

`append_memory_line` 今天拿整段话和单独的行比，两行的话按两次就存两遍。`CONTRIBUTING.md` 里“只有运行的圆环和活动行会转”那一句同时改。

### 6.5 带句话

完成时：写的话在哪一步看得见：排队、已送达、没送到。没送到的，字还在；接着同一个会话的，看到过的不再说一遍。读 §4.3 的“带句话”，§5.9 的 B23。

- **C1** `vitest parts/__tests__/say.test.tsx`：连按两次只送一次；失败时字和图都在；组字时不送；说完一轮才读话的引擎，不给选去处。
- **C2**〔外〕`nextest tower-supervisor a_message_says_queued_then_delivered`：接着同一个会话时，已看到的、被拒绝的，下次开场里都没有，还排着的有；换了新会话，已看到的也带。
- **C3** `e2e goal-9`
- **C4** `gone views/goal/SteerBox.tsx`

引擎读到一句话时，发一条 `role` 是 `user` 的 `message_end`。开场白和 Tower 的提醒也会各来一条，所以 `run/events.rs` 按文字对上还排着的那句，才记“已看到”；对不上的，照旧当它排着。Pi 已经会发；`acp.ts` 从队列里取走一句时也要发，测试用的 `fake_pi.py` 跟着会。`docs/05` §5.7 里“带上的是……全部内容”和“已知限制”两段同时改。

### 6.6 依据栏与经过

完成时：旧的目标页没有了。合同在右边，Agent 的说法单独放一处，写明是它说的；能回到某次运行开始时，也能撤销。先完成 6.2 到 6.5。读 §4.3 的“合同”“Agent 称”“经过”。

- **C1** `e2e goal-7`
- **C2** `vitest parts/__tests__/said.test.tsx`：Agent 说“全部通过”时，不绿、没有勾、写明是谁说的；假设写的是你裁定它的时间，不是它记下的时间。
- **C3** `gone views/GoalPage.tsx views/goal/ContractRail.tsx views/goal/GoalBlocks.tsx`。§4.3 已搬进 `docs/04`。
- **C4** `e2e peek-widens`：窄纸变宽纸时，滚动位置、写了一半的字都在，焦点不丢。从这里起两种宽度才是同一张纸。
- **C5** `e2e roll-back-and-undo`：回到第 2 次运行开始时，那一段顶上留着“撤销”，按了就回来。
- **C6** 目标页那一块仍然单独量体积，上限没有动：`git diff origin/main -- tools/bundle-budget.sh | grep '^[-+][a-z_]*budget=' ; test $? -eq 1`。改动前它就过，只是一道防线。

“你退回了 2 条意见”的条数要等 7.6，这里先写“你退回过”。

### 6.7 你离开以后

完成时：回来时，标题下写着这段时间停了几个、过了几个；目标页写着和你上次看时有什么不同。读 §2.13、§4.3 的“你离开以后”。

- **C1** `nextest tower-store what_changed_since_counts_only_what_happened_since`
- **C2** `nextest tower-desktop away_starts_when_the_window_loses_focus_for_fifteen_minutes`：测的是由两个时刻得出“离开了多久”的纯函数。
- **C3** `e2e while-away`：离开不到 15 分钟什么都不写；满了，标题下写着停了几个、过了几个。

目标页今天已经有一份：`GoalDetail.briefing` 是上次看过以后的事件，写最近 6 条。`changes` 取代它，句子沿用 `briefing.rs`，不另写一套；`docs/08` §8.9 同时改。“离开”只看窗口有没有焦点，不看空闲和锁屏。

## 7.13 第 7 阶段 · 评审

### 7.1 改动视图

完成时：再大的改动也马上能看，滚到哪里都不空白；选中复制出来的就是代码。先放在旧的评审里，一次还是一组。读 §3.4、§3.9 的“diff”、§5.8 的“改动”。

- **C1** `vitest parts/Diff/__tests__/blocks.test.ts`：只改名、只改权限、二进制、空文件、一行 10 万字、中文长行都画得出；`<` 照原样显示；每块不超过 100 行，空盒子的高度等于各行之和；每行读得出行号，增删的读得出“新增”“删除”。
- **C2** `nextest tower-git the_regression_samples_parse`：§5.8 其余的样本，从 `git diff` 的原文读出路径、行数和文字。目录名以 ` b` 结尾的也对：两半一样时从正中间切开。
- **C3** `e2e review-4`
- **C4** `webview diff`：开的是真的评审，40 个文件、6,000 行写成一组；`review-3` 里的数字都达到；块挂上前后高度不变。
- **C5** `gone views/review/FileDiff.tsx views/review/VirtualBody.tsx views/review/diffSelect.ts lib/diffview.ts lib/virtualDiff.ts lib/worddiff.ts lib/motion.ts lib/highlight.ts lib/highlight.worker.ts`
- **C6** `docs/16` 里不再有 `A`、`⇧A`：`! grep -q '⇧A' docs/16-registry.md`。PR 里写明随它删的是哪几条用例。

先单独一次提交，在旧页面上做：`e2e/` 里 25 处 `locator("table")` 换成 `getByRole("table")`，`e2e/tauri.ts` 里判断“评审画完了”的那一行也改成按角色找，`openSourceUnit` 搬进 `e2e/pages/review.ts`；跑绿了再换画法。不然新的画法里没有 `<table>`，评审的用例全停在等它画完。

[参考实现](../../tools/webview/blocks.ts)只有挂、卸和插一个框，数据是写死的。旧视图今天会的，这些都要带过来：代码转义；收起的行逐段展开、显示整个文件；并排；对整个文件写意见；拖过几行写意见，改和删写过的；`↑` `↓` 走行，`]` `[` 到得了还没挂上的块；撤销改动块；`⌘` 点行号；词级标记。另外两条是新的画法才有的：框变高变矮时补滚动位置；上色重画和卸块时，跳过里面有选中文字的块。整份文件的编辑框和“应用建议”原样搬进 `parts/Diff/`，7.7 再删。

### 7.2 评审的组

完成时：每组约 200 行，说得出为什么要小心、是哪个文件；先定义、后使用。读 §4.4 的“目录”。

- **C1** `nextest tower-core units_stay_near_two_hundred_lines`：封顶 300；自己就超过 300 行的文件单独一组，不切开；每个改过的文件恰好在一组里；同一个目录的两组，名字不一样。
- **C2** `nextest tower-core a_unit_says_why_with_files`：由发现来的理由没有种类，照样写出来。
- **C3** `nextest tower-core definitions_come_before_their_uses`：互相用到的、没给名字的，按路径排。
- **C4** `nextest tower-ast a_file_lists_the_names_it_defines_and_uses`：五种语言各一段；只算顶层的名字。

升级之前就验证过、还没评审的目标，行里的组数是照旧的分法存下的，可能和评审里差一两组。重新验证就对上，不为它写迁移。

### 7.3 一条滚到底

完成时：全部改动在一页里，左边的目录总是指着你正在看的那一组。先完成 7.1 和 7.2。读 §4.4 从“纸头”到“一个文件”。

- **C1** `e2e review-10`
- **C2** `webview diff` 仍在上限以内。
- **C3** `gone views/Review.tsx views/review/sidebar.tsx views/review/fitStats.ts lib/filetree.ts`。`suggest.test.ts` 里讲文件树的那一段一起删。
- **C4**〔外〕`tools/e2e.sh e2e/accept.spec.ts e2e/key-layers.spec.ts`：旧的三块面板还接着，验收和退回照常能用；`⌘P` 照旧跳到文件，按 `↓` 走到底，选中的那一行看得见。断言没有改。

### 7.4 关口

完成时：能不能验收、差什么，一直写在右边；点一条就到那一处。后端拒绝时说的是同一句话。读 §4.4 的“关口”、§5.6。

- **C1** `nextest tower-core accept_is_refused_exactly_when_the_gate_blocks`：§5.6 第 1 条。
- **C2** `nextest tower-core an_open_gate_means_this_snapshot_and_this_contract`：第 2 条。
- **C3** `vitest rules/__tests__/verdict.test.ts`：§4.4 的六种结论 × 界面才知道的四件事，一张真值表。没看过的组，风险 2 以上的要你判断，其余进“提一句”；有要你判断的，“验收”按过第一下才是主要样式。暂停、就绪、自称完成、已归档的写目标的答案，没有主按钮；已验收的也没有，写意见和“退回…”照常。
- **C4** `e2e review-1`，`e2e review-2`，`e2e review-9`。
- **C5** `gone views/review/panels.tsx views/review/notes.tsx views/review/types.ts components/Honesty.tsx components/HonestyCore.tsx views/goal/ext.ts`；`grep -q '状态：Accepted' docs/adr/257.md`

退回的框随旧面板一起没了，所以新的在这里做好，发的还是现在的 `request_changes`；7.6 再加它要记的。`review-notes` 的两条照新的关口和“没有改动”重写。

有没有姓名邮箱，由 `Supervisor::goal()` 按项目的仓库查了交给 `gate`，`branch_preview` 就是在那里补的；示范项目不查。环境提示那一条只看全局设置，不能拿来用：只给这个项目设过的，会一直说没有。存完姓名邮箱，重取目标细节。

### 7.5 看过，按内容认

完成时：返工只改了一组，另外几组仍算看过；写到一半的意见，换快照、关页面、重启都还在。先完成 7.3。读 §4.4 的“看过”和“意见”，§5.6 的“看过怎么记”。

- **C1** `vitest rules/__tests__/seen.test.ts`：前面多了十行，仍算看过；内容改了一个字，不算；同一个文件里两处一样的改动各算各的；只改名、只改权限、二进制的，换了内容就不算；在“你上次退回以来”里按 `V`，起点时看过的文件才算看过；读失败时不往回写。
- **C2** `vitest data/__tests__/drafts.test.ts`：旧的已读标记，整份文件的哈希还对得上才搬，没有改动块的文件一律不搬；旧的草稿意见一条变一个 `comment:<编号>`，原文取现在的那一行。
- **C3** `e2e review-5`，`e2e review-6`，`e2e review-while-running`：还在跑时标一组看过、写一条意见，它又改了别的文件，再停到待评审：那一组仍算看过，意见还在，能退回。
- **C4** `gone lib/reviewState.ts`

### 7.6 退回，与回来以后

完成时：返工回来，默认只看退回以后的改动；你上次写的每条意见旁边写着：改了（在哪）、没动，还是原来的代码不在了。先完成 7.4 和 7.5。读 §4.4 的“范围”“退回”，§5.9 的 B12。

- **C1** `nextest tower-core each_comment_knows_what_became_of_its_lines`：B12 说的四种，各一例。
- **C2** `nextest tower-store what_was_sent_back_survives_a_restart`：以前退回的没有存，不出现这一块。
- **C3** `e2e send-back`：写总说明、退回、返工、回来，四步走一遍，回来时范围是“你上次退回以来”。没送到时字还在；话已经记下、只是没启动成的，写“已经记下，继续时带给它”，不留草稿。

### 7.7 直接改几行

完成时：选中几行就能改，写回去的只有这几行；别处已经变过，就不写，并把现在的样子拿给你看。先完成 7.5。读 §4.4 的“自己改几行”，§5.9 的 B19。

- **C1**〔外〕`nextest tower-supervisor writing_lines_back_changes_only_those_lines`：CRLF、没有结尾换行各一例，`git diff` 里只有那几行；不是 UTF-8 的被拒绝，写明原因，文件一个字节没变。
- **C2**〔外〕`nextest tower-supervisor lines_that_changed_meanwhile_are_not_written`
- **C3** `e2e review-7`：发出的是 `write_lines`，只带选中的几行和它们的原文。
- **C4** `gone lib/suggest.ts`；`! grep -rq 'write_file\|writeFile' apps/desktop/src apps/desktop/src-tauri/src`

`review-texts` 里讲“字还在、快照换了”的，改从“直接改”进；只讲编辑框的删掉，PR 里写明是哪几条。

### 7.8 看图、验收以后、换范围

完成时：旧的评审没有了。改动前后的图能对着看；验收以后写清东西在哪、下一步能做什么。先完成 7.4。读 §4.4 的“看图”和“验收以后”。

- **C1** `e2e review-8`：画面写明只在本地，没有发出 `push`。
- **C2**〔外〕`nextest tower-supervisor accepting_writes_a_branch_and_pushes_nothing`：仓库配一个裸的 `origin`；验收后本地多一个分支，`git ls-remote` 和之前一样。
- **C3** `e2e look-compare`：并排、叠加、差异，按住 `Space` 看改动前，宽屏、窄屏；缺一边时写原因，不画空框。
- **C4** `e2e change-scope`：换看哪一段，地址跟着变，写到一半的意见都在。上次运行开始，从“两个时刻之间”里选；端点已经不在时，仍写出它是什么、哪个提交。
- **C5** `gone components/Look.tsx views/review`。§4.4 已搬进 `docs/04`。

`review-panes.css` 从 536 行起是设置页（配对、推送、安静时段）和合同页（看图步骤、自主程度）的样式，先搬进 `workbenches.css`，8.2、9.4 各删自己的。

`flows` 里“the review queue steps through every ready goal”今天要求验收完自动打开第二个，改成停在原处，按 `↩` 才到下一个；7.4 到这里之前照旧自动开。

## 7.14 第 8 阶段 · 合同

### 8.1 开始之前看一眼

完成时：会成环的依赖、现在就能通过的标准、没提交的文件，后端在开始之前就说得出（画面在 8.2）；都不拦你，除了成环。读 §4.5 的“依据栏”，§5.9 的 B17、B30。

- **C1** `nextest tower-core a_cycle_is_found_before_the_start`：批准、修订、调度和这里用同一个函数，`run/dependencies.rs` 里不再有自己的一份。
- **C2** `nextest tower-supervisor the_look_before_a_start_says_what_would_change_the_result`：三种提醒各一例；没有跑过的写“没有跑过”，它自己不去跑。
- **C3** `nextest tower-core never_switching_models_is_a_choice`：“不换”、跟着设置走、自己定的，三种写进去再读出来都不变；旧合同照旧跟着设置走。
- **C4** `nextest tower-core each_problem_names_its_field`：`criteria.C1.command`、`budget.soft_usd`、`scope.include.3` 各一例；旧的编辑器改成按前缀认，照样标得出来。

`verify/mod.rs` 里已有一个 `preflight`，是开始以后才跑的，所以这里的叫 `before_start`。没提交的文件用 `git --no-optional-locks status --porcelain` 数，只读；`docs/10` 里“Tower 也不为此提示”那句同时改掉。

### 8.2 合同页

完成时：写一句话就能开始；要改别的，点哪行改哪行，错的那一格自己说哪里错。读 §4.5。

- **C1** `e2e contract-1` 到 `e2e contract-5`。§4.5 已搬进 `docs/04`。
- **C2** `vitest sheets/contract/__tests__/save.test.tsx`：连按两次“开始”只多出一个目标。先建、不批准，地址换成 `/g/<编号>/contract`，再批准；批准失败，再按一次只重试批准。
- **C3** `vitest sheets/contract/__tests__/holdout.test.tsx`：打字不丢光标；代码里还有 `TODO(human)` 的批准不了；推不出来时写原因，不给占位的草稿。
- **C4** `nextest tower-supervisor a_draft_that_is_still_a_template_is_refused`，`nextest tower-supervisor a_draft_picture_can_be_deleted`：前一条是后端同样拒绝；后一条是没存就离开时，`draft` 里的图真的删掉。
- **C5** `gone views/ContractEditor.tsx components/ContractSkeleton.tsx components/LookSteps.tsx views/goal/HoldoutDrafts.tsx lib/lookSteps.ts`。`styles/app/editor.css` 里只删合同的几段：设置、首次运行、姓名邮箱的样式也在里面，还要用到 9.4、9.5。
- **C6**（人）`contract-6`：用拼音写一份合同。

## 7.15 第 9 阶段 · 低频的几页

### 9.1 学习

完成时：批准一条经验，看得到它写进了哪份记忆、多了哪一行；后端一定会拒绝的，按钮按不动并写原因。先完成 4.5。读 §4.6，§5.9 的 B32。

- **C1** `e2e learning-1`，`e2e learning-2`，`e2e learning-3`。§4.6 已搬进 `docs/04`。
- **C2** `nextest tower-supervisor words_from_outside_must_become_yours_first`：高污染、含可疑指令的，不改字就拒绝，没有别的路；换了写到哪里，就写到那里，下一次运行交给 Agent 的系统提示里有这一行。
- **C3** `nextest tower-supervisor a_proposal_says_beforehand_why_it_cannot_be_approved`：像密钥的、只对一个目标成立的、要先改成你的话的，各一例；和真去批准时的拒绝是同一句。只对一个目标成立的，换成写进项目也照样拒绝。
- **C4** `vitest rules/__tests__/memory.test.ts`：超过 800 字时会丢掉哪几行，和 Rust 的 `newest_lines` 用同一组样例。
- **C5** `gone views/Learning.tsx`；`docs/09` §9.3.3 里没有“确认短语”了：`! grep -q CONFIRM docs/09-memory-and-learning.md`

“你在 G-0045 退回时写的”这样的来源句由 `origin` 拼出来，`evidence` 只存原话；今天存的是拼好的英文，库里旧的照原样显示。退回的话和平时带的话今天都记成 `mined_steering`，要靠 7.6 的 `sent_back` 才分得开：有它的记 `mined_review`，写“退回时写的”；别的写“说过”。先做这一个的话，一律写“说过”，由 7.6 补上。

### 9.2 删除之前先查，历史一页一页取，定时目标能改

完成时：删除之前逐项写明会失去什么；归档过的目标能一页一页取；定时目标不用删了重建。读 §2.9、§4.7，§5.9 的 B15、B29、B31、B38。

- **C1**〔外〕`nextest tower-supervisor removal_check_names_everything_that_would_be_lost`：没写进分支的、没验收过的、查不到的，各一例，前两种写出文件名。Agent 自己提交过、你没有验收的，算没写进分支；验收过、之后没再动的，什么都不会失去。
- **C2** `nextest tower-store history_comes_in_pages_of_fifty`
- **C3** `nextest tower-supervisor a_changed_schedule_runs_with_its_new_contract`：改了时间，下一次的时刻跟着变；合同有错的，不存并回第一条错误的原话，新建时也一样。

### 9.3 运维

完成时：合并队列、定时目标、历史、磁盘在一张纸上；读不到的写“没读到”，不写 0。先完成 9.2。读 §4.7，§5.9 的 B29。

- **C1** `e2e operations-1` 到 `e2e operations-4`。§4.7 已搬进 `docs/04`。
- **C2** `e2e all-projects-checked`：选“全部项目”时，每个项目的冲突都查过。
- **C3** `nextest tower-supervisor the_snapshot_leaves_ended_goals_out`：桌面和手机的快照里都没有，清理磁盘的清单里照样有，三处各读一遍。
- **C4** `nextest tower-supervisor an_ended_goal_never_comes_back`：清理了它的工作区、换了语言、离开了它的页面，流里都没有它的 `Goal`。
- **C5** `e2e archived-goal-opens`，`e2e palette-finds-archived`：从历史打开已归档的目标，是只读的目标页，不是“找不到”；正开着的那张收到 `Gone` 不关；`⌘K` 照样找得到它。
- **C6** `vitest sheets/operations/__tests__/cron.test.ts`：东八区、西五区的每天、工作日、每周，写进去再读出来是同一句。
- **C7** `gone views/Operations.tsx components/Console.tsx lib/cron.ts`

### 9.4 设置

完成时：改一项存一项；一项写错，只有它没存上，别的照存；`⌘K` 里打一项设置的名字，就跳到那一项。读 §4.8，§5.9 的 B16。

- **C1** `nextest tower-store one_setting_is_written_alone`：应用的设置和项目的设置各一例。改测试命令时，刚批准进项目记忆的一行还在；测试命令能清空。
- **C2** `nextest tower-supervisor a_new_engine_starts_with_its_own_default_model`：换了引擎，模型回到引擎的默认；`remote_token` 从这条路写不进去。
- **C3** `e2e settings-1`，`e2e settings-2`，`e2e settings-3`。§4.8 已搬进 `docs/04`。
- **C4** `e2e palette-finds-a-setting`
- **C5** `gone views/Settings.tsx views/SettingsIndex.tsx components/TestCheck.tsx components/ProvenanceFrame.tsx components/old.tsx`

### 9.5 首次运行与启动失败

完成时：缺什么写什么、怎么装，不妨碍你先选文件夹；数据打不开时窗口照开，说得出是哪一种、东西在哪、怎么办。读 §4.9。

- **C1** `e2e welcome-1`，`e2e welcome-2`，`e2e welcome-3`。§4.9 已搬进 `docs/04`。
- **C2** `nextest tower-supervisor each_way_the_data_fails_to_open_is_told_apart`：一个纯函数分出五种，各有中英两句：损坏、只读、来自更新的版本、另一个 Tower 正在用、升级前的备份写不成。
- **C3** `gone views/Welcome.tsx components/Demo.tsx components/GitIdentity.tsx styles/app/editor.css`
- **C4**（人）`TOWER_HOME` 指向一个写坏的数据库，打开真的应用：看到这一页，不是闪一下就没了；修好以后按“再试一次”就进去。

今天监督进程起不来，应用直接退出：它在 Tauri 的 `setup` 里启动（`src-tauri/src/lib.rs:493`），出错就整个崩掉，原因只在标准错误输出里。所以这一页光有画面没有用。4.4 起窗口已经先开好；这里要让 `setup` 在它起不来时也成功返回，留着失败的种类和原文，`snapshot` 回它；“再试一次”重新起监督进程，起来以后整页重新加载：更新的编号从头数。`docs/06` 和 `docs/17` 里“没有对话框”那两处同时改掉。

## 7.16 第 10 阶段 · 手机页

### 10.1 和桌面同一份令牌与字形

完成时：颜色和字形只有一份源文件；没有 Node 的机器上照样编译得过。读 §5.14。

- **C1** `nextest tower-supervisor the_phone_page_is_one_file_with_the_desks_tokens`：页面里有 `tokens.css` 与 `glyphs.json` 的全文；不引外部资源；写主题的那段脚本在 `<style>` 前面。
- **C2** `test -f crates/tower-supervisor/src/remote/page.css && ! grep -n 'oklch(' crates/tower-supervisor/src/remote/page.css`；`test ! -e crates/tower-supervisor/src/remote.html`
- **C3**〔外〕分两次提交。先拆文件、改名、嵌令牌：手机页的 7 张截图逐字节相同，做法同 2.1，跑的是 `e2e/phone.spec.ts`（`shots.spec.ts` 不拍手机页）。再换字形，重拍一套。用例读的是 `dump_views` 写出来的整页，和发出去的是同一份。
- **C4**（人）第二次提交的那一套里，只有字形变了：线粗 1.25 变 1.1，淡环 28% 变 30%。

拿桌面和 `remote.html` 比颜色、比字形的那几条单元测试（2.2、4.2 加的）一起删：只剩一份，没有可比的了。

### 10.2 首页与决定卡

完成时：选中和送出是两下；断了网，清单还在，按钮停用；桌面先答掉的，手机上不会答到下一件。读 §4.12。

- **C1** `e2e phone-2`，`e2e phone-3`，`e2e phone-5`。测试里的 WebKit 把 `-apple-system-body` 算成 13 px，真手机是 17：`openPhone` 把根字号钉成 17，`phone-5` 再用 22 量一遍，按钮换到下一行，没有横向滚动。
- **C2** `e2e phone-token`：配对失效和连不上，是两句不同的话；`#` 后面只有整整 64 位十六进制才当令牌，打开 `#/G-0047` 不会冲掉配对。`openPhone` 用的 `#token` 换成 64 位的。
- **C3** `e2e phone-draft`：写到一半重新载入页面，字还在。
- **C4** `e2e phone-twice`：放弃要按两次，第二下离第一下不到 600 ms 不算，过了 6 秒要从头来；卡不是因你换掉的，600 ms 内按不动。
- **C5**（人）`phone-4`：拿真手机走一遍，锁屏、断网、桌面先答。
- **C6** `nextest tower-supervisor a_phone_that_comes_back_learns_what_was_answered`：断开期间答掉的，重新连上的第一份状态里有，写得出在哪里答的。

进行中的行先留着“暂停”，10.3 有了目标页再拿掉：不然中间这一段，手机上暂停不了。

### 10.3 目标页

完成时：手机上看得到一个目标的答案、事实和每条标准的结果；你自己暂停的，手机上能继续。读 §4.12，§5.9 的 B20。

- **C1** `nextest tower-supervisor phone_1_what_only_the_mac_can_do_is_refused_with_a_reason`：直接调接口。`e2e phone-1` 只查页面：不画这些按钮，写明原因。§4.12 已搬进 `docs/04`。
- **C2** `nextest tower-supervisor only_what_you_paused_can_be_resumed_from_the_phone`：别的暂停、还有卡等着的，都拒绝。
- **C3** `nextest tower-supervisor the_phone_gets_a_goals_summary_and_criteria_only`：键名只有 B20 列的那些；没有合同、路径、命令、输出和声明。
- **C4** `e2e same-words` 加上手机页：同一个目标在桌面和手机上的句子逐字相同。
- **C5** `grep -q '状态：Accepted' docs/adr/260.md`

## 7.17 第 11 阶段 · 收尾

### 11.1 只剩一套样式

完成时：没有旧的层、旧的名字、`!important`。读 §5.10、§5.15。

- **C1** `test -z "$(grep -rnE '!important|@layer.*[ ,]old[ ,;{]' apps/desktop/src --include='*.css')"`。查减少动效和 `hidden` 的旧用例照旧通过：它们现在靠的就是其中两条。
- **C2** `gone styles/app styles/console.css styles/workbenches.css components views lib`
- **C3** `node tools/ui-rules.mjs` 通过，里面不再有例外名单。
- **C4** §7.5 的 C2：不超过 18,000 行。
- **C5** `test -z "$(grep -rnE 'tower\.(theme|size)"' apps/desktop/src --include='*.ts*')"`：4.4 留下的两个旧键，读一次、删掉的那段代码也没有了。

`styles/` 根上的两份用例没有跟着哪个模块走，也在这里搬：`cascade.test.ts` 搬到 `styles/__tests__/`，`imports.test.ts` 搬到 `shell/__tests__/`。

### 11.2 收紧上限

完成时：省下来的体积锁住，以后涨不回去。读 §5.12。

- **C1** `tools/bundle-budget.sh` 的默认值是：全部脚本 153,600，样式 16,384。`grep -q 153600 tools/bundle-budget.sh && grep -q 16384 tools/bundle-budget.sh && pnpm --dir apps/desktop build && tools/bundle-budget.sh`
- **C2** `tools/doc-numbers.sh`：两份 README 和 `docs/17` 的数字同时改好。

### 11.3 最低系统 15.4

完成时：装不上的旧系统，下载页和安装时都说得清。前提是你点过头。读 §5.2。

- **C1** `grep -q '"minimumSystemVersion": "15.4"' apps/desktop/src-tauri/tauri.conf.json && grep -q 'safari18.4' apps/desktop/vite.config.ts`
- **C2** 五份说明写的一样：`for f in README.md README.zh-CN.md CONTRIBUTING.md .github/workflows/release.yml .github/workflows/nightly.yml; do grep -q '15\.4' $f || exit 1; done`；`grep -q '状态：Accepted' docs/adr/261.md`

### 11.4 README 的截图

完成时：README 里的图是现在的界面。发版时做。

- **C1**（人）`SHOTS=<目录> tools/e2e.sh e2e/shots.spec.ts` 拍的 `final-*` 换进 `assets/screenshots/`，深浅各看一遍；两份 README 里 9 张图的替代文字跟着改，没有了的页面换成新的图。

### 11.5 文档归位

完成时：`docs/` 说的都是现在，没有“目标设计”。放在最后：它一合进去，这份目标也就没有了。读 §6.21。

- **C1** `test ! -e docs/redesign && test ! -e docs/19-anti-chat-console-design.md`
- **C2** 没有别处还指着它们：`test -z "$(git grep -lE 'docs/redesign|docs/19|19-anti-chat' -- .)"`；`test -z "$(grep -l '状态：Proposed' docs/adr/25[3-9].md docs/adr/260.md)"`（261 看你的决定）。
- **C3** `node tools/ui-rules.mjs`：它从 1.2 起就查 `docs/` 里的相对链接有没有指空；`tools/line-limit.sh` 通过。

指着它们的，除了相对链接还有代码字样：ADR 253、257、258，两份 README，`apps/desktop/DESIGN.md`，`PRODUCT.md`，`docs/04`，`docs/12`。§5.2 的“四个条件”和十条写法搬进 `docs/17`：第 12 阶段还要用。
