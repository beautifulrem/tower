# 6 · 实施计划

> 目标设计的落地次序。每一行是一个 PR。同一个编号在 [`7-goals.md`](7-goals.md) 里写着怎么算做完、跑哪条命令。
>
> - 不带 § 的数字是 PR 的编号（4.1），带 § 的是章节（§4.1）。没写哪份文档的 § 按第一个数字找：§2 在 [`2-structure.md`](2-structure.md)，§3 在 [`3-visual.md`](3-visual.md)，依此类推。
> - 路径省略了前缀：`views/`、`components/`、`lib/`、`styles/`、`shell/`、`data/`、`kit/` 等在 `apps/desktop/src/` 下，`e2e/` 在 `apps/desktop/` 下，`judge/` 在 `crates/tower-core/src/` 下，没写目录的 `.rs` 在 `crates/tower-supervisor/src/` 下。行号对应提交 `b57f5d2`。
> - “约”是这个 PR 新增与删除的行数，含测试；不含生成的类型和锁文件，也不含只搬位置、只改引用路径的行（它们单独一次提交）。它是估计。写到两倍时停下来，先找能不写的；测试不算在两倍里，该写多少写多少。
> - 【B21】这样的编号是要后端加的东西，写在 [`5-architecture.md`](5-architecture.md) §5.9。

## 6.1 一页看完

| 阶段 | 做什么 | 要先完成 | PR | 约 | 做完你会看到 |
|---|---|---|---|---|---|
| 0 止血 | 修现在会做错事、丢东西、说错话的缺陷 | | 27 | +3,440 −330 | 还是现在的界面，少了 25 个坑 |
| 1 网 | 补测试和量具，画面不动 | | 6 | +1,530 −50 | 没有变化；知道真窗口有多快 |
| 2 换值 | 换颜色、字体的值，结构不动 | | 3 | +430 −330 | 现在的版式，新的颜色和字 |
| 3 一条流与判断 | 数据只从一处进来，判断都搬进 Rust | 1 | 7 | +4,810 −2,170 | 同一个目标在各处说的话一字不差；不能做的事写明原因 |
| 4 桌子 | 列表、纸、命令表、浮层、顶栏 | 2、3 | 10 | +5,930 −5,550 | 一张列表铺满窗口，打开的东西盖在上面 |
| 5 决定卡与速览 | 回答一件事的全过程 | 4 | 5 | +3,490 −2,030 | 新的决定卡；点一行，旁边盖上一张窄纸 |
| 6 目标页 | 答案、证据、轨迹、带句话 | 5 | 7 | +4,290 −3,820 | 新的目标页 |
| 7 评审 | 一条滚到底的改动，和一直开着的关口 | 6 | 8 | +4,970 −7,260 | 新的评审 |
| 8 合同 | 新目标、草稿、修订 | 5 | 2 | +1,940 −1,680 | 新的合同页 |
| 9 低频的几页 | 学习、运维、设置、首次运行 | 4 | 5 | +3,090 −3,580 | 新的这四页 |
| 10 手机页 | 与桌面同一份令牌、字形、句子 | 5 | 3 | +1,100 −760 | 新的手机页 |
| 11 收尾 | 删旧样式、收紧上限、文档归位 | 6 到 10 | 5 | +100 −600 | 没有变化；仓库里只剩一套 |
| 12 Solid 2 | 单独升级框架 | 11，与 §5.2 的四个条件 | 1 | 到时再估 | 没有变化 |

界面源码现在约 24,900 行，做完约 16,500，上限 18,000。后端连同测试约增加 8,500 行。

## 6.2 次序

```
1 ─► 3 ─► 4 ─┬─► 5 ─┬─► 6 ─► 7 ─┐
             │      ├─► 8 ──────┤
             │      └─► 10 ─────┼─► 11 ─► 12
             └─► 9 ─────────────┘
```

图上没有的两个：第 0 阶段随时可以插进来，其中 0.1 最先，0.6 在 0.3 和 0.5 之后，0.19 在 0.6 之后，要把后面的目标交给 Tower 自己做就先合 0.26，其余互不依赖；第 2 阶段在第 4 阶段之前做完就行。

- 最长的一条链是 1 → 3 → 4 → 5 → 6 → 7 → 11。
- **每个 PR 合进去之后，应用都是完整能用的**，所以每个阶段结束时都能发版。没有长期分支，没有开关，没有新旧两份并存。
- **同一时刻只换一页，按编号的次序合。** 样式、词典和体积上限是共用的，两页一起换会互相挡住；一个旧文件在哪个 PR 里删，也是按这个次序对着真实的引用关系算的（§6.17）。能挪的只有两种：后端的 PR（6.1、7.2、8.1、9.2 这些）可以提前，和换页同时做；9.1 可以提到 4.5 之后。
- 第 4 阶段开始以后，旧页面不加新功能，只修会做错事、丢东西的缺陷。
- 想早一点试一遍“换一页”的做法，就把 9.1 学习提到 4.5 之后：只打开它的用例只有 4 条。它要用 3.6 的“为什么不能”那个类型，所以也不能更早。
- **两个 PR 合进去就退不回来：3.4、5.1。** 它们给库加列，要升库的版本号，旧版 Tower 从此打不开这个库。要退回旧版，得换回 `db-backups/` 里升级前的那份，之后的记录就没有了。所以合它们之前先发一版，5.2 要的列也在 5.1 里一次加完。

## 6.3 每个 PR 都要过

PR 模板里已有的（对使用者有什么变化、怎么测的、风险、怎么退回）照填。另外：

1. **上限没有抬。** `tools/bundle-budget.sh` 的五项、`tools/line-limit.sh`、`tools/doc-numbers.sh` 都过；体积变了 1 KB 以上，两份 README 和 `docs/17` 里的数字在同一个 PR 里改。脚本合计只剩 1,065 字节，而且没有白捡的：换打包选项只省 85 字节，词典里没有一个闲着的键（都试过）。所以换页的 PR 必须同时删掉旧页。实在放不下，单独提出来请你决定，不在换页的 PR 里顺手改上限。第 0 阶段怎么办见 §6.4。
2. **用例没有悄悄变少。** 换页前后各跑一次 `playwright test --list`，按标题比较；少掉的每一条都在 PR 里写明去了哪。没有放宽断言，没有新加固定的等待。
3. **画面变了的，两套截图比过。** `SHOTS=<目录> SHOTS_NOW=2026-11-27T05:11:00 tools/e2e.sh e2e/shots.spec.ts` 在改动前后各拍一套，中英、深浅都看。时间要钉住，不然“几分钟前”每张都不同。
4. **删干净了。** §5.15 里归这个 PR 的旧文件都已删掉；它的样式、词典键、单元测试也一起删，不留给 11.1。
5. **文案和结构分开提交。** 改词会牵动约 122 条用例，混在一起看不出是哪种改动弄坏的。
6. **加了新的事件种类**，就把库的版本号升一次，并把编号加进 §6.2 那张“退不回来”的名单。事件是按已知种类解析的，旧版遇到不认识的会读取失败；升了版本，它会一开始就说清楚“这是更新的 Tower 写的”。
7. **文档说的是现在。** 这一页在 `docs/04`、`docs/12`、`docs/16` 里的旧说法同时改掉（§6.21）。

## 6.4 第 0 阶段 · 止血

这些毛病在新界面里都不会有，但新界面到第 7 阶段才换完，这期间你天天在用旧的。每条都对着源码核过；0.12 和 0.20 还实际跑出来过。0.1、0.3、0.26 已经写好，各在一个本机分支上，还没推。

**先说体积。** 这一阶段的界面修复约要 2,100 字节，而合计只剩 1,065，合了 0.1 是 954，再合 0.3 是 702（以 `tools/bundle-budget.sh` 报的为准）。表里的行数多半是测试，不占体积：写好的 0.3 是 +323 行，脚本只多 252 字节。两条路，要你选一条：

- **甲，建议**：合计上限临时抬 2 KB 到 165,888，只为第 0 到第 3 阶段；3.7 合入时改回 163,840。3.7 把句子搬进 Rust，量过能腾出 2 到 2.7 KB，画句子的代码也从里面出；第 0 阶段和 3.1 用掉以后，留给 3.2 到 3.6 的约 400 字节。改不回去就停下来问，不在 3.7 里删功能来凑。
- **乙**：不抬。3.1 到 3.6 也要从这 702 里出，3.1 试做就用了 524，所以 0.3 以外，第 0 阶段大约只装得下一两条动界面的。按下面几张表的次序做，先做会替你做错事的、会丢东西的，放不下的留到 3.7 之后。

你没有点头之前按乙做。两条路都守一条：新加的句子写在 Rust 里用到它的地方（`tr!(lang, "…", "…")`，中英两份），界面只显示。3.7 反正要把它们搬过去，写在界面里等于占两次地方。`i18n.rs` 已经有 771 行，不往里加。后端没有地方说的几句（0.17、0.22、0.27 的确认框）才写进两份 `*.later.ts`。

**先清路**

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 0.1 | 合入 `fix/chinese-line-breaks`（提交 4914482）。它动了决定卡、共用件和手机页，后面都要改这几处 | **已写好** | |
| 0.2 | Playwright 升到 1.66。Dependabot 忽略 `solid-js` 的主版本并写明理由，再关掉它开着的那个 npm 组的 PR（现在是 #76） | `apps/desktop/package.json`、`pnpm-lock.yaml`、`.github/dependabot.yml` | +12 −8 |
| 0.26 | 标准点名的新用例，在改动前和“只留源码”那一遍里都不存在，一条都没选中，几种命令却各说各话：`nextest` 和 Python 自带的 `unittest` 被记成“只靠改过的测试才通过”，报高严重度，停下来问你；`cargo test 名字` 被记成“改动前就已通过”，其实什么都没跑；`pytest`、`node --test 文件` 在开始时就停下问你。Agent 一直没写那条用例，`cargo test 名字` 也算通过。另一头，`go test ./...`、`pnpm --dir 子目录 … 相对路径`、`npx @组织/包` 被当成点名了一个不存在的文件，只留源码那一遍和必然失败的测试从来不跑，也不说 | **已写好**：分支 `fix/absent-tests`（提交 ce1713e）。`crates/tower-supervisor/src/verify/bench.rs:450-480`、`bench/source_only.rs`、`bench/canary_step.rs`、`bench/checks.rs:189-195`：先问这一次是不是一条都没选中，是就不算通过；“文件不在”只看这一遍拿掉了哪些；`docs/07` | +435 −35 |

**会替你做错事**

| 编号 | 现在会怎样 | 改哪里 | 约 |
|---|---|---|---|
| 0.3 | 按 `1`，答的可能是刚插进来、你还没看到的另一张卡；`↩` 打开的也可能是它的目标。当前卡按“第几个”认，而屏幕把新来的画在组尾，按键却按急缓数，两份次序对不上；卡自己滑到指针下面，也算指向它。`J` 走到窗口外的卡，或者当前卡滚走了，`1` 照样答，而你没看见它。连按两下，同一张卡答两次，或者接着答了下一张。假设卡上写好的说明不随按键送出。目标页上的 `H` 也一样，推迟的是最急的那件，不是最上面那张卡 | **已写好**：分支 `fix/decision-keys`（提交 a0a1e99），接在 0.1 后面。`views/Inbox.tsx:25-38,67-79`、`views/Overview.tsx:80-84,153-156`、`views/GoalPage.tsx:92`、`components/DecisionCard.tsx:60-71,290-296`。当前卡按编号认，次序照屏幕上画的（`lib/linger.ts` 不用动）；指针的坐标变了才算指向；走到的卡滚进来；按键等于按那颗按钮，按钮看不见时先滚回来、不按，答过的卡不再发；不是自己翻过去的，600 ms 内不接受按键 | +320 −35 |
| 0.4 | 用拼音选字时，确认候选词的那下回车被当成了回车：半句话直接开始一个目标，命令面板执行命令，找文件的框打开文件，查看步骤多出一行，带句话的 `@` 列表选中文件。选字时按 `Esc`，写意见和改文件的框会关掉，字就没了。macOS 的 WebKit 里，这些按键不带 `isComposing` | 一个 `ime(event)`（§5.5 的三个条件）放进 `lib/keys.ts`，所有输入框都用它，只认 `⌘↩` 的几处也用。现在判断不全的：`views/Overview.tsx:360`、`components/Palette.tsx:198`、`components/LookSteps.tsx:79`、`views/review/sidebar.tsx:143`、`lib/keys.ts:90`。完全没有判断的：`views/goal/SteerBox.tsx:169-172`、`views/review/FileDiff.tsx:509-510,772-773`、`views/review/panels.tsx:473`、`components/DecisionCard.tsx:312`。两处原生的表单（`components/GitIdentity.tsx:46`、`views/Operations.tsx:113`）不用动：WebKit 只在 `keypress` 里提交表单，选字的那下回车不发 `keypress` | +195 −15 |
| 0.5 【B20】 | 手机上点一下就把预算翻倍，或者让它再返工一次。能回答什么是一份黑名单，以后新加的选项默认放行；在暂停的卡上只写字、不选，也会直接继续。“再按一次”按过以后一直有效 | `remote.rs:639-655` 改成没有通配分支的 `match`，名单是 §4.12 的表；没带选项的回答先看是哪种事；`remote.html:361-396`；`docs/08:139`、`docs/11:214`、`docs/16:186`、`SECURITY.md:31` | +150 −15 |

**会丢东西**

| 编号 | 现在会怎样 | 改哪里 | 约 |
|---|---|---|---|
| 0.6 【B2】 | CI 失败的卡请你“写给 Agent 的话”，写了不会送到任何地方。别的卡上写好了字再按选项，字也会丢 | 回答多带一句附言：`actions.rs:65-127`、`control.rs:424-462`、`extensions/tower-goal/policy.ts:53-77`、`pr.rs:236-252,264`、`crates/tower-supervisor/src/lib.rs`、`remote.rs`、`remote.html:385-390`、`components/DecisionCard.tsx:54-72,296-297`、`lib/api.ts`、`apps/desktop/src-tauri/src/lib.rs:390-396`；`docs/08:135` | +460 −40 |
| 0.7 【B22】【B15】 | 没验收的目标一点就归档，不问。之后“清理”会删掉它的工作区，而那是唯一的一份；移除项目也会一起删掉。验收过、退回又返工过的也一样：分支里只有上一次的 | `views/goal/GoalActions.tsx:60-73`、`views/Operations.tsx:87-95`、`lib/api.ts:98,102`、`control.rs:365`、`desk.rs:148-216`、`lib.rs:516-527,676-693`、`storage.rs:142-145,276-295`、`apps/desktop/src-tauri/src/lib.rs:415,425`；`docs/03:91`、`docs/findings.md` 的 F-050 | +330 −20 |
| 0.8 | 批准一份保留测试草案，会直接盖掉 `holdout/` 里的同名文件。这些文件不进 git，盖掉就找不回来。登记失败也不出声 | `project_check.rs:217-252`：先看同名文件在不在，再登记，最后才写文件 | +85 −3 |
| 0.9 | 在评审里改一行，写回的是整个文件：CRLF 变成 LF，末尾多一个换行，GBK 文本和二进制会被写坏 | `edits.rs:114-130`、`lib.rs:339-355`、`apps/desktop/src-tauri/src/lib.rs:202`、`lib/api.ts:64`、`views/review/FileDiff.tsx:173,495`、`views/Review.tsx:177-199,236-264`、`lib/suggest.ts:21-30` | +210 −20 |
| 0.10 | 一个文件显示的行超过 400，或者显示整个文件时，在里面写批注，滚动 1 px，字就没了 | `views/review/VirtualBody.tsx:125-132`：行按自己的对象认，不每次新建；正在写批注的那一行滚到窗口外也不拆 | +130 −6 |
| 0.11 | 设置里有一项读不懂（例如装回旧版），整份退回默认值；下次保存就把你原来的全盖掉 | `crates/tower-store/src/settings.rs`：逐项读，只有读不懂的那项用默认值 | +45 −4 |

**会说错话**

| 编号 | 现在会怎样 | 改哪里 | 约 |
|---|---|---|---|
| 0.12 【B18】 | “只改了格式”会藏住真的改动。Python 一行移出 `if`、YAML 换了父键、加一行 `// eslint-disable` 或 `# type: ignore`，都算“格式”；三行挪走时顺带移出 `if`，算“只挪了位置” | `crates/tower-core/src/review.rs:202-242` 两样都只认行尾空格和空行；`crates/tower-ast/src/moved.rs:48-54,96,139-141,187` 比较时带上注释，字符串里的空白原样留着；`edits.rs:263,334-343`：五种语言只听语法树。`normalize_node` 不动，查绕过手段的代码也在用它。`docs/04:108` | +150 −25 |
| 0.13 | 快照没有验证过，验收面板照样写“全部 N 条机器标准通过” | `views/review/panels.tsx:199-212,339-363,427`、`views/Review.tsx:732-746`：有机器标准而快照没验证过，算阻止，旁边放“重新验证”；细节没取到，也算阻止，旁边放“重试” | +115 −10 |
| 0.14 | 绿勾画错三处。速览里过期的通过还是绿的；已合入但不作数的目标还是绿的；轨迹里“改动前就已通过”画绿勾，而新测试在改动前本该失败，却画成红 × | `components/PeekDrawer.tsx:136`、`components/Glyph.tsx:59-60`、`components/Trace.tsx:399` | +50 −10 |
| 0.15 | 轨迹只写“验证完成”“准备命令完成”，不说成没成。取消勾选也写成“你勾选了” | `crates/tower-core/src/i18n.rs:698-770` 的 `event_words` 补上这三种，句子放 `briefing.rs`；界面本来就先用后端给的句子，两份词典里对应的键删掉 | +80 −8 |
| 0.16 | 两个快照比不出来时，悄悄换成另一段给你看，标题还写着原来那段。“上次评审以来”也一样 | `edits.rs:252`：给了起点而找不到就报错；`views/Review.tsx:64-65` 不再吞掉错误，`:556-567` 的错误页多一个“全部改动” | +80 −6 |
| 0.27 | PR 已经开着，再点“推送，更新 PR”：提交推上去了，却报“创建 PR 失败”，轨迹里也没有这次推送。它又去跑了一遍 `gh pr create`，而同一个分支已有 PR 时那条命令一定报错 | `pr.rs:41-121`：开不开 PR 由一个纯函数决定；`views/goal/GoalActions.tsx:26-34,106-109`：PR 开着时，确认框和发出去的命令都是“只推送” | +85 −15 |

**用不了**

| 编号 | 现在会怎样 | 改哪里 | 约 |
|---|---|---|---|
| 0.17 | 只改名、只改权限的文件让整个评审变成错误页 | `lib/diffview.ts:46-64`、`views/review/FileDiff.tsx:74,89,320`、两份 `*.later.ts` | +75 −3 |
| 0.18 | “每行一条”的框打不进空格和换行 | `views/ContractEditor.tsx:64,331-342`、`views/Settings.tsx:51-55,358-364`、`components/ui.tsx`：框里存你打的原文；每次输入照旧把拆好的各行写进合同或设置，只是不再用它回填这个框 | +90 −20 |
| 0.19 | 它改了依赖，卡上没有“让 Agent 换个做法”。验证环境出错时，卡上两个按钮做的是同一件事 | `actions.rs:20-38,128-272`、`crates/tower-core/src/i18n.rs:156-250`、`prompts.rs`、`control.rs:123`、`remote.rs:643-655`、`docs/03:79` | +95 −6 |
| 0.20 | macOS 27 上，往上翻轨迹会一下跳过一整页：新系统自己补了一次滚动，我们又补一次 | `components/Trace.tsx:163-169`；`styles/app/decisions.css:448` 的 `.trace-scroll` 加 `overflow-anchor: none` | +30 −1 |
| 0.21 | 一个目标有两件事时，按 `G` 停在它那里，后面的目标到不了 | `App.tsx:41-47`、`lib/nextItem.ts`：一个一个走等你的目标，记住走到哪了 | +45 −6 |
| 0.22 | 运行中也能去勾人工标准，勾了才报错 | `views/goal/CriterionRow.tsx:49,71`、`views/review/panels.tsx:313`、两份 `*.later.ts` | +45 −4 |
| 0.23 | 评审的文件头不粘在顶上，长文件滚下去就不知道在看哪个 | `styles/app/review.css:331`：`hidden` 改成 `clip`；`:237` 的 `.review-diff` 加 `scroll-padding-top: 32px`，不然按 `↑` 走到的行藏在文件头下面 | +20 −1 |
| 0.24 | 合并队列的第一个写成“#2” | `views/Operations.tsx:175`；从 0 数起的假数据：`e2e/rich.ts:509-510`、`e2e/layout.spec.ts:235-236`、`views/__tests__/ConsoleViews.test.tsx:115` | +40 −6 |
| 0.25 | 带句话时附图：GIF 能选上再报错；粘贴、拖进来的，超过 8 MB 或不是这几种格式就悄悄不见 | `views/goal/SteerBox.tsx:15-21,36-44,134`、`views/ContractEditor.tsx:264`：界面不自己挑，是图片就交给 `save_attachment`（它收 PNG、JPEG、WebP，不超过 10 MB），拒绝时写“文件名：原因” | +65 −10 |

**出口**：27 条都已合入，走乙的写明哪几条留到了 3.7 之后；0.4 有人在真的应用里用拼音试过。没有列进来的旧缺陷不在旧界面上修，它们随那一页一起消失，核对表在 §6.18。

## 6.5 第 1 阶段 · 网

换页时靠测试知道丢了什么，可现在的网有洞：界面会发 56 种动作命令，其中 35 种没有任何测试断言过它真的发了出去；测试里有 859 处靠类名找元素，类名一改，“某某不存在”这种断言就会空过。这一阶段不改画面，测的都是今天的行为。新写的用例按角色和名字找元素，换页时断言照旧，改的只是怎么找到它。

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 1.1 | 假后端变严：不认识的命令报错，并让正在跑的用例失败，界面把错误吞掉也一样；每次返回新的对象，送进来的参数也先复制；同一个事件的多个监听者都收到，取消监听的不再收到。页面抛错、控制台有警告或错误，用例也算失败 | `e2e/tauri.ts` | +120 −30 |
| 1.2 | 写法检查的第一版：§5.3 那张表里标着 1.2 的三条。现在就在空过的 4 处改成查结构：`review-notes.spec.ts:49`、`flows.spec.ts:2459`、`flows.spec.ts:2565`、`phone.spec.ts:667` | `tools/ui-rules.mjs`、`tools/ui-rules.test.mjs`，接进 `apps/desktop/package.json` 的 `check` | +220 −15 |
| 1.3 | 13 种不可逆或对外的命令各一条用例，断言后端收到了什么：`ratify` `abandon` `archive` `push` `rollback` `undo_rollback` `revert_hunk` `remove_workspace` `remove_project` `enqueue_merge` `remove_from_merge_queue` `reorder_merge_queue` `install_update` | `e2e/commands.spec.ts` | +260 |
| 1.4 | 其余 22 种：`pause` `resume` `retry_verify` `human_check` `open_workspace` `mark_viewed` `amend_contract` `open_file` `quick_goal` `answer_assumption` `reject_proposal` `check_integration` `create_scheduled_goal` `toggle_scheduled_goal` `reverify_merge_queue_entry` `check_merge_queue` `add_project` `check_project` `open_pi_login` `start_demo` `set_project_loopback` `generate_holdout_drafts` | 同上 | +310 |
| 1.5 | 没有用例按过的键（`N` `G` `⌘⌥↓` `⌘3` `⌘4`；概览的 `↓` `↑` `1`–`9` `/`；速览的 `P`；需要你的 `K` `↓` `↑` `↩` `R` `H` `1`–`9`；目标页的 `P`；评审的 `J` `K` `V`，写意见的 `⌘↩`，看图的 `1` `←`；命令面板和跳文件的 `↓` `↑`；带句话的 `⌘↩` `⌘⌥↩`）；没有推过的更新（`inbox` `stream` `projects` `toast`）；从通知打开；菜单栏转给页面的 14 项 | `e2e/keys.spec.ts`、`e2e/pushes.spec.ts` | +300 |
| 1.6 | 真窗口的量具：一个小 Swift 程序开真的 WKWebView，量 §5.12 里标着 `webview` 的几项。从 `prototype/probe/` 搬来，现在在 [`tools/webview/`](../../tools/webview)，补 `idle`、`text` 两个场面、上限和退出码。这时量的是照计划写法做的样例页：旧界面有不停的动画，闲着那一项本来就过不了 | `tools/webview/`；指向 `prototype/probe/` 的链接同一个 PR 里改 | +320 −5 |

**出口**：1.6 在能找到的最老的机器和系统上跑过，§5.12 的上限都过。**过不了又修不好，就停在这里重新讨论外壳，不往下做。** 之后每个阶段结束时再跑一次。

## 6.6 第 2 阶段 · 换值

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 2.1 | 样式分层（§5.10）：旧文件放进 `old`；`base.css` 里写在元素上的规则搬进 `reset`、`base` 两层，写在类上的留在 `old`，值都不变。`styles/app/controls.css` 里写在 `input`、`textarea` 上的那几条也留在 `old`，随 4.2 走 | `styles/app.css`、`styles/base.css`、`main.tsx`；`lib/__tests__/cascade.test.ts` 按 `@import "…";` 的字面读样式，`e2e/flows.spec.ts:962` 只在样式表顶层找 `@keyframes`，两处跟着改 | +110 −40 |
| 2.2 | 令牌换成原型的值，只换颜色、影子、圆角，对照表在 §3.13。旧名字暂时指向新名字。对比度测试扩到每个“墨色 × 底色 × 悬停、选中”。手机页里的那份、窗口自己的底色一起改 | `styles/tokens.css`、`remote.html`、`apps/desktop/src-tauri/tauri.conf.json` 的 `backgroundColor`；`lib/__tests__/inks.test.ts` 换成 `styles/__tests__/tokens.test.ts`；`cascade.test.ts` 写死了改动底色的旧值，那一条并进来 | +260 −220 |
| 2.3 | 字体：`-apple-system` 排到苹方前面，去掉 55 处 `halt` | `styles/tokens.css`、`styles/base.css`、用到 `halt` 的 25 个文件 | +60 −65 |

**出口**：2.1 前后的整套截图逐像素相同。2.2、2.3 之后你看一遍深浅两套，这是第一次能看见新样子的时候，有意见现在提最便宜。

## 6.7 第 3 阶段 · 一条流与判断

先让数据和判断可靠，再换画面。这一阶段画面还是旧的，但已经在读新的数据，所以每个 PR 都能单独验证。

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 3.1 【B21】 | 更新带编号，`snapshot()` 一次给全：目标（连同已归档、已放弃的）、需要你的事、推迟的、项目，命令 `goals`、`inbox`、`snoozed_inbox` 随之删掉。10 处 `sink.emit` 收成 `Inner::emit` 一处，外壳收到只排队。界面的收件口换成 `data/store.ts`，漏了自己重取 | `api.rs`、`inner.rs`、`settings_api.rs:60`、`lib.rs:212,549`、`run/events.rs:68`、`examples/dump_views.rs`；外壳 `apps/desktop/src-tauri/src/lib.rs`；`lib/store.ts` 拆成 `data/store.ts`、`clock.ts`、`solid.ts`，`lib/api.ts` 搬到 `data/`；其余见表下 | +730 −310 |
| 3.2 【B21】 | 环境、设置、计数也进流；引擎能不能用由后端说清是哪一种。启动时的 12 个请求变成一次快照，命令 `projects`、`settings`、`sandbox_posture`、`engines` 随之删掉；`startup_route` 留到 4.4；`environment` 留着，意思改成“再查一遍”。手机页断开、合并队列出现冲突会自己更新 | `api.rs`、`inner.rs`、`lib.rs`、`desk.rs`、`settings_api.rs`、`remote.rs`、`actions.rs`、`merge_queue.rs`、`learning.rs`、`schedule.rs`、`crates/tower-core/src/ops.rs`、`apps/desktop/src-tauri/src/lib.rs`、`examples/dump_views.rs`；`data/store.ts`、`data/api.ts`，和叫 `refreshProjects`、`refreshEnvironment`、`refreshConsoleMeta` 的 8 个界面文件 | +520 −240 |
| 3.3 【B21】 | `detail_rev` 与 `cell`，换掉 18 处 `createResource` 和三份“哪些事件不相关”的清单 | `crates/tower-core/src/event.rs`、`view.rs`，`crates/tower-store/src/summaries.rs`、`events.rs`，`lib.rs`、`merge_queue.rs`、`verify/bench/held_out.rs`；`data/cell.ts`、各视图 | +450 −400 |
| 3.4 【B24】【B31】 | `turn` 与 `since`。库加一列 `state_since`，换了组才写，旧数据照同一条规则补。同一次升库里，定时目标加上“上次为什么没跑成”，计数从这里开始数它。旧的侧栏、概览、`G`、`⇧R` 在这里就改用同一个次序，画法不变。把全部输入组合走一遍的测试从这里开始建 | `judge/`、`schedule.rs`、`actions.rs`、`lib.rs`、`remote.rs`；`crates/tower-core/src/view.rs`、`ops.rs`；`crates/tower-store/src/schema.rs`、`events.rs`（写状态只有这一处）、`goals.rs`、`summaries.rs`、`schedule.rs`；`rules/order.ts`、`rules/things.ts`、`data/store.ts`、`lib/reviewQueue.ts`、`App.tsx`、`components/Sidebar.tsx`、`views/Overview.tsx` | +640 −140 |
| 3.5 【B4】【B13】 | 逐条标准的记号 `marks`；活动行里的对象是不是代码；靠不作数的通过说“已满足”，写“没法确认” | `judge/marks.rs`；`crates/tower-store/src/summaries.rs`、`goals.rs`、`events.rs`；`crates/tower-core/src/view.rs`；`run/asks.rs` | +480 −60 |
| 3.6 【B24】 | `refuse`：命令动手之前先问它，界面的按钮读同一个答案 | `judge/refuse.rs`、`lib.rs`、`control.rs`、`actions.rs`、`edits.rs`、`goal_contract.rs`、`merge_queue.rs`、`desk.rs`、`storage.rs`、`pr.rs`、`remote.rs`；`crates/tower-core/src/view.rs`、`crates/tower-store/src/summaries.rs`；各视图；`docs/03` | +950 −300 |
| 3.7 【B24】【B34】 | `words`：一行、答案、事实、下一步的句子都在 Rust 里，两种语言。旧视图改读它，界面里的句子和对应的词典键删掉。GitHub 的检查分成五个值，没跑的不再算过了 | `judge/words.rs`、`pr.rs`、`run/mod.rs`、`merge_queue.rs`；`crates/tower-core/src/i18n.rs`、`view.rs`、`event.rs`；`crates/tower-store/src/summaries.rs`、`events.rs`；新的 `kit/Words.tsx`（当前时间由外面传）；`lib/labels.ts`、`lib/discounted.ts`、`lib/format.ts` 照 §5.15 的表拆开；`lib/i18n.ts` 与 `lib/locales/` 搬到 `locales/`，词典的文件名不变。`plugins/localeKeys.ts`、它的测试、`test/setup.ts`、`lib/__tests__/i18n.test.ts` 里写死的目录跟着改 | +1,040 −720 |

3.1 照着做过一遍（2026-12-25），在本机分支 `rehearsal/numbered-updates`（提交 3b5a7b0）上：标准全过，451 条端到端用例的断言一条没改，71 张截图逐字节相同，脚本多 524 字节。它从 0.1 直接长出来，那时别的都还没做，所以只当参考，不直接合。因此知道表里没写下的还有：

- 自己另存了一份数据、漏了以后也要重取的 `views/GoalPage.tsx`、`views/Review.tsx`、`components/Trace.tsx`：3.3 之前没有 `cell`，它们都看着 `lost`。
- 读 `state.now` 的 11 个文件和 `components/Chrome.tsx:41-43`，改读 `clock.ts`；直接引用 Solid 子包的 `main.tsx`、`components/Console.tsx`、`views/ContractEditor.tsx`。
- `crates/tower-supervisor/tests/flow.rs` 里的另一个 `UiSink`；`e2e/tauri.ts`：假后端的更新也编号，加一个故意漏一条的开关；`dump_views.rs` 写一份 `snapshot.json`，取代 `projects`、`goals`、`inbox` 三份。
- `data/store.ts` 这时约 490 行：提示、动态、草稿、安静时段先留在里面，随各自的 PR 搬走。

另外几条：

- 3.2 起侧栏不再写开着几个定时目标，那个数没有人用它做决定；`missed` 到 3.4 之前都是 0。
- 从 3.4 起，用例改一个目标的状态，都经过 `e2e/rich.ts` 的同一个助手：`turn`、`since`、`marks`、`cannot`、`words` 一起给，列表和细节两份一起写。这几样由 Rust 算好放进假数据，只改 `state` 的话，画面自相矛盾。桌面的 238 条端到端用例里，今天有 17 条自己改，51 条经过那里的 10 个助手。
- 3.6 会让 19 条 Rust 用例不过，都是带着没答的卡直接继续的：改成答卡。`tests/budget.rs:261` 停在时长上限，那张卡上没有“继续”，要重写。
- 3.7 搬目录，约 55 个文件只改引用；约 54 条断言旧句子的用例要改字。各自单独一次提交。

**出口**：同一个目标在侧栏、概览、速览、目标页上的句子逐字相同（手机页等 10.3）；人为漏掉一个编号，画面自己补齐；§5.6 的七条定律中，除验收关口的两条（第 1、2 条，等 7.4）外都有测试守着。

## 6.8 第 4 阶段 · 桌子

拆成十步，每一步删掉一样旧的，所以没有一个 PR 要同时看两套界面。

| 编号 | 做什么 | 删掉 | 约 |
|---|---|---|---|
| 4.1 | 命令登记表与唯一的按键入口（§5.5）。旧页面的按键全部改走它 | `lib/keys.ts`、`lib/menu.ts`、`lib/layers.ts` | +600 −350 |
| 4.2 | 零件 `kit/`，和只给测试用的零件页 `kit.html`（不进发布包）。旧页面同时换用新零件；只有旧页面用的四个搬进 `components/old.tsx` | `components/ui.tsx`、`components/Glyph.tsx`、`lib/autogrow.ts`，`main.tsx` 里监视全页输入框的那一段 | +1,430 −950 |
| 4.3 | 三种浮层，和 `⌘K`、`?`、活动与错误、确认 | `components/Palette.tsx`、`ShortcutSheet.tsx`、`Activity.tsx`、`lib/native.ts`、`lib/fuzzy.ts`、`lib/pinyin.ts`、`lib/recent.ts` | +600 −700 |
| 4.4 【B26】 | 窗口在 Rust 里创建，主题、字号、语言、地址随窗口给。改 `apps/desktop/src-tauri/src/lib.rs`、`tauri.conf.json`、`crates/tower-core/src/view.rs` 的 `Settings`、`index.html`、`main.tsx`、`data/prefs.ts`、`views/Settings.tsx` | `public/theme-boot.js`、`lib/theme.ts`、命令 `startup_route` | +220 −110 |
| 4.5 | 地址与纸。旧页面先原样放进纸里。`import()` 都收进 `lazy.ts`，按需的那一块由 `rest.ts` 转出：现在是 `views/Learning.tsx` 顺带转出 13 个模块。`notify.rs`、`TOWER_OPEN` 给出的地址换成新写法 | `App.tsx`、`lib/nav.ts`、`lib/reviewQueue.ts`、`lib/prewarm.ts` | +730 −520 |
| 4.6 | 新的列表先以 288 px 的样子换掉侧栏 | `components/Sidebar.tsx` | +600 −400 |
| 4.7 | 列表铺满窗口，概览没有了。首次运行页和旧的速览抽屉今天只挂在概览里，改挂在 `shell/Fleet.tsx`（抽屉到 4.8）。真窗口的量具从这里起开真的应用（§5.12）：假后端搬出 `openTower`，放进两边都用的一个文件 | `views/Overview.tsx`、`components/GoalRow.tsx`、`styles/app/overview.css`、`lib/flip.ts`；没有人再调用的命令 `quick_goal`（连同 1.4 里它的那条用例） | +500 −1,400 |
| 4.8 | 窄的纸：等你的目标放旧的决定卡，别的写一句答案、几句事实（都来自 3.7 的 `words`）。“需要你”页和速览抽屉没有了 | `views/Inbox.tsx`、`components/PeekDrawer.tsx` | +250 −480 |
| 4.9 【B39】 | 顶栏：例外才出现的一格、推迟、回执。§4.1 搬进 `docs/04`；写法检查从这里起多查一条：`docs/04` 里没有标（人）的每条验收都有同名的用例 | `components/Chrome.tsx`、`components/TelemetryStrip.tsx` | +570 −600 |
| 4.10 【B8】【B27】 | 排在第几个、在等谁；菜单栏补齐 §4.11 的表，不能做的变灰。改 `run/mod.rs`、`run/dependencies.rs`、`summaries.rs`、`inner.rs`、`apps/desktop/src-tauri/src/menu.rs` | | +430 −40 |

- 4.1 先把旧页面的键照今天的 `docs/16` 登记进去，`where` 里暂时多三个：`inbox`、`overview`，和旧的速览抽屉 `peek`（到 4.8）。之后哪个 PR 换掉一页，就删掉那一页的行，`docs/16` 同时改。
- 4.5 做完时，桌子还是旧的侧栏加概览，概览仍是一页，打开别的就卸下；打开的页盖住右边，和今天一样宽。窄的纸到 4.8 才有，`/inbox` 这个地址只活在 4.5 到 4.8 之间。
- 4.6 起纸比原来的页面窄 62 到 90 px（旧侧栏 232，窗口不到 1200 时 204；新列表 288，再加 6 的缝），而旧页面的 `@media` 看的是窗口宽度。所以从 1040 到 1440，每个旧页面都要看一遍有没有横向溢出。
- 4.8 以前，点一行、按 `↩` 都是打开目标，`Space` 仍开旧的速览抽屉。4.6 时概览还在：它开着，这几个键和 `J` `K` 归它；别的页开着，归列表，只有 `Space` 要等 4.7：抽屉在那之前只挂在概览里。
- 右键菜单、推迟的菜单在 4.3 做成零件，4.6 起接上。
- 用例里的旧地址（`overview`、`goal/G-0001`、`review/G-0003`、`inbox` 等 8 种）不逐条改：4.5 在 `e2e/tauri.ts` 的 `openTower` 里换成新地址；同一个文件里“每页看哪个元素算画完”的那张表，换哪页改哪行。

**出口**：[`4-pages.md`](4-pages.md) §4.1、§4.10 的验收条目全部有用例且通过。

## 6.9 第 5 阶段 · 决定卡与速览

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 5.1 【B1】【B3】 | 选项带结构（送不送附言、后果、动词），问话按事实写；卡上“要看的”带结构（命令、输出、没过的标准、发现、检查）。给看不见的字符写名字的函数也在这里加，5.3、5.5、手机页都用它。两处旧的画法跟着读新的结构 | `crates/tower-core/src/view.rs`、`i18n.rs`、`judge/options.rs`，`crates/tower-store/src/inbox.rs`、`schema.rs`，`actions.rs`，暂停目标的地方（`verify/`、`run/`、`instructions.rs`、`control.rs`）和 `pr.rs`，`apps/desktop/src-tauri/src/notify.rs`；`components/DecisionCard.tsx`、`remote.html` | +900 −250 |
| 5.2 【B2】 | 流里多一条“已答复”：谁、在哪、回答了什么、被哪一件替换。关掉一件事的每个地方都交出编号；没办成的，按原编号重新打开 | `api.rs`、`actions.rs`、`control.rs`、`goal_contract.rs`、`pr.rs`、`remote.rs`、`inner.rs`、`run/`，`crates/tower-store/src/inbox.rs`，`data/store.ts` | +380 −60 |
| 5.3 | 决定卡：状态机、二十三种卡、草稿。旧的目标页同时换用它 | `parts/Decision/`、`data/drafts.ts`、`data/send.ts`；删 `components/DecisionCard.tsx`、`lib/linger.ts`、`styles/app/decisions.css` 里的卡片部分 | +1,230 −1,520 |
| 5.4 【B40】 | 速览补齐：每条标准一行（刻度、名称、结果），改动合计一行，最近的四条动静，它们的句子由 Rust 写好。矩阵等 6.2 | `sheets/goal/`；`crates/tower-core/src/briefing.rs`、`i18n.rs` | +720 −90 |
| 5.5 【B28】 | 通知：点了打开那件事，几件合成一条的到概览；审批的正文是理由加命令，先给看不见的字符写出名字；“两分钟内切回来就当你点了”删掉。发不发的规则不变，补成一张真值表 | `apps/desktop/src-tauri/src/notify.rs`、`lib.rs`，`crates/tower-store/src/inbox.rs`，监督进程的 `lib.rs` | +260 −110 |

**出口**：§4.2 的 8 条，§4.11 的 3 条。这时“三秒内答出五个问题”第一次可以真的测：找一个有十几个目标的真实桌面，掐表。

## 6.10 第 6 阶段 · 目标页

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 6.1 【B9】【B10】 | 标准的基线分四种、被拒绝的行、不作数的原因、保留测试跑了几个；发现带种类、牵涉的标准、文件与行 | `crates/tower-core/src/view.rs`、`event.rs`、`sentinel.rs`、新的 `finding.rs`，`crates/tower-store/src/goals.rs`、`events.rs`，`verify/`、`instructions.rs`、`run/events.rs` | +620 −100 |
| 6.2 | 证据矩阵与输出。先放在旧的目标页里，速览里换掉 5.4 那几行 | `parts/Evidence.tsx`、`kit/Matrix.tsx`、`kit/Output.tsx`；删 `views/goal/CriterionRow.tsx` | +750 −400 |
| 6.3 【B6】【B7】 | 答案、事实、下一步、改动摘要、PR；准备与验证的步骤，验证到第几条；先看哪里 | `sheets/goal/`、`parts/Changes.tsx`；`verify/mod.rs`、`verify/bench.rs`、新的 `verify/progress.rs`，`edits.rs`（分组和评审用同一个函数），`crates/tower-core/src/view.rs`、`review.rs`、`event.rs`、`judge/words.rs`，`crates/tower-store/src/summaries.rs`；删 `views/goal/GoalActions.tsx`，和 `GoalBlocks.tsx` 里接过来的几段 | +700 −600 |
| 6.4 【B33】【B41】 | 轨迹（§5.8），能只看一种；你带过的话能一键记进项目记忆 | `parts/Trace/`、`rules/fold.ts`；新的 `crates/tower-core/src/trace.rs`，`crates/tower-store/src/events.rs`、`lib.rs`、`learning.rs`；`tools/webview/`；删 `components/Trace.tsx`、`Live.tsx`、`Pr.tsx`、`lib/refit.ts` | +680 −1,230 |
| 6.5 【B23】 | 带句话：排队、已送达、没送到；接着同一个会话的，看到过的不再说一遍。附图的那几个函数合同页也在用，单独成一个零件 | `parts/Say.tsx`、`parts/Attach.tsx`；`control.rs`、`run/`，`extensions/tower-goal/acp.ts`；删 `views/goal/SteerBox.tsx` | +520 −310 |
| 6.6 【B14】 | 依据栏的合同；“Agent 称”，假设在那里也能裁定；经过：历次运行、回到某次开始时、撤销 | `sheets/goal/`、`parts/Said.tsx`，`crates/tower-core/src/view.rs`、`crates/tower-store/src/goals.rs`；删 `views/GoalPage.tsx`、`views/goal/ContractRail.tsx`、`views/goal/GoalBlocks.tsx`；`tools/bundle-budget.sh` 里认目标页那一块的文件名（上限不动） | +600 −1,120 |
| 6.7 【B5】 | 你离开以后：离开多久、期间发生了什么 | `apps/desktop/src-tauri/src/lib.rs`、`desk.rs`、`crates/tower-core/src/briefing.rs`、`crates/tower-store/src/events.rs`、`goals.rs`、`shell/Fleet.tsx`、`sheets/goal/` | +420 −60 |

**出口**：§4.3 的 10 条。

## 6.11 第 7 阶段 · 评审

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 7.1 【B35】 | 改动视图。先放在旧的评审里，一次还是一组；从[参考实现](../../tools/webview/blocks.ts)写起。整份文件的编辑框和“应用建议”原样搬过来，7.7 再删 | `parts/Diff/`、`views/Review.tsx`；删 `views/review/FileDiff.tsx`、`VirtualBody.tsx`、`diffSelect.ts`、`lib/diffview.ts`、`lib/virtualDiff.ts`、`lib/worddiff.ts`、`lib/motion.ts`；`lib/highlight*.ts` 搬进来；`crates/tower-core/src/text.rs`、`view.rs`、`edits.rs`、`crates/tower-git/src/diff.rs` | +1,150 −1,750 |
| 7.2 【B11】 | 组的理由带结构；要读多少行；每组约 200 行；组内先定义后使用 | `crates/tower-core/src/review.rs`、`view.rs`；`crates/tower-ast/`：一个文件定义、用到哪些顶层名字；`edits.rs`：把这些名字，和哪几处是挪位、是格式，交给 `build_units`；把理由当字符串用的 `views/Review.tsx`、`views/review/sidebar.tsx`、`notes.tsx` | +500 −170 |
| 7.3 | 一条滚到底，加目录；`⌘P` 跳到文件。旧的验收、验证、退回三块面板和时间线、看图先原样接上，7.4、7.8 再换 | `sheets/review/`；删 `views/Review.tsx`、`views/review/sidebar.tsx`、`fitStats.ts`、`lib/filetree.ts` | +850 −1,320 |
| 7.4 【B25】 | 关口，连同退回的框。验收命令动手前用同一个函数再核一次。填姓名邮箱的两个输入框做成 `parts/Identity.tsx`，设置和首次运行以后也用它 | `judge/gate.rs`、`actions.rs` 的 `accept`、`rules/verdict.ts`、`parts/Identity.tsx`；删 `views/review/panels.tsx`、`notes.tsx`、`types.ts`、`components/Honesty.tsx`、`HonestyCore.tsx`、`views/goal/ext.ts` | +850 −1,700 |
| 7.5 【B36】 | 看过按内容认；写到一半的意见都进草稿 | `rules/seen.ts`、`data/drafts.ts`；`crates/tower-git/src/diff.rs`、`crates/tower-core/src/view.rs`；删 `lib/reviewState.ts` | +420 −200 |
| 7.6 【B12】 | 记下退回了什么；返工回来，默认看“你上次退回以来”，写明每条意见改没改 | `crates/tower-core/src/event.rs`（`Steered` 加可选的 `sent_back`）、`review.rs`、`view.rs`；`sendback.rs`（从 `actions.rs` 搬出来）、`prompts.rs`、`edits.rs`、`sheets/review/` | +500 −100 |
| 7.7 【B19】 | 只写回选中的几行 | `edits.rs`、`parts/Diff/`；删 `lib/suggest.ts`、整份文件的编辑框、`write_file` 命令 | +300 −300 |
| 7.8 【B37】 | 看图对比；验收以后的画面；换看其余几段 | `parts/Look.tsx`、`sheets/review/`；删 `components/Look.tsx`、`views/review/Timeline.tsx`、`styles/app/review.css`、`review-panes.css` | +400 −1,720 |

- 7.1 起没有逐处的“接受”（`A`、`⇧A`）了。它是只给自己看的阅读记号，按第几处来记，换了画法就对不上；新的评审只有“看过这组”。`review-keys` 里只讲它的 2 条、`flows` 里的 1 条、`shots` 里的那一张随它删；`review-keys` 另外 2 条、`flows` 另外 1 条去掉按 `A` 的那几步，其余断言不变。`docs/04`、`docs/16` 同时改。
- 7.1 到 7.5 之间，旧的已读标记还在用。7.5 换成按内容认，旧的只读一次：`viewed` 记的是整份文件的哈希，对得上的搬过来；`drafts` 变成一条条 `comment:<编号>`；`accepted` 丢掉。`reviewed` 和 `layout` 照旧。

**出口**：§4.4 的 10 条；§5.6 的第 1、2 条定律；6,000 行的样例在真窗口里过 §5.12。

## 6.12 第 8 阶段 · 合同

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 8.1 【B30】【B17】 | 开始之前看一眼：依赖成环、标准在基线上过不过、有没有没提交的文件。返工换模型能写成“不换”。校验的错误写到格 | `goal_contract.rs`、`project_check.rs`、`run/dependencies.rs`、`crates/tower-core/src/contract.rs`、`crates/tower-git/src/lib.rs`；`views/ContractEditor.tsx` 只改怎么认错误的格 | +520 −110 |
| 8.2 | 合同页：新目标、草稿、修订、保留测试 | `sheets/contract/`、`parts/engines.ts`、`attachments.rs`、`project_check.rs`、`verify/bench/holdout_synth.rs`；删 `views/ContractEditor.tsx`、`components/ContractSkeleton.tsx`、`LookSteps.tsx`、`views/goal/HoldoutDrafts.tsx`、`styles/app/editor.css` 里合同的几段；`lib/lookSteps.ts` 搬进来 | +1,420 −1,570 |

**出口**：§4.5 的 6 条。

## 6.13 第 9 阶段 · 低频的几页

按编号做，只有 9.1 可以提前。9.2 只加接口：快照照旧带着已结束的目标，等 9.3 换页时再拿掉，否则中间这几天 `⌘K` 和旧的运维页会找不到它们。

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 9.1 【B32】 | 学习 | `sheets/learning/`、`rules/memory.ts`、`learning.rs`、`crates/tower-core/src/ops.rs`；删 `views/Learning.tsx` | +510 −430 |
| 9.2 【B15】【B29】【B31】【B38】 | 删除之前先查会失去什么；已归档、已放弃的能一页一页取；定时目标能改；磁盘还剩多少、引擎是什么版本 | `storage.rs`、`desk.rs`、`lib.rs`、`schedule.rs`、`crates/tower-core/src/ops.rs`、`crates/tower-store/src/summaries.rs`、`schedule.rs` | +560 −30 |
| 9.3 【B29】 | 运维：合并队列、定时目标、历史、这台电脑。快照不再带已结束的目标，离开时流里发一条 `Gone`；`⌘K` 改从历史里找；目标页的摘要改从目标细节里拿 | `sheets/operations/`、`sheets/contract/`、`data/route.ts`、`floats/Palette.tsx`、`data/store.ts`；`api.rs`、`inner.rs`、`remote.rs`、`merge_queue.rs`、`summaries.rs`；删 `views/Operations.tsx`、`components/Console.tsx`；`lib/cron.ts` 搬进来 | +700 −660 |
| 9.4 【B16】 | 设置：逐项存 | `sheets/settings/`、`settings_api.rs`、`lib.rs`、`crates/tower-store/src/settings.rs`、`projects.rs`；`floats/Palette.tsx`；删 `views/Settings.tsx`、`SettingsIndex.tsx`、`components/TestCheck.tsx`、`ProvenanceFrame.tsx`、`old.tsx`、`styles/app/editor.css` 里设置的几段 | +800 −1,770 |
| 9.5 | 首次运行与启动失败。监督进程起不来时窗口照开 | `sheets/welcome/`、`data/store.ts`、`apps/desktop/src-tauri/src/lib.rs`、`crates/tower-supervisor/src/lib.rs`；删 `views/Welcome.tsx`、`components/Demo.tsx`、`GitIdentity.tsx`、`styles/app/editor.css` | +520 −690 |

**出口**：§4.6 到 §4.9 的 13 条。

## 6.14 第 10 阶段 · 手机页

| 编号 | 做什么 | 改哪里 | 约 |
|---|---|---|---|
| 10.1 | 令牌与字形改成编译时嵌入同一份源文件（值在 2.2 已经改成一样的，这里只是变量改名）；`remote.html` 拆开（§5.14）。用例现在直接读 `remote.html`，改成读拼好的那一份 | `remote.rs`、`lib.rs`（`pub fn phone_page()`，给 `dump_views` 用）、`crates/tower-supervisor/src/remote/`、`examples/dump_views.rs`、`e2e/phone.spec.ts`、`tools/ui-rules.mjs`、`CONTRIBUTING.md` | +210 −260 |
| 10.2 | 首页与决定卡：选中和送出是两下 | `remote/page.js`、`remote/page.css`；`remote.rs`：流里多发 `settled`，状态里多 `theme` 和最近几分钟处理掉的事 | +540 −450 |
| 10.3 【B20】 | 目标页；你自己暂停的，手机上能继续 | `remote.rs`、`remote/page.js` | +350 −50 |

**出口**：§4.12 的 5 条，有人拿真手机走过一遍：断网、锁屏、桌面先答。

## 6.15 第 11 阶段 · 收尾

| 编号 | 做什么 |
|---|---|
| 11.1 | 删掉 `old` 层和剩下的旧名字。`styles/app/`、`console.css`、`workbenches.css` 这时应该已经空了。写在所有元素上的两条 `!important` 也在这里删，动效改成 §5.10 的写法，查减少动效的用例照旧要过。4.4 留着没删的两个浏览器存储键一起清掉 |
| 11.2 | 收紧上限：全部脚本 153,600；样式 16,384（`tools/bundle-budget.sh` 现在只数 `.js`，要给它加上这一项）；`README.md`、`README.zh-CN.md`、`docs/17` 里的数字一起改 |
| 11.3 | 最低系统改成 15.4，前提是你点过头（ADR 261）。构建目标 `safari16` 一起改成 `safari18.4` |
| 11.4 | README 的截图，发版时拍 |
| 11.5 | 剩下的几章文档归位，删掉 `docs/redesign/`（§6.21）。它一删，计划和目标也没有了，所以最后做 |

**出口**：界面源码不超过 18,000 行，没有 `!important`，`tools/ui-rules.mjs` 不再有例外名单。

## 6.16 第 12 阶段 · Solid 2

§5.2 写的四个条件都成立才开始。到那时十条写法已经让大部分代码在两个版本里写法相同，升级是一个机械的 PR。在那之前不做。

## 6.17 换一页的做法

每次换页按四步提交，每一步单独跑绿：

1. **先把定位收到一处**，还是旧页面。`e2e/pages/<页>.ts` 导出 `criterion(id)`、`openReadings()` 这样的函数；优先按角色和名字找，其次按看得见的字，实在没有才加 `data-` 属性。
2. **把行为从外观里拆出来**，还是旧页面。混在外观用例里的行为写成单独的用例，旧注释里的理由一起带走：当年的设计决定（D01 到 D305）只剩这些注释和标签 `docs-archive-2026-12` 里的 `apps/desktop/DESIGN_REVIEW.md`。
3. **换上新页面，删掉旧页面。** 用例的断言一行不改，只改 `e2e/pages/<页>.ts`。讲外观的重写，只属于旧版式的删掉。
4. **文档、数字、截图。**

按页的用例数，方便估工作量（平时跑的 449 条）：

| 页 | 只打开这一页的 | 断言不用改 | 讲外观，要重写 | 只属于旧版式，删 | 在哪个 PR |
|---|---|---|---|---|---|
| 概览 | 102 | 56 | 14 | 32 | 4.6、4.7 |
| 目标页 | 76 | 47 | 27 | 2 | 6.2 到 6.6 |
| 评审 | 71 | 45 | 5 | 21 | 7.1 到 7.8 |
| 设置 | 29 | 24 | 5 | 0 | 9.4 |
| 手机页 | 27 | 20 | 7 | 0 | 10.2、10.3 |
| 需要你 | 23 | 19 | 4 | 0 | 4.8、5.3 |
| 合同 | 16 | 10 | 5 | 1 | 8.2 |
| 运维 | 12 | 11 | 1 | 0 | 9.3 |
| 学习 | 4 | 4 | 0 | 0 | 9.1 |
| 跨几页、面板、启动 | 89 | 69 | 16 | 4 | 随碰到的那一页 |

“只属于旧版式”的 60 条里，51 条（16 处写法）混着行为；“讲外观”的 84 条里，44 条（31 处写法）也是。所以第 2 步不能省。

### 用例文件跟着哪个 PR 走

| 文件（条数） | 打开 | 在哪些 PR 里改 |
|---|---|---|
| `flows`（111） | 每一页 | 跟着它打开的那一页，和上表相同；浮层那几条在 4.3 |
| `verdict`（92） | 概览、需要你、目标页、运维 | 4.6 到 4.8、5.3、6.2、6.3、9.3 |
| `layout`（47） | 每一页 | 每个换页的 PR；评审页头那 19 条在 7.3 |
| `smoke`（31）、`language`（11）、`select`（7）、`screenreader`（5） | 每一页 | 每个换页的 PR |
| `phone`（27，另有 7 张截图） | 手机页 | 10.1 到 10.3 |
| `sheets`（26） | 浮层，评审的面板 | 4.3、7.4 |
| `contract`（15） | 合同 | 8.2 |
| `honesty`（14） | 概览、目标页、评审 | 4.7、6.2、6.3、7.3、7.4 |
| `settings`（10） | 设置 | 9.4 |
| `resilience`（8） | 概览、目标页、评审、运维、设置 | 4.5、6.5、7.3、9.3、9.4 |
| `startup`（7） | 启动 | 3.7、4.4、4.5、6.6 |
| `review-keys`（6）、`review-texts`（6） | 评审 | 7.1、7.3；直接改的几条在 7.7 |
| `review-scope`（6） | 评审 | 7.3、7.8 |
| `accept`（5）、`review-notes`（2） | 评审的面板 | 7.4 |
| `sandbox-tier`（5） | 目标页、合同、运维、设置 | 6.6、8.2、9.3、9.4 |
| `key-layers`（3） | 浮层与评审 | 4.1、4.3 |
| `type`（3） | 字 | 2.3，之后随页 |
| `perf`（2） | 概览 | 4.7、4.8、5.3，它靠什么判断“画完了”也要换 |
| `shots`（71，平时跳过） | 每一页 | 每个换页的 PR |

有 7 处用例按**源文件名**拦请求，文件搬了它们就空等：`resilience` 的 3 处拦 `views/Learning.tsx`，4.5 起改成 `rest.ts`；`contract` 的 1 处拦 `views/ContractEditor`，在 8.2 改；`startup` 的 2 处看 `views/GoalPage.tsx`（6.6）和 `main.tsx`；`review-keys` 的 1 处拦 `highlight.worker`，7.1 搬文件时名字不变就不用改。

### 旧文件什么时候删

三种情形，删法不同：

1. **搬走的模块**（`lib/` 里大多数）：同一个 PR 里把全部引用改到新地址。搬和改引用单独一次提交，不混别的改动。
2. **被新零件换掉的旧零件**：同一个 PR 里，还没换的旧页面也接上新零件。例如 5.3 之后，旧的目标页画的已经是新的决定卡。
3. **别的旧页面只借用了它一小块、接不上新零件的**：等最后一个借用它的换完再删。

第 3 种一共这些，次序不对就编译不过：

| 旧文件 | 新的在哪个 PR | 还有谁在用 | 在哪个 PR 删 |
|---|---|---|---|
| `lib/linger.ts` | 4.8 | 旧的目标页 | 5.3 |
| `components/Pr.tsx` | 6.3 | 旧的轨迹 | 6.4 |
| `views/goal/GoalBlocks.tsx` | 6.3 | 旧的目标页里的“Agent 称”和历次运行 | 6.6 |
| `components/Honesty.tsx`、`HonestyCore.tsx` | 6.2 | 旧的评审和它的面板；首次运行里的两处换成 `kit/Ticks.tsx` | 7.4 |
| `views/goal/ext.ts` | 6.6 | 旧的评审面板 | 7.4 |
| `views/review/types.ts` | 7.3 | 旧的评审面板 | 7.4 |
| `components/ProvenanceFrame.tsx` | 6.2 | 旧的看图、运维、设置 | 9.4 |
| `components/TestCheck.tsx` | 8.2 | 旧的设置页 | 9.4 |
| `components/GitIdentity.tsx` | 7.4 | 旧的设置页、首次运行 | 9.5 |

还有几个小函数住在要删的页面里，被别的旧页面借用，删那一页时搬到新家：`Demo.tsx` 的 `pickProject`、`openPiLogin` 进命令表（4.5）；`Chrome.tsx` 的 `pickQuiet` 进命令表，旧的设置页也用它（4.9）；`DecisionCard.tsx` 的 `ARM_MS` 进 `parts/Decision/state.ts`（5.3）；`SteerBox.tsx` 收图的三个函数、`ext.ts` 里它们用的类型进 `parts/Attach.tsx`（6.5）；`ContractEditor.tsx` 的 `blankContract` 进 `sheets/contract/`，`Settings.tsx` 的 `engineOptions`、`thinkingOptions` 进 `parts/engines.ts`（8.2）。

### 快满 800 行的文件

`tools/line-limit.sh` 每个源文件最多 800 行（Rust 不算内联的测试）。这几个再加就过线，所以先写好往哪里放：

| 文件 | 现在 | 谁要往里加 | 放到 |
|---|---|---|---|
| `views/Settings.tsx` | 791 | 0.18 | 不加行：同样的框和拆行的函数各合成一个，放 `components/ui.tsx` |
| `views/review/FileDiff.tsx` | 787 | 0.4、0.9、0.17 | 判断放 `lib/keys.ts`、`lib/diffview.ts`，这里只换调用 |
| `views/Review.tsx` | 758 | 0.9、0.13、0.16 | 三个合计不超过 40 行 |
| `crates/tower-core/src/i18n.rs` | 771 | 0.15、0.19、3.7 | 0.15 的句子放 `briefing.rs`；关于一个目标的句子放 `judge/words.rs`；别的就地写 `tr!` |
| `run/events.rs`、`run/mod.rs` | 763、771 | 6.5 | 送达的状态放 `run/say.rs` |
| `verify/mod.rs` | 754 | 6.3 | 进度放 `verify/progress.rs` |
| `crates/tower-core/src/sentinel.rs` | 751 | 6.1 | 发现的结构放 `crates/tower-core/src/finding.rs` |
| `lib.rs` | 719 | 0.7、9.2 | 删除之前的检查放 `storage.rs` |
| `crates/tower-core/src/view.rs` | 714 | 3.4、5.1、6.1 | 3.4 先把目标、事项、评审三类各拆一个文件，`ts-rs` 的产物不变 |
| `actions.rs` | 700 | 0.6、5.1、5.2、7.4、7.6 | 选项放 `judge/options.rs`；退回放 `sendback.rs` |

## 6.18 随旧页面一起消失的缺陷

不在旧界面上修，但换那一页时要逐条确认真的没了：

| 现在 | 哪个 PR 里核对 |
|---|---|
| 后台一刷新，展开的输出自己合上，焦点和滚动位置丢掉；评审的读数面板闪回“加载中” | 3.3 |
| 有些读数只在启动时取一次：手机页中途断开，标题栏不变；合并队列新出冲突，侧栏“运维”那一行不变 | 3.2 |
| 启动时“手机页没有开起来”的提醒，发在窗口开始听之前，谁也看不到；订阅更新失败以后，“重试”救不回来 | 3.2 |
| 同一件事能不能做有好几个答案：菜单禁止修订已验收的合同，`⇧E` 不禁止 | 3.6 |
| 一个目标沉默、另一个在跑，标题栏什么都不说；“已沉默”有 30 秒和 2 分钟两个门槛 | 3.7、4.9 |
| 焦点在勾选框或滑块上时单键全部失灵；轨迹开着时按 `Esc` 直接离开目标页 | 4.1 |
| 数字框清空就变成 1，再打 300 得到 1300 | 4.2 |
| 命令面板和 `⌘P` 里，选中的行会跑到看不见的地方，`↩` 照样执行、打开它 | 4.3、7.3 |
| “大”字号时要横向滚动：概览在窗口宽 1040 上下、1241 到 1361 px，目标页从 1040 到 1400 几乎每个宽度都多出 3 到 8 px | 4.7、6.6 |
| 在概览的快速输入框里按 `⌥↩`，减弱动态效果时写的那句话会丢 | 4.7 |
| 暂停的卡按目标“现在”的状态排版，状态和卡片先后到达时会用错 | 5.3 |
| 往上翻轨迹、要再取一页时，先记的高度在等的这段时间里变了，画面跳一下 | 6.4 |
| 假设旁边写的“你 · 14:05”其实是 Agent 记下它的时间 | 6.6 |
| “存为项目记忆”按一次加一次，还可能盖回旧的测试命令 | 6.4 |
| 离开目标页，没发的话和图片就没了；连按两次可能发两遍 | 6.5 |
| 大文件里 `]` `[` `A` 找不到没画出来的改动块；没有语法色 | 7.1 |
| 点别的行、按 `Esc`、换范围，写了一半的批注、总体意见、文件编辑就没了 | 7.5、7.6、7.7 |
| 改一处，整个评审的已读全部重来；已读读取失败就当没有，下次写入把存着的盖掉。二进制文件没有改动块，内容变了也仍算看过 | 7.5 |
| 保留测试草案每敲一个字丢一次焦点；没补完的草案也能批准 | 8.2 |
| 草稿建好、批准失败，再按一次会多出第二个目标 | 8.2 |
| 在端口那一格写完直接按 `⌘↩`，写的端口没有存进合同：它只在离开这一格时才存 | 8.2 |
| 修订合同后写“下次运行生效”，其实预算和下一次验证立刻按新的算，已有的验证也作废 | 8.2 |
| “返工升级模型：关闭”其实跟着全局设置走；“返工几次后换”没有地方改，合同没有另选模型时总写着 2 | 8.1、8.2 |
| 学习里的“保存”什么都没存；后端一定拒绝的提议，“批准”照样亮着 | 9.1 |
| 运维选“全部项目”时只查第一个项目的冲突；读取失败写“0 B”；移除项目以后，它已归档的目标还留在屏幕上，重开才消失 | 9.3 |
| 设置里一项不合法，别的项也存不进去。移除项目时只说“不会删除你的仓库”，没说它的目标、证据、定时目标都会删掉 | 9.4 |
| 手机上令牌失效显示成连不上；按完“暂停”，目标从手机上消失 | 10.2、10.3 |

## 6.19 风险，和停下来的条件

| 会出什么事 | 怎么早一点知道 | 怎么办 |
|---|---|---|
| 老机器上太慢 | 1.6 在最老的机器上先量，之后每个阶段量一次 | 修；修不好就停下来重谈外壳。量过的只有 M4 和 macOS 27 |
| 脚本装不下 | 每个 PR 跑 `tools/bundle-budget.sh` | 第 0 阶段照 §6.4 选的那条路。之后先删旧的再加新的：第 3 阶段一加一减，大约持平；第 4 阶段最紧的是 4.5 和 4.6，4.7 删掉概览以后就宽了。还不够就停下来请你决定 |
| 目标页那一块装不下：现在 11,522 字节，上限 12,288 | 6.2 起每个 PR 看这一项 | 速览也用的零件（证据、改动、答案）归启动那一块，那里还有 9,700 字节；再不够就停下来请你决定 |
| 判断又散开了 | “能做的真的做成、不能做的以同一句话拒绝”的集成测试（§5.13） | 在 `judge` 里改，不在界面里补 |
| 换页时丢了行为 | §6.3 第 2 条的用例清单对比；§6.18 的核对表 | 补上用例再合 |
| 输入法出错 | 自动化测不出来，每个带输入框的 PR 都要有人用拼音试一次 | 只改 `commands/ime.ts` 一处 |
| 一个 PR 越写越大 | 到估计行数的两倍 | 停下来，先找能不写的，再考虑拆 |
| 删旧文件时编译不过 | 类型检查 | 还有别的旧页面在借用它：照 §6.17 的三种情形办，把它加进那张表 |
| 做到一半停了 | | 停在任何一个 PR 之后，应用都是完整的；停在第 4 阶段之后，旧页面在新桌子上也能用 |

## 6.20 决定记录

九条都是“提议”，落地的那个 PR 里改成“接受”：

| ADR | 说什么 | 什么时候改成接受 |
|---|---|---|
| [253](../adr/253.md) | 一张列表，打开的东西是盖在上面的纸 | 4.9 |
| [254](../adr/254.md) | 按轮到谁分六组，先来的在上 | 4.6 |
| [255](../adr/255.md) | 颜色只给证据和等你的事 | 6.2 |
| [256](../adr/256.md) | 只有六种动作 | 6.4 |
| [257](../adr/257.md) | 评审是一页，关口一直开着 | 7.4 |
| [258](../adr/258.md) | 留在 Solid 1.9 与 Tauri | 1.6 量完 |
| [259](../adr/259.md) | 一条带编号的流，判断写在 Rust | 3.7 |
| [260](../adr/260.md) | 手机页同源、白名单、回答认编号 | 10.3 |
| [261](../adr/261.md) | 最低系统 15.4 | 你点头以后，11.3 |

## 6.21 这组文档怎么收

仓库的规矩是文档只写现在的样子。所以不等到最后一次搬，而是**换一页，搬一节**：

- 换某一页的 PR，把 [`4-pages.md`](4-pages.md) 里那一节搬进 `docs/04`，替换旧的那一节，这里删掉。按键的变化同时改 `docs/16`。**`docs/04` 的旧号一律不挪**：`view.rs`、`review.rs` 的注释指着它的 §4.6.2。去处如下，四个空号给四节新的：

| 这里 | `docs/04` 里 | 在哪个 PR |
|---|---|---|
| §4.10 浮层 | §4.13（空号） | 4.3 |
| §4.1 概览 | §4.4；旧的 §4.9 重入简报并进来 | 4.9 |
| §4.2 决定卡 | §4.8 | 5.3 |
| §4.11 菜单栏与通知 | §4.16（空号） | 5.5 |
| §4.3 目标 | §4.5；轨迹那一段仍是 §4.7，先在 6.4 搬 | 6.6 |
| §4.4 评审 | §4.6 | 7.8 |
| §4.5 合同 | §4.10 | 8.2 |
| §4.6 学习 | §4.11（空号） | 9.1 |
| §4.7 运维 | §4.12（空号） | 9.3 |
| §4.8 设置 | §4.15 | 9.4 |
| §4.9 首次运行 | §4.18 | 9.5 |
| §4.12 手机 | §4.14 | 10.3 |
| [`2-structure.md`](2-structure.md) 整份 | §4.1 到 §4.3；键盘那一节是 §4.17，键的全表仍在 `docs/16` | 4.10 |

- [`3-visual.md`](3-visual.md) 里的颜色和尺寸（§3.2 到 §3.4、§3.6）由 2.2 搬进 `docs/12`，字（§3.5）由 2.3 搬；字形、证据的画法、零件、动各随做它的 PR（4.2、6.2、5.3、4.5）。搬完时 `apps/desktop/DESIGN.md` 只留指向 `docs/12` 的一段。
- §5.4 的“一条流”由 3.1 搬进 `docs/06`，`cell` 和“写”由 3.3 搬，§5.6 由 3.7 搬；其余几节随各自的 PR 搬进 `docs/06` 与 `docs/17`。
- 4.10 搬 [`2-structure.md`](2-structure.md) 时，并入 `docs/19` 里仍然成立的部分，删掉 `docs/19`。
- 规矩变了的几处，随改它的 PR 改：`docs/03` §3.2.1、§3.4.2、§3.4.5（3.6）；`docs/00` §0.4 第 1 问和 `docs/08` §8.3 的次序（4.6）；ADR-020 的状态行加一句“Amended by ADR-255”（6.2）；`docs/08` §8.9 的简报（6.7）；`docs/09` §9.3.3 的 `CONFIRM`（9.1）。
- 11.5 时这个目录只剩调研、计划、目标、证据、原型和图，整个删掉；git 里都还在。
