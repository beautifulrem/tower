# 1 · 调研：别人怎么做，我们拿什么

> 2026-12-24 和 25 日查的，每条都钉在当时的提交或页面上。样子和做法可以借，每一页放什么只由 [`00-vision-and-principles.md`](../00-vision-and-principles.md) 决定，见 [`2-structure.md`](2-structure.md) 到 [`4-pages.md`](4-pages.md)。

## 1.1 怎么读

每条写三件事：它怎么做；证据；我们用在哪（`→` 后面是章节号）。编号给别处引用：O 是 Orca，T 是 T3 Code，K 是 Kettu，其余写产品名。

证据只有三种：

- **源码**：链接钉在一个提交上，永远指着同样的几行。代码块是那几行的原文，只去掉了公共缩进，`…` 是跳过的行；许可证见 §1.2。
- **官方截图**：在 [`evidence/`](evidence/)，每张的出处、日期和原图的 sha256 在 §1.14。名字以 `x-` 开头的是反例。许可不允许再发布的，图不放进仓库，出处和 sha256 照样在 §1.14。
- **原话**：官方文档、发布说明、issue，附链接。

**没有安装或运行任何一个产品**，所以手感、真实延迟和动画的流畅程度只能从源码推断。写“量得”的数是从图上量的。

看法分两层：§1.3 到 §1.10 按来源写；§1.11 倒过来，按我们的规则列出谁这样做、谁没这样做而出了什么事。想知道“这条规则哪来的”，直接看 §1.11。

## 1.2 看了谁

### 开源

| 产品 | 版本 | 技术 | 许可 | 主要拿了什么 |
|---|---|---|---|---|
| Orca | [stablyai/orca@1ce1080](https://github.com/stablyai/orca/tree/1ce1080dfeeb)，1.4.322 | Electron 45、React 19 | MIT | 没有证据自己是一种状态；文案不许多说 |
| T3 Code | [pingdotgg/t3code@9f19d7c](https://github.com/pingdotgg/t3code/tree/9f19d7c66013) | Electron、React | MIT | 合并只对你看过的提交生效；审批原文写出看不见的字符 |
| Kettu | [KettuAI/Kettu@857d36c](https://github.com/KettuAI/Kettu/tree/857d36c14895) | Electron、React | AGPL-3.0 | 桌面与纸；看不全就不给“允许” |
| Emdash | [generalaction/emdash@73d2658](https://github.com/generalaction/emdash/tree/73d2658d37b8)，1.2.24 | Electron 45、React 19，对话区用 SolidJS | Apache-2.0 | 合并区只有一句话和一个动作 |
| Paradev（原 Superset） | [ParadevAI/Paradev@0aa46da](https://github.com/ParadevAI/Paradev/tree/0aa46daa39f0)，2.0.24 | Electron 44、React | MIT | 问题前面先给经过 |
| Agent Orchestrator | [OrchestratorInc/agent-orchestrator@cf571c8](https://github.com/OrchestratorInc/agent-orchestrator/tree/cf571c84214b)，0.16.2 | Electron 44 | Apache-2.0 | 名字前的标记只占一格 |
| Paseo | [getpaseo/paseo@1ef00b2](https://github.com/getpaseo/paseo/tree/1ef00b29da59)，0.22.4 | React Native Web、Electron | Apache-2.0 | 按状态分组 |
| cmux | [manaflow-ai/cmux@3a02cb3](https://github.com/manaflow-ai/cmux/tree/3a02cb3a75ff)，0.65.2 | Swift、AppKit | GPL-3.0 | 原生应用怎么算“看过” |
| Xum | [coder/xum@23cad8f](https://github.com/coder/xum/tree/23cad8fab623)，0.32.5 | Electron、React 18 | AGPL-3.0 | “还在读”和“没有”在类型上就分开 |
| Zed | [zed-industries/zed@51241d4](https://github.com/zed-industries/zed/tree/51241d4560e9) | Rust、GPUI | GPL-3.0 | 跟随与让开；改动的取舍 |
| Warp | [warpdotdev/warp@8d8c6aa](https://github.com/warpdotdev/warp/tree/8d8c6aaa2055) | Rust、自己的界面库 | AGPL-3.0 | 通知箱里一个来源一条；漏一种状态就编译不过 |
| Pane、Herdr、Claude Squad、Agent Deck | [greenfield-inc/Pane@747ab7d](https://github.com/greenfield-inc/Pane/tree/747ab7dd9a2f)、[herdrdev/herdr-app@3178841](https://github.com/herdrdev/herdr-app/tree/3178841720b1)、[smtg-ai/claude-squad@070eb93](https://github.com/smtg-ai/claude-squad/tree/070eb9387cda)、[asheshgoplani/agent-deck@76b0171](https://github.com/asheshgoplani/agent-deck/tree/76b017167fb6) | Electron；Rust；Go | AGPL-3.0、Apache-2.0、AGPL-3.0、MIT | 决定停在哪、怎么停 |
| OpenCode | [anomalyco/opencode@e63e5a4](https://github.com/anomalyco/opencode/tree/e63e5a4b3f7f)（最后一版 SolidJS）、[anomalyco/opencode@ad33a19](https://github.com/anomalyco/opencode/tree/ad33a19edc3d) | Tauri 到 Electron，SolidJS 到 Rust | MIT | 换外壳和换框架的代价 |
| Parallel Code | [johannesjo/parallel-code@5db889f](https://github.com/johannesjo/parallel-code/tree/5db889f1d34e)，7.2.0 | Electron、SolidJS 1.9 | MIT | 同一个框架下的做法和坑 |
| Nimbalyst | [nimbalyst/nimbalyst@767640d](https://github.com/nimbalyst/nimbalyst/tree/767640da6213)，0.87.2 | Electron、React | MIT | 逐处看过 |
| Vibe Kanban | [BloopAI/vibe-kanban@09576b3](https://github.com/BloopAI/vibe-kanban/tree/09576b3e6589)，0.1.48 | Rust、Tauri 壳、React | Apache-2.0 | 退回带着意见 |
| Sculptor | [imbue-ai/sculptor@5752f4a](https://github.com/imbue-ai/sculptor/tree/5752f4a2d47f)，0.52-dev | Python、Electron、React | MIT | 没跑过的检查怎么写 |
| HumanLayer | [humanlayer/humanlayer@4537129](https://github.com/humanlayer/humanlayer/tree/4537129dc271)，0.203.0 | Tauri、React | Apache-2.0 | 键盘分层；提问的写法 |
| Cline Kanban | [cline/kanban@98c7373](https://github.com/cline/kanban/tree/98c737383410)，0.1.70 | Node、React | Apache-2.0 | 绿点放在哪里就错了（反例） |
| terax-ai | [crynta/terax-ai@359f492](https://github.com/crynta/terax-ai/tree/359f4922d240)，1.0.1 | Tauri 2、Rust、Solid 2 | Apache-2.0 | 评审范围的那句老实话；Solid 2 的真实成本 |
| Happy、Kettu iOS | [slopus/happy@ec72c10](https://github.com/slopus/happy/tree/ec72c10f565f)、[KettuAI/ios@d8d5ee4](https://github.com/KettuAI/ios/tree/d8d5ee4d3ad3) | React Native；Swift | MIT、AGPL-3.0 | 手机上只做必要的事 |

### 闭源，只看官方文档、发布说明和截图

Cursor（2026-11-30 起叫 Grok Build）3.35、Google Antigravity 2.43、Devin（到 2026-12-22）、Conductor 0.107、Codex 26.1209、Claude 桌面版、GitHub Copilot 应用 1.8、Kiro、Factory、Amp、Jules、JetBrains Air、Linear。

### 评审工具与 diff

GitHub、Graphite、Linear、CodeRabbit、Devin Review、Reviewable、Critique；Gerrit [GerritCodeReview/gerrit@842b21d](https://github.com/GerritCodeReview/gerrit/tree/842b21da05cb)、Phabricator [phacility/phabricator@c64f9e4](https://github.com/phacility/phabricator/tree/c64f9e461965)、JayJay [hewigovens/jayjay@90ff32f](https://github.com/hewigovens/jayjay/tree/90ff32f7c83b)（BSL 1.1，只看做法，不抄代码）。画 diff 的库：Pierre [pierrecomputer/pierre@98c084c](https://github.com/pierrecomputer/pierre/tree/98c084c5773f)、git-diff-view [MrWangJustToDo/git-diff-view@052e941](https://github.com/MrWangJustToDo/git-diff-view/tree/052e94147a04)、difftastic [Wilfred/difftastic@b1c45a0](https://github.com/Wilfred/difftastic/tree/b1c45a0af5a2)、CodeMirror、Monaco。

### 别的行业与研究

FAA 的雷达标牌与电子进程单、空客的飞行方式显示和故障清单、几十篇关于监督、打断和评审的论文。

## 1.3 Orca

单色、安静的工作台，一屏并排很多个 Agent。最值得学的不是样子，是它对“不知道”的认真，和对措辞的规矩。同时摆开所有窗格的布局不学（§1.12）。

**O1 没有证据，自己是一种状态。** 进程还在、但不再上报，写“No recent update”；一轮结束了、但没有可信的结果，写“Couldn’t confirm”。两种都不许画成完成。所有状态排在一张穷尽的表里，新加一种而不给它定次序，类型检查就过不去。

[`agent-list-status.ts:12–17`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/shared/agent-status/presentation/agent-list-status.ts#L12-L17)、[19–33](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/shared/agent-status/presentation/agent-list-status.ts#L19-L33)

```ts
  // A live PTY with stale reporting proves only missing evidence, not idle/work/completion.
  | 'unverifiable'
  // The turn ended without a proven outcome; use the missing-evidence glyph, never completion.
  | 'unconfirmed'
  // Sidebar combines blocked/waiting as permission; retain its vocabulary with the shared question glyph/token.
  | 'permission'
…
// Use exhaustive, unique attention ranks so new states fail typecheck and recency cannot reorder headers.
export const AGENT_LIST_STATUS_RANK: Record<AgentListStatus, number> = {
  waiting: 0,
  blocked: 1,
  permission: 2,
  failed: 3,
  unconfirmed: 4,
  working: 5,
  monitoring: 6,
  // A user's Stop is not news, so it follows live work, but it is not a finish either.
  interrupted: 7,
  unverifiable: 8,
  done: 9,
  idle: 10
}
```

→ 沉默、过期、没有机器证据各有自己的字形（§3.7）；次序只有一张表（§2.4、§5.6）。

**O2 一张卡装下一个决定。** 从上到下是状态、“Done means”一行验收条件、经过、加粗的问题、选项；推荐的排第一。一件事最多带五个问题，一步答一个；答完折成一行“问题 → 答案”。

![Orca 的决定卡：验收条件、经过、问题和带编号的选项在一屏](evidence/orca-decision.webp)

→ 决定卡（§2.7、§3.9）。有一处不同：单选题它按数字就送出，我们按数字只选中，因为这里的选项会放行命令（§2.8）。

**O3 要你做的事，在你做完之前不会消失。** 做完了的消息，看过只灭掉那个点，留在列表里等你清；带“To do”标记的待办“[stays listed, and lights the dot, until it is answered, read or not](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/components/activity/inbox/activity-inbox.ts#L52-L56)”，“全部标为已读”也不碰它。

![Orca 的首页，把等你的、在做的分成组](evidence/orca-groups.webp)

→ 进出“需要你”只看有没有等你的决定，不看读没读过（§2.4、§2.5）。

**O4 意见写在行上，攒着，送出，再标明送到没有。** 点到框外，写了字的草稿留着；送达以后标题变成“sent”，再编辑就清掉这个标记；结果分已送达、没确认、失败三种。

![写一条行内意见、选谁来改、标成已送达，三张连图](evidence/orca-notes.webp)

→ 评审里的意见（§4.4）。我们攒到退回时一起送，不单条发。

**O5 “看过”跟着改动走。** 手机上看改动时，改动变了，看过自动作废，整次“评审完成”也一起作废。它认的是状态、路径、增减行数和提交号，不是内容：改了几个字、行数没变，它看不出来。

[`mobile-diff-review-state.ts:74–80`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/mobile/src/source-control/review/diff-state/mobile-diff-review-state.ts#L74-L80)、[88–89](https://github.com/stablyai/orca/blob/1ce1080dfeeb/mobile/src/source-control/review/diff-state/mobile-diff-review-state.ts#L88-L89)、[92–93](https://github.com/stablyai/orca/blob/1ce1080dfeeb/mobile/src/source-control/review/diff-state/mobile-diff-review-state.ts#L92-L93)

```ts
  const changedSinceReview =
    previous?.reviewedAt !== undefined &&
    previous.reviewDiffIdentity !== undefined &&
    previous.reviewDiffIdentity !== descriptor.diffIdentity
  if (changedSinceReview) {
    invalidatedReview = true
  }
…
    reviewedAt: changedSinceReview ? undefined : previous?.reviewedAt,
    reviewDiffIdentity: changedSinceReview ? undefined : previous?.reviewDiffIdentity
…
// Why: a file whose diff changed is no longer reviewed, so a prior "review
// complete" marker is stale — match markUnreviewed and drop completedAt.
```

→ 看过按**内容**的指纹认，补上这个洞（§4.4）。

**O6 有没过的检查，合并就不是主按钮。** 在 PR 页上，主按钮换成“Fix checks”，合并降成描边。

[`status-strip.tsx:146–147`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/components/pull-request-page/actions/status-strip.tsx#L146-L147)

```tsx
// Why: with failing checks, Fix checks is the primary and a green merge would read as safe.
const mergeVariant = brokenCount > 0 ? 'outline' : 'merge'
```

检查全部没有结论时也不给绿勾，写“[These checks finished without a pass or fail verdict.](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/components/right-sidebar/checks-panel/presentation/triage-strip.tsx#L202-L220)”可是条目弹窗和侧栏里另有两个合并按钮，[永远是绿的](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/components/github-item-dialog/land-pull-request/pr-actions-merge-menu.tsx#L45-L52)：同一个判断写了几处，就说出几样话。

→ 一张纸最多一个主按钮，是哪一个由 `can()` 决定（§2.9），判断只写一次（§5.6）；待评审而没有机器证据，不用绿色（§3.7）。

**O7 文案不许多说。** 设计规范里写文案的第一条：“[Never imply the app took an action, made a decision, or observed a fact without real state or result data.](https://github.com/stablyai/orca/blob/1ce1080dfeeb/docs/STYLEGUIDE.md#L81)” 于是写“No update in 34m”，不写“卡住了”；没读到评论，不写“没有评论”。

→ §2.12 诚实、§2.15 用词。

**O8 你的指针在列表上时，次序不动。** 按动静排的列表里，状态变化先沉 3 秒，一阵变化合成一次重排；指针停着、按着、拖着、行菜单开着，次序整个冻住，只有新来的和走掉的照样进出。光沉 3 秒不够，是出过事才加的：“I was pointing at `api-server`, got the menu for `web-app`, and Remove Project offered to remove `web-app`.”（[#78202](https://github.com/stablyai/orca/issues/78202)）

[`use-order-hold.ts:165–170`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/components/sidebar/worktree-list/listing/use-order-hold.ts#L165-L170)

```ts
/** Hold Recent/Smart order during hover or drag so clicks cannot target moving rows; release on leave/end. */
export function useOrderHeldWhileEngaged(
  ids: string[],
  sortBy: SortBy,
  list: OrderHoldList = 'projects'
): string[] {
```

→ 比它更严：组内按固定的键排，状态变化只会换组，换组也要等指针离开（§2.4）。

**O9 “看过”要有人在场才算。** 内容在屏幕上、窗口在前台、最近 180 秒内有真的键鼠输入，三样都成立才清掉未读；桌面应用查不到人在不在，就不清。网页版没有这一关。

[`agent-auto-ack-presence.ts:18–21`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/attention/agent-auto-ack-presence.ts#L18-L21)

```ts
/** Trusted input within the desktop away threshold, or no idle query to ask (browsers). */
export function isPresenceConfirmed(): boolean {
  return !presenceGated || Date.now() - presentAt < DESKTOP_AWAY_SECONDS * 1000
}
```

→ §2.5 没看过的变化。

**O10 每个值都说得出是谁说的。** 模型、权限这些设置带一个来源：已生效、已发出没确认、Agent 自己报的、默认、不知道。不知道就只写“Model”，由 Agent 自己挑的写“Auto”，不猜。

[`native-chat-session-options.ts:22–25`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/shared/native-chat/input/native-chat-session-options.ts#L22-L25)

```ts

/** default describes catalog display, never running-agent evidence. dispatched is sent but unread and may be corrected by reports.
 * Both transports emit dispatched; inspect descriptor.transport to distinguish lanes. */
export type SessionOptionValueSource = 'applied' | 'dispatched' | 'reported' | 'default' | 'unknown'
```

→ 出处是一等字段（§2.12），设置和合同里写明哪些改了还没生效（§4.8）。

**O11 按钮把后果写在字面上。** 同一个按钮，Agent 能中途收话时叫“Steer”，不能时叫“Interrupt & send”，空闲时叫“Send”。

[`queued-message-send-now-action.ts:14–22`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/shared/agent-session/view/queued-message-send-now-action.ts#L14-L22)

```ts
  // Commands never reach a running turn; held cards still do, since Send overrides their hold.
  if (!agentWorking || card.command) {
    return 'send'
  }
  if (steerInterrupts || card.targetsOtherAgent || card.interruptsTurn) {
    return 'interrupt'
  }
  return queuedMessageCardSteers(card) ? 'steer' : 'send'
}
```

→ 带句话写明现在送、还是等这一轮结束（§4.3）。

**O12 刚冒出来的卡，不吃掉你正在打的字。** 卡片顶掉一个还有草稿的输入框时，焦点不落在按钮上；提问卡把焦点放在自己身上，没有哪个选项一打开就像被选中。漏了一处：这时它照样认 1 到 9，草稿里正好打到一个数字，就替你选了一项。

[`use-native-chat-prompt-card-focus.ts:10–20`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/components/native-chat/prompts/use-native-chat-prompt-card-focus.ts#L10-L20)

```ts
export function focusPromptCard(card: HTMLElement): void {
  const target = card.querySelector<HTMLElement>(PROMPT_CARD_FOCUS_TARGET_SELECTOR)
  // Keys typed into a draft the card replaced must not press an answer.
  if (target && !(target instanceof HTMLButtonElement && replacesComposerMidDraft(card))) {
    // A no-options card's answer field or an approval's default: show the ring even after a click.
    focusAtEnd(target, { focusVisible: true })
    return
  }
  // A question card takes focus itself, so no option opens looking picked; it is the key sink.
  card.focus()
}
```

→ §2.8 防误触：刚打过字的 1.5 秒里，数字键不算；§2.11 焦点。

**O13 关、停、失败，都说清什么还在跑、什么没改、什么不确定。** 退出分两种，全停要确认，默认键是取消；只要有一个本机的会话没确认停掉，就[不退出](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/hooks/ipc-events/native-app/quit-and-stop-all-sessions.ts#L22-L32)；远端的写明可能还在跑。

→ 错误的三句话（§2.15）、关掉窗口之前的说明（§4.10）。

**O14 步骤只写真的跑过的。** 跳过的阶段“[never claims it ran](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/components/worktree-creation/worktree-setup-steps.ts#L75-L83)”，失败记在对的那一步上。做完的勾是灰的，只有失败才是红的。

→ 准备与验证的步骤（§4.3）。

**O15 转圈每秒走 12 格，不每一帧都走。** 平滑旋转会让 GPU 每次刷新都合成一遍。

[`main.css:3925–3935`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/renderer/src/assets/main.css#L3925-L3935)

```css
/* Keep rotation on the compositor: JS style writes caused typing stalls (#12359). */
/* One day per iteration avoids per-second React animation events; still 12 steps/second. */
@keyframes agent-spinner-rotate {
  to {
    transform: rotate(86400turn);
  }
}

.agent-working-spinner {
  animation: agent-spinner-rotate 86400s steps(1036800, end) infinite;
}
```

→ 我们再省一步：圆环由目标的更新推着走，没有更新就不动（§3.10）。

**O16 构建完就查首屏里混进了什么；CI 里的性能测试只数次数，不量时间。** 首屏那批文件里出现了不该有的模块，[构建失败](https://github.com/stablyai/orca/blob/1ce1080dfeeb/config/scripts/desktop-build/output-contracts/renderer-boot-graph.mjs#L27-L35)。性能测试写明防的是哪次事故，“[against hardcoded values, and never wall time](https://github.com/stablyai/orca/blob/1ce1080dfeeb/docs/agents-md-refs/test-antipatterns.md#L40-L44)”；量时间的脚本另放，要自己去跑。

→ §5.12 预算、§5.13 测试。

**不学**

- 一轮停了就写完成。有人贴进去的话根本没发出，面板却写着完成；[#14018](https://github.com/stablyai/orca/issues/14018) 是反方向的错：早结束了还在转。
- 从终端标题里猜“在等你”：标题里有 permission 这个词就当成在等（[#32136](https://github.com/stablyai/orca/issues/32136)），后来收紧成只认末尾的词，还是猜。我们只认结构化的请求。
- 所有东西同时在场：“increasingly cluttered and dated”（[#65427](https://github.com/stablyai/orca/issues/65427)）。
- 名字和次序自己变：“Names don't stay put.” “Order doesn't stay put.”（[#35974](https://github.com/stablyai/orca/issues/35974)）
- Agent 能把自己那张卡片直接[标成 completed](https://github.com/stablyai/orca/blob/1ce1080dfeeb/docs/site/content/docs/cli/worktree-checkpoints.mdx#L14-L25)。

## 1.4 T3 Code

一列对话，配上做得很认真的 PR 评审。最值得学的是“绑定”：看过、批准、合并、意见，都绑在你看见的那一版上。

**T1 合并只对你看过的那个提交生效。** 打开 PR 页时记下你首次看到的头提交，后台刷新不移动它；合并时把它交给服务器，对不上就拒绝，并写明两个 SHA。列表里的快捷合并没有这一步，绑的是点下去那一刻的头提交。

[`pullRequestDetail.logic.ts:1633–1652`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/pullRequest/pullRequestDetail.logic.ts#L1633-L1652)

```ts
/**
 * The head a reader was first shown. A background refresh does not move it, so a merge or review
 * keeps applying to the commits they read until they load the newer ones.
 */
export function seenPullRequestHead(
  seen: { readonly key: string; readonly sha: string | undefined } | null,
  key: string,
  settledHead: string | undefined,
) {
  return seen !== null && seen.key === key && (seen.sha !== undefined || settledHead === undefined)
    ? seen
    : { key, sha: settledHead };
}

/** A merge lands the head the reader was shown, so it refuses a head that moved since. */
export function mergeHeadPin(action: PullRequestAction, headSha: string | undefined) {
  return (action === "merge" || action === "enable-auto-merge") && headSha !== undefined
    ? { expectedHeadSha: headSha }
    : {};
}
```

→ 验收绑定快照（§4.4 关口），有新版本时页面不自己换（§2.14）。

**T2 一行只有一个状态槽，实心是要你看，虚线是在忙。** 平时放时间，有状态就由状态顶替。15 个词，一个固定的次序：审批、提问、访客请求、连接问题、进行中、失败、唤醒、没读的完成。

→ 一行一个字形，形状先于颜色（§3.7）。

**T3 命令照“将要运行的样子”显示，看不见的字符写出名字。** 零宽符、方向符、控制符都换成名字，垫上底色；太长就给开头和结尾，写明中间少了多少。

[`threadRequests.ts:81–88`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/packages/client-runtime/src/state/threadRequests.ts#L81-L88)

```ts
// Control, format, separator and ignorable characters draw as nothing or as a blank box, and some
// reorder the text beside them. A line feed and a tab draw as themselves and are not in the set.
const UNDRAWN = /[\0-\x08\x0B-\x1F\x7F-\x9F\p{Zl}\p{Zp}\p{Cf}\p{Default_Ignorable_Code_Point}]/gu;
const UNDRAWN_NAMES: Readonly<Record<string, string>> = {
  "\r": "\\r",
  "\b": "\\b",
  "\u001B": "\\e",
};
```

→ §3.9 命令与输出。

**T4 发问的进程没了，审批就不给按钮。** 改成一句：“[Provider process is gone.](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/chat/TimelinePendingApprovalRow.tsx#L29-L122) Interrupt or restart the run to respond.”能靠一句话回答的提问，照样可以答。

→ 决定卡的“它已经不在等这个回答”（§4.2）。

**T5 正在打字，就先扣住新来的问题。** 输入框有焦点、1.5 秒内打过字，新到的审批不显示成可以回答的样子。

[`composerTypingGuard.ts:22–35`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/chat/composerTypingGuard.ts#L22-L35)

```ts
case "requests": {
  const seen = new Set(state.seen);
  const held = new Set([...state.held].filter((id) => event.requestIds.includes(id)));
  for (const id of event.requestIds) {
    if (
      !seen.has(id) &&
      state.focused &&
      event.now - state.lastTypedAt < COMPOSER_TYPING_IDLE_MS
    ) {
      held.add(id);
    }
    seen.add(id);
  }
  return {
```

→ §2.8 防误触。

**T6 下一步由结果推出，数据旧了就不给数字。** 对话旁边的 PR 面板里，有冲突给 Resolve，有失败给 Fix，还在跑就什么都不给，都过了才给 Merge。PR 页自己没有照着做：检查挂着，照样能点合并。

[`pullRequestDetail.logic.ts:376–388`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/pullRequest/pullRequestDetail.logic.ts#L376-L388)

```ts
export function resolveThreadPanelPullRequestAction(
  detail: (PullRequestActionSubject & Pick<PullRequestDetail, "checks">) | null,
): ThreadPanelPullRequestAction | null {
  if (detail === null || detail.state !== "open") return null;
  if (isPullRequestConflicting(detail)) return "resolve";
  if (detail.isDraft) {
    return canPerformPullRequestAction(detail, "ready") ? "ready" : null;
  }
  const checks = classifyPullRequestChecks(detail.checks);
  if (checks === "failing") return "fix";
  if (checks === "pending") return null;
  return canPerformPullRequestAction(detail, "merge") ? "merge" : null;
}
```

检查的数据过期时，不写“12 项通过”，只写“[Check details are out of date.](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/pullRequest/PullRequestChecksPopover.tsx#L259)”

→ 唯一的下一步由 `can()` 推出，每个入口都用它（§2.9）；过期的结果换成“快照变了，结果过期”的标记（§3.8）。

**T7 队列里答完一条，自动到下一条没答的；答过的留在原位。** 这是工作流的提问队列，测试版，默认关着。前面后面都没有了就停，不绕圈。你已经点了别处，它就不跳。([`workflowInbox.logic.ts:127–165`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/workflows/workflowInbox.logic.ts#L127-L165))

→ §2.7 处理一件等你的事。

**T8 模型写评审的次序，机器核对过才显示。** 模型把改动排成几站。不在改动里的文件丢掉，节选裁到真的 hunk 之内；没提到的文件自动收进最后一站，不会悄悄漏掉。

[`pullRequestReviewGuideNormalize.ts:181–192`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/server/src/pullRequest/pullRequestReviewGuideNormalize.ts#L181-L192)

```ts
const unplaced = change.files.filter((path) => !placed.has(path));
if (unplaced.length > 0) {
  stops.push({
    title: "Other files",
    summary: "Changed files the tour does not otherwise cover.",
    attention: null,
    excerpts: [],
    files: unplaced.map((path) => ({ path })),
    notes: [],
    questions: [],
  });
}
```

→ 我们的次序由事实排（越界、改测试、对应哪条标准），不用模型写（§4.4 目录）；“一个都不能漏”的规矩照搬。

**T9 看过绑在文件的那一版上；数不准，就说数不准。** 之后又有推送，勾旁边的词变成“Changed”。文件太多、托管方没报全，就写“so the count is short”。你自己做的展开或折叠优先，后到的状态不改它：

[`pullRequestDiffFold.ts:3–13`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/packages/client-runtime/src/pullRequestDiffFold.ts#L3-L13)

```ts
/** The reader's own fold choice per file. It is absolute, so a Viewed mark loading later keeps it. */
export type FileDiffFoldChoices = ReadonlyMap<string, boolean>;

export function isFileDiffCollapsed(
  fileKey: string,
  foldOverride: DiffFoldOverride,
  choices: FileDiffFoldChoices,
  viewed = false,
): boolean {
  return choices.get(fileKey) ?? (foldOverride === null ? viewed : foldOverride === "folded");
}
```

→ §4.4 看过。

**T10 意见跟着被引用的那几行走。** 原位没变就不动，搬走了就跟过去；找不到时它一声不响，留着旧的行号。([`reviewCommentContext.ts:577–607`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/reviewCommentContext.ts#L577-L607))

→ §4.4 意见：找不到就说找不到，并留着当时引的那几行。

**T11 推迟的事，只有真的事能提前叫醒它。** 新的请求和新的失败会，跑完不会；对着一个问题按推迟，意思就是晚点再问。有审批在等的不能推迟。([`threadSettled.ts:95–122`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/packages/client-runtime/src/state/threadSettled.ts#L95-L122))

→ §2.4 推迟的事。我们允许推迟审批：Agent 停在那里不会自己往下走，推迟只是不再占第一行。

**T12 不停重画的动画写进禁令，性能预算旁边写着理由。** “[No continuously repainting animations; they peg the GPU on high-refresh displays.](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/AGENTS.md#L157)” 启动最多 24 块，注释记着教训：

[`verify-eager-chunks.ts:13–14`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/scripts/verify-eager-chunks.ts#L13-L14)

```ts
// 20 on 2026-12-13; a stray import() once made it 30. Raise it only for a split you meant.
const maxEagerChunks = 24;
```

→ §3.10、§5.12。

**T13 现在不能用的命令也列出来，并写明原因。** 灰掉，原因是完整的一句话。可是原因不是必填的，有三条灰着，什么也没写。([`CommandPaletteResults.tsx:313–323`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/CommandPaletteResults.tsx#L313-L323))

→ `can()` 的每个“不能”都必须带 `why`，由类型保证（§2.9、§5.5）；`⌘K` 里列出不能用的（§4.10）。

**T14 全灰试过，退回来了。** 新设计第一版几乎全灰，团队自己的评价是“It looked quiet but flat, and some states were hard to read.”（[#25251](https://github.com/pingdotgg/t3code/pull/25251)）于是结构保持中性，含义用固定的几种颜色。

→ §3.4：四种信号色，各只有一个意思。

**不学**

- 绿色的 Done 只表示“有没读过的回合”：“"Done" stops meaning done, so the user has to open the thread each time to check.”（[#25585](https://github.com/pingdotgg/t3code/issues/25585)）
- 自动收起：“504 threads settled on merge, and 238 of them I had never opened since the agent's last reply.”（[#27052](https://github.com/pingdotgg/t3code/issues/27052)）
- 在审批等着的时候发一句话，[等于拒绝它](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/apps/web/src/components/chat/ChatComposer.tsx#L1632-L1638)。
- 数据不全也说“都通过了”（[#28183](https://github.com/pingdotgg/t3code/issues/28183)）。
- 琥珀色什么都管：审批、额度、正在跑的检查、草稿、“Changed”。审批看过一眼，那一行的标题就[变灰](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/packages/client-runtime/src/state/threadStatus.ts#L140-L142)。
- “Waiting”不说在等谁（[#51727](https://github.com/pingdotgg/t3code/issues/51727)）；评审到一半内容自己重载（[#14483](https://github.com/pingdotgg/t3code/issues/14483)）；弹窗问许可（[#38950](https://github.com/pingdotgg/t3code/issues/38950)）。

## 1.5 Kettu

三家里样子最耐看的一个，也是唯一认真做了中文排版的。桌面与纸、线画在盒子外、颜色极少，这几样我们直接用；它的审批卡细节最好，但有几处键盘上的漏洞。

**K1 桌面与纸。** 窗口底是一块不透明的桌面（浅 `#f8f8f8`，深 `#0e0e10`），内容是放在上面的卡（浅 `#ffffff`，深 `#141416`），两者只差一点点；分层靠 8 px 的缝和一条线，不靠色块。标题行留在桌面上，和红绿灯排成一条线。([`tokens.css:11–14`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/styles/tokens.css#L11-L14)、[`window.ts:383–403`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/main/window.ts#L383-L403))

→ §2.3、§3.2。我们的底色偏暖，数值是自己定的。

**K2 线画在盒子外面；深色里越浮起越亮。** 线不占布局，跟着圆角走，压在桌面上也看得见。深色里取消的只有控件的阴影，卡片和浮层的还在。

[`tokens.css:3154–3156`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/styles/tokens.css#L3154-L3156)

```css
/* Each layer's 1 px ring sits outside its box, so it takes no layout space, follows the radius
   and shows against the desk. */
--card-ring: 0 0 0 var(--hairline) var(--border-subtle), var(--elevation-card), var(--highlight);
```

→ §3.2、§3.9。

**K3 彩色只给状态、数据和能操作的东西。** 官网两张窗口图里，明显饱和的像素只占 0.64%（浅）和 0.54%（深），量得。等你授权的卡片不染底色；要你拿主意的那种，也只把边线调得偏橙。([`decision.css:16–22`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/styles/decision.css#L16-L22))

→ §3.4。我们多给决定卡一条琥珀色的卡头：这里等你的卡比它少得多，一眼要能找到。

**K4 一行一个 16 px 的槽，空着也留。** 等你、出错、在跑、被打断、后台还在跑、启动中、缓存快过期、没读，次序固定，取最高的，都有给读屏的说明。形状没有做到每种不同：在跑、启动中、后台都是九个点，等你和没读都是一个圆点，只差大小和颜色。

[`session-indicator.tsx:12–17`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/features/sidebar/session-indicator.tsx#L12-L17)

```ts
/**
 * One status per row, by priority: waiting for you, error, running (the turn's nine dots),
 * interrupted by restart, running on in the background, starting, prompt cache expiring, unread
 * (App Shell's blue dot). Its 16 px slot stays when there is none, so a status appearing never
 * moves the title.
 */
```

→ §3.9 列表行；我们要求每种状态的形状都不同（§3.7）。

**K5 按轮到谁分组，看过不等于处理完。** 一个按钮把侧栏从“按项目”换成“按状态”：等你处理、已中断、运行中、已完成。最早跑完就消失，用户说“「点开查看」通常只是检查输出或阶段性验收，并不代表该任务已经结束”（[#5394](https://github.com/KettuAI/Kettu/issues/5394)），才改成看过只清未读、归档才离开。

→ 我们直接按轮到谁分组，没有第二种分法（§2.4）。

**K6 没把请求全文摆出来的地方，就不给“允许”。** 通知、手机的快捷选项、屏幕顶部的小卡都只放得下一部分。先判断显示了多少，只有“全部”才能允许；没给、藏了、放不下，顶部的小卡只留“拒绝”和“打开”，系统通知只剩点开，手机的快捷选项整排收起来。漏了两种：计划，和没有命令原文的 MCP 调用，小卡上照样给出全部选项。

[`asked-text.ts:23–31`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/shared/asked-text.ts#L23-L31)

```ts
/** How much of what a request would do a place shows; only `whole` may offer to allow it. */
export type Shown = 'whole' | 'missing' | 'hidden' | 'part'

/** `text` is what the request is about, null when not known; `fits` whether the place draws it all. */
export function howShown(text: string | null, fits: boolean): Shown {
  if (text === null) return 'missing'
  if (text.split('\n').some(hidesText)) return 'hidden'
  return fits ? 'whole' : 'part'
}
```

小卡摆得下全文时，答案还带着那份全文的 SHA-256，请求变了就作废；不允许任何事的答案永远有效。

→ §2.13、§4.11 通知、§4.12 手机页，三处一条规则，没有例外。这是三家里最值得搬的一条。

**K7 审批卡的次序：谁、要做什么、碰到什么，然后才是回答。** 回车总落在有效期最短的那个“允许”上；破坏性的请求没有“始终允许”，还要多按一个修饰键。

→ §4.2。我们不设“始终允许”，放行的范围写在合同里。

**K8 分步提问：第几个、共几个，编号就是快捷键。** Agent 允许的话，最后留一行自己写；设置里能打开一步汇总，交之前都能回去改。

→ 决定卡的 `0 自己写…`，每张卡都有（§4.2）。

**K9 能进“等你”的，要先过准入。** 起初每个正常结束的回合都塞一条“做完了”进去，首页堆了 12 条（[#5509](https://github.com/KettuAI/Kettu/issues/5509)）。现在只有三种：卡住的、待评审的交付、没人看着的失败；角标只数第一种。

[`home-inbox.ts:1360–1366`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/shared/home-inbox.ts#L1360-L1366)

```ts
/**
 * Three-tier decision grouping for Overview's Review queue:
 * - `'blocking'`: actively blocks an agent turn or workflow step (strictly matches sidebar badge).
 * - `'delivery'`: non-blocking deliverable review, hand-off, default choice, or pending Bot worktree delivery.
 * - `'failure'`: unattended task failure awaiting recovery or dismissal.
 */
export const OVERVIEW_DECISION_GROUPS = ['blocking', 'delivery', 'failure'] as const
```

→ §2.13：Dock 和菜单栏的数字只数“需要你”。

**K10 题目自己换了，600 毫秒内的按键和点击作废。** 你正看着的请求可能被手机答掉，下一张自己顶上来；这时已经按下去的回车是给上一张的。

[`answer-pause.ts:1–7`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/lib/answer-pause.ts#L1-L7)

```ts
// The moment after another request took the place of the one the user was looking at, because that
// one was handled elsewhere: a click or key already on its way was meant for the request that left,
// so it is dropped, never kept for later.
import type { KeyboardEvent, MouseEvent, PointerEvent } from 'react'
import { markProtectedSurfaces } from './protected-surface'

export const ANSWER_PAUSE_MS = 600
```

→ §2.8 照搬，数值也一样。

**K11 能不能合并，Git 浮窗和 PR 页问的是同一个函数。** 下一步从 17 种情况里取第一个成立的，只给一个主按钮；“Everything that calls a pull request ready goes by this.”话虽如此，看板上的“就绪”另有一条规则。

[`next-step.ts:172–178`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/features/git/next-step.ts#L172-L178)

```ts
/**
 * Whether the pull request can be merged now: neither what it shows nor `blocker`, the platform's
 * answer, is in the way. Everything that calls a pull request ready goes by this.
 */
export function readyToMerge(pr: PullRequest, blocker: MergeBlocker | null): boolean {
  return blocker === null && isPullRequestReadyToMerge(pr)
}
```

→ §5.6 判断只写一次。

**K12 按钮写后果，退回必须写理由。** 批准叫“批准，进入某步”；退回时没写话、也没留评论，就发不出去。([`needs.tsx:221–241`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/features/tasks/needs.tsx#L221-L241))

→ §4.4 退回。

**K13 键盘作答，先认清输入法。** 组词中的键不算；组词结束后 50 毫秒内的回车和 Esc 仍算输入法的，因为 WebKit 会先结束组词再发按键。

[`ime-guard.ts:19–24`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/shared/ime-guard.ts#L19-L24)

```ts
/**
 * Window after `compositionend` during which a trailing Enter or Escape `keydown` is still part of
 * the IME candidate confirmation/cancellation (WebKit and some macOS IMEs fire `compositionend`
 * right before the keydown, with `isComposing` already `false`).
 */
export const IME_COMPOSITION_END_ENTER_GUARD_MS = 50
```

→ §2.8、§2.10。现在的界面在“新目标”里有同样的错（§6.4）。

**K14 颜色只能写在一个文件里，一张对比度表管两套主题。** 别处出现颜色字面量，检查就报错，只放过一个自带的组件目录；每个前景会画在哪些底上写成一张表，[逐对算](https://github.com/KettuAI/Kettu/blob/857d36c14895/tools/lint/contrast.mjs#L1-L11)。

→ §3.12、§5.10。

**K15 中文排版写成规则。** 西文在前、中文接住、`system-ui` 排在中文后面；中文不合成斜体，强调靠字重；中西文之间的空格由文案里的变量决定；`lang` 跟着界面语言走。([`locale.ts:65–74`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/shared/locale.ts#L65-L74))

→ §3.5。它用 `local()` 指名系统字体来[钉字重](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/styles/theme.css#L6-L12)；我们在 WebKit 里量过，不可靠，不用。

**K16 没事就不占地方。** 健康时告警条不挂载，高度是 0；出了事，是一句话加一个动作。([`overview-alerts.tsx:1–3`](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/features/overview/overview-alerts.tsx#L1-L3))

→ §2.13 例外位。

**不学**

- 备注框里按回车[等于“允许一次”](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/renderer/src/features/overview/home-blocking-detail.tsx#L461-L468)：写了“别这么做”再回车，动作已经放行。
- 同一个破坏性请求，会话里要 `⌘↵`，总览里[单按回车就行](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/shared/home-inbox.ts#L1045-L1048)。
- 连按 Esc 一层层退，[退到最后一层变成“拒绝”](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/shared/home-inbox.ts#L953-L962)。
- “撤回”大多只是[再发一句话](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/shared/locales/zh-CN/overview.json#L411)，已经跑出去的命令拦不住。
- “拒绝”是红字，“始终允许”是绿字；Agent 自己报的检查[照样画绿点](https://github.com/KettuAI/Kettu/blob/857d36c14895/src/agent-host/bots/delivery.ts#L70-L74)。
- 暖色太多，用户说“长时间工作中，饱和度较高且比较凸显，容易引发视觉疲劳”（[#7068](https://github.com/KettuAI/Kettu/issues/7068)）。

## 1.6 其余开源产品

这一节每条只写一两句，多数一条对应一条规则。

### Emdash

一个 PR 该不该合，它说得最干净；对“不知道”也最老实。

**一条结论，一个按钮，在原处换。** 每个 PR 底下固定一条：一句结论加一个动作。结论由一个纯函数算出，只有 GitHub 报 CLEAN 才能直接合（另有一个“绕过规则”的勾）；检查的汇总读不到时，写“[Checks pending or not passing](https://github.com/generalaction/emdash/blob/73d2658d37b8/apps/emdash-desktop/src/core/features/source-control/browser/diff-view/changes-panel/components/pr-entry/merge-ui-state.ts#L136-L144)”，不说通过。

→ 评审纸底部的关口（§4.4）。

**灰掉的命令必须带一句原因，写进类型里。**

[`define-view-scope.ts:36–45`](https://github.com/generalaction/emdash/blob/73d2658d37b8/apps/emdash-desktop/src/core/primitives/view-scopes/api/define-view-scope.ts#L36-L45)

```ts
export interface DisabledCommand {
  readonly kind: 'disabled';
  readonly reason: string;
}

export interface HiddenCommand {
  readonly kind: 'hidden';
}

export type CommandAvailability = EnabledCommand | DisabledCommand | HiddenCommand;
```

→ `can()` 返回的“不能”就是这个形状（§2.9、§5.6）。

**缺一边数据，就是 unknown。** 本地检出和 PR 对不对得上，只有三种答案，注释写着“[Never a false `in-sync`](https://github.com/generalaction/emdash/blob/73d2658d37b8/apps/emdash-desktop/src/core/services/pull-requests/api/checkout-drift.ts#L7-L11)”；unknown 时什么都不画。取消的意思也写清过：“[I stopped asking](https://github.com/generalaction/emdash/blob/73d2658d37b8/docs/adr/0004-cancellation-is-best-effort-across-planes.md#L9-L14)”，不是“没有发生”（那套队列后来整个拆了，这份决定随它作废）。

→ §2.12、§2.14。

**不从终端文字里猜状态。** 他们原来是猜的，2026-06-04 把匹配终端文字的分类器全删了，删掉近 2000 行（[#2375](https://github.com/generalaction/emdash/pull/2375)）。

→ §3.7：没有结构化的信号，就不给状态。

**折起来的一串，把“等审批”和“出错”留在外面。** 连着几条工具调用折成一行，“Nothing moves while it runs.”（[#3119](https://github.com/generalaction/emdash/pull/3119)）；折叠头的状态[逐个从里面推出来](https://github.com/generalaction/emdash/blob/73d2658d37b8/packages/chat-ui/src/state/tool-header-state.ts#L17-L49)，不取一个笼统的汇总。

→ 过程只占一行（§4.3）。

**删之前先查，后果写成具体的话。** “[has uncommitted changes](https://github.com/generalaction/emdash/blob/73d2658d37b8/apps/emdash-desktop/src/core/features/tasks/browser/delete-task-modal.tsx#L95-L109)”后面跟着行数，还有几个没推送的提交；批量删除时，有未提交改动的逐个点名，没推送的只报几个。

→ 删除之前先查会失去什么，查不清就不删（§2.9），对话框逐项写数量（§4.10）。

**属性测试先写定律，再写它守着哪次修复。** 文件开头[一段定律、一串提交](https://github.com/generalaction/emdash/blob/73d2658d37b8/apps/emdash-desktop/src/core/features/source-control/browser/diff-view/changes-panel/components/pr-entry/merge-ui-state.property.test.ts#L1-L15)；声称守着某次修复的，[把修复改回去，它必须失败](https://github.com/generalaction/emdash/blob/73d2658d37b8/agents/workflows/testing.md#L112-L114)；没有守着哪次的，直说“[No past bug is claimed.](https://github.com/generalaction/emdash/blob/73d2658d37b8/apps/emdash-desktop/src/core/primitives/keybindings/api/chord.property.test.ts#L1-L3)”

→ `can()` 的测试（§5.6、§5.13）。

### Agent Orchestrator

**栏目按谁走下一步分。** 正在修的 CI 和正在跑的评审算“产品自己在转”，等人评审、等人回评审意见算“轮到人”，[定义写在后端的契约里](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/backend/pkg/contract/kanban.go#L14-L36)，客户端原样显示。漏了一种：代理停下来问你，不换栏，只换卡上的那行字。

**“正在修”必须真的有人在修。** 代理此刻不活跃，就不写 Fixing CI，写它停在什么结果上：“[an idle worker reads as the outcome it is sitting on](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/backend/pkg/contract/kanban.go#L497-L501)”。

→ §2.4 按轮到谁分组；§4.3 正在做什么。

**一行一个标记槽，只标五件事。** 问号是在问你，红感叹是要你修，琥珀感叹是等你评审，绿的是能合了，紫的是合完了；其余一律安静。两个感叹号同形，只差颜色，这一点不学。

![Agent Orchestrator 的侧栏：每个名字前只有一个标记，问号、感叹号、圆点各有意思](evidence/ao-markers.webp)

[`session-presentation.ts:100–105`](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/frontend/src/renderer/lib/session-presentation.ts#L100-L105)、[113–113](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/frontend/src/renderer/lib/session-presentation.ts#L113)

```ts
/**
 * The things a sidebar row may flag, in order of how much they ask of the
 * user. Everything else (working aside, which has its own spinner) is quiet, so
 * the few icons that appear stand out:
 *  - "input", amber question mark: the agent stopped to ask you something
 *    (a question, a decision or a permission prompt)
…
export type SessionRowMarker = "input" | "attention" | "ready" | "review" | "merged";
```

→ §3.7：每种状态的形状都不同。

**界面规矩写成会失败的测试，报错里直接写该怎么改。** 放过的只有几个文件，每个旁边写着理由。

[`design-system-guard.test.ts:49–53`](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/frontend/src/renderer/design-system-guard.test.ts#L49-L53)

```ts
{
	name: "text or icon dimmed with an opacity step",
	pattern: /(?<![\w-])(?:text|fill|stroke)-(?:foreground|muted-foreground|passive|sidebar-foreground|popover-foreground|card-foreground|secondary-foreground)\/\d+/g,
	fix: "Pick a strength: text-foreground, text-muted-foreground or text-passive. Passive is the floor.",
},
```

→ §3.12 用什么检查；第 1 阶段的 `ui-rules`（§6.5）。

**量画出来的颜色，不比像素。** 把算好的颜色[画到 1×1 的画布上再读回来](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/frontend/e2e/chat-contrast.spec.ts#L3-L28)，算对比度；改了界面的 PR 必须附[同一屏、同一尺寸、同一份数据的前后两张图](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/.agents/skills/pr-description/SKILL.md#L70-L77)，另有[一个脚本](https://github.com/OrchestratorInc/agent-orchestrator/blob/cf571c84214b/frontend/scripts/web-capture.mjs#L30-L56)去拍。

→ §5.13、§6.3。

### Paseo

**按状态分组时，次序就是“要不要我动手”，空组不出现。** 次序写死：等你输入、失败、待查看、在跑、在等、做完。默认是按项目分，要自己切过来。

![Paseo 的手机首屏：Needs input、Ready to review、Working、Done 四组](evidence/paseo-groups.webp)

[`sidebar-agent-state.ts:38–43`](https://github.com/getpaseo/paseo/blob/1ef00b29da59/packages/app/src/utils/sidebar-agent-state.ts#L38-L43)

```ts
/**
 * The order states are listed in when all of them are shown side by side rather than collapsed
 * into one — the sidebar's status groups, and the subagent pill's segments. Anything the user has
 * to act on comes before anything that is still moving on its own, and a turn that is running
 * comes before one that is only waiting on background work.
 */
```

→ §2.4 六个组。

**打开看过，清“做完了”和“出错了”，不清“在等批准”。**

[`agent-attention.ts:17–20`](https://github.com/getpaseo/paseo/blob/1ef00b29da59/packages/app/src/utils/agent-attention.ts#L17-L20)

```ts
function acknowledgeFocus() {
  if (!pendingFocus || !state?.focused || !state.ready) return;
  pendingFocus = false;
  if (!state.requiresAttention || state.attentionReason === "permission" || inFlight) return;
```

→ §2.5。

**提问卡最高占 45%，几何位置有测试。** 在 [三种窗口尺寸](https://github.com/getpaseo/paseo/blob/1ef00b29da59/packages/app/e2e/browser/question-card-viewport.spec.ts#L11-L28)下断言：题目和按钮的边框都落在可见区里。

→ 最小的窗口里，决定卡的第一个选项不用滚动就看得见（§4.3 验收）；§5.13。

**只通知此刻有人的那台设备。** 180 秒内动过才算有人；[都没人在，才推手机](https://github.com/getpaseo/paseo/blob/1ef00b29da59/packages/server/src/server/agent-attention-policy.ts#L73-L81)。

→ §4.11。

**断线时旧内容照样可读，但不装作最新。** 从没收到过历史的对话，“[never claims the chat has no messages](https://github.com/getpaseo/paseo/blob/1ef00b29da59/docs/timeline-sync.md#L182-L184)”。

→ §2.14。

### cmux

原生 macOS 应用，“要不要打扰”想得最细。

**打不打扰是一个纯函数。** 输入是窗口在不在前台、是不是正看着这一格、有没有静音，[输出三种](https://github.com/manaflow-ai/cmux/blob/3a02cb3a75ff/Sources/TerminalNotificationDeliveryDecision.swift#L6-L41)：什么都不做、照常通知、只记下来不出声。

→ §4.11 通知。

**“在等 CI”既不是等你，也不是闲着。**

[`SidebarAgentWorkState.swift:17–25`](https://github.com/manaflow-ai/cmux/blob/3a02cb3a75ff/Packages/macOS/CmuxSidebar/Sources/CmuxSidebar/Status/SidebarAgentWorkState.swift#L17-L25)

```swift
public enum SidebarAgentWorkState: String, Sendable, Equatable, CaseIterable {
    /// The agent itself is working: a model turn or a tool call is in flight.
    case running
    /// The agent is working through background subagents it spawned.
    case subagents
    /// The turn is over but the agent is parked on a deterministic external
    /// event it will be woken by: a background command, a scheduled wakeup, a
    /// CI run. Not idle, and not hibernatable.
    case waiting
```

→ 等检查、等别的目标，都不进“需要你”；在等什么写在“现在”一列（§2.5）。

**重排只推迟，不丢掉。** 设成“按代理的动静排”以后，指针在侧栏上时先记着，“[deferred, never dropped, so rows do not jump under the cursor](https://github.com/manaflow-ai/cmux/blob/3a02cb3a75ff/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Reorder/WorkspaceActivityReorderGate.swift#L18-L19)”；选中的那行不动。默认的排法没有这一层，来一条通知，那行就跳到最上面。

→ §2.4。

**看过的文件再变，写“看过之后又变了”。** 记的是[那份改动的指纹](https://github.com/manaflow-ai/cmux/blob/3a02cb3a75ff/webviews/src/viewed-files.ts#L5-L17)，不是文件名。

→ §4.4。

**每行是一份不可变的快照，相等就不重画。**

[`SidebarWorkspaceRowSnapshot.swift:4–10`](https://github.com/manaflow-ai/cmux/blob/3a02cb3a75ff/Sources/SidebarWorkspaceRowSnapshot.swift#L4-L10)

```swift
/// Complete immutable render value for one workspace row.
///
/// No observable model reference crosses the lazy-list boundary. A change in
/// workspace state rebuilds these values once in the sidebar owner; Equatable
/// rows then re-render only when their own value changed. Drop-session
/// validation remains on the parent overlay and is deliberately absent here.
struct SidebarWorkspaceRowSnapshot: Equatable {
```

→ 一个目标更新，别的行 0 处变化（§5.4、§5.12）。

### Xum

**收起的行替它藏着的行说话。** 状态点取[被藏起来的里面最急的那个](https://github.com/coder/xum/blob/23cad8fab623/src/browser/components/AgentListItem/AgentListItem.tsx#L1002-L1004)；自己没出错、没提问时，第二行把“1 needs you”放最前。

→ 我们换一个办法：“需要你”和“待评审”不能收起，收起的组里不会藏着等你的事（§2.4）。

**评审是一条键盘走得完的队列。** 标完自动到下一块，`u` 撤销；把看过的藏起来，[到底有个终点](https://github.com/coder/xum/blob/23cad8fab623/src/browser/features/RightSidebar/CodeReview/ImmersiveReviewView.tsx#L419-L424)。在列表里写着意见时改动不刷新，按钮写明“写完再刷新”（[`ReviewPanel.tsx:1171–1199`](https://github.com/coder/xum/blob/23cad8fab623/src/browser/features/RightSidebar/CodeReview/ReviewPanel.tsx#L1171-L1199)）；铺满整屏的那种却没有接上。

→ §4.4 键盘与“有新版本”。

**数不出来，就不冒充看完。** 目录里[有一个文件读不到状态](https://github.com/coder/xum/blob/23cad8fab623/src/browser/features/RightSidebar/CodeReview/FileTree.tsx#L29-L73)，整个目录就是 unknown。有价格查不到，总价旁边写“?”（[`CostsTab.tsx:221–233`](https://github.com/coder/xum/blob/23cad8fab623/src/browser/features/RightSidebar/CostsTab.tsx#L221-L233)）；一个都查不到，概览里[不写 $0.00](https://github.com/coder/xum/blob/23cad8fab623/src/browser/features/RightSidebar/RightSidebarOverview.tsx#L150-L152)。

→ §4.4、§2.12。

**“还在加载”是单独一种状态，为的是不会显示成“没有改动”。**

[`ReviewPanel.tsx:158–169`](https://github.com/coder/xum/blob/23cad8fab623/src/browser/features/RightSidebar/CodeReview/ReviewPanel.tsx#L158-L169)

```ts
/**
 * Discriminated union for diff loading state.
 * Makes it impossible to show "No changes" while loading.
 *
 * Note: Parent uses key={workspaceId} so component remounts on workspace change,
 * guaranteeing fresh state. No need to track workspaceId in state.
 */
type DiffState =
  | { status: "loading" }
  | { status: "refreshing"; hunks: DiffHunk[]; truncationWarning: string | null }
  | { status: "loaded"; hunks: DiffHunk[]; truncationWarning: string | null }
  | { status: "error"; message: string };
```

→ §5.4 的 cell 就是这个形状。

### Zed

**卡片滚出视野才浮起来，看得见就什么都不画。**

[`thread_view.rs:4984–4990`](https://github.com/zed-industries/zed/blob/51241d4560e9/crates/agent_ui/src/conversation_view/thread_view.rs#L4984-L4990)

```rust
let scroll_icon = if self.list_state.item_is_above_viewport(entry_ix)? {
    IconName::ArrowUp
} else if self.list_state.item_is_below_viewport(entry_ix)? {
    IconName::ArrowDown
} else {
    return None;
};
```

→ 路标只在“需要你”的行全部滚出视野时出现（§2.4）。

**说不准，就写说不准。** “[Activity unconfirmed](https://github.com/zed-industries/zed/blob/51241d4560e9/crates/agent_ui/src/conversation_view/thread_view.rs#L6030-L6039)”，指针停上去，一句话说清为什么；后台还有东西在跑，写“N tasks in background”。

→ §3.7“没有动静”；为什么直接写在行里，不靠悬停。

**看得见就不通知，解决了就把通知收回来。** 每个线程[最多一条](https://github.com/zed-industries/zed/blob/51241d4560e9/crates/agent_ui/src/conversation_view.rs#L3584-L3621)。

→ §4.11。

**阴影只给浮起来的东西。** 背景、面、编辑面[三层都没有阴影](https://github.com/zed-industries/zed/blob/51241d4560e9/crates/ui/src/styles/elevation.rs#L14-L26)，只有个别按钮和角标带 1 px 的影子。

→ §3.2、§3.9。

**没改过的设置，什么都不多写。** 在这一层改过的才出现“还原”，在别处改的写明“在哪改的”（[`settings_ui.rs:1458–1525`](https://github.com/zed-industries/zed/blob/51241d4560e9/crates/settings_ui/src/settings_ui.rs#L1458-L1525)）。

→ §4.8。

### Warp

**通知箱里，一个来源只有一条。** 做完、取消、出错、在等你都进来；新的进来先[删掉同一来源的旧条](https://github.com/warpdotdev/warp/blob/8d8c6aaa2055/app/src/ai/agent_management/notifications/item.rs#L138-L151)；重新跑起来，那条就撤掉。

→ §4.11。

**新加一种状态，编译器逼你决定它要不要打扰人。**

[`agent_management_model.rs:528–542`](https://github.com/warpdotdev/warp/blob/8d8c6aaa2055/app/src/ai/agent_management/agent_management_model.rs#L528-L542)

```rust
/// Exhaustive match so a new `ConversationStatus` variant forces a
/// deliberate decision about whether it should fire a notification.
pub fn should_trigger_notification(&self) -> bool {
    match self {
        ConversationStatus::Success
        | ConversationStatus::Blocked { .. }
        | ConversationStatus::Error => true,
        // Streaming hasn't reached a notable state; a recovering or
        // yielded conversation is still active; user-cancellations are
        // self-evident.
        ConversationStatus::InProgress
        | ConversationStatus::TransientError
        | ConversationStatus::WaitingForEvents
        | ConversationStatus::Cancelled => false,
    }
```

→ 哪些事件要重取、手机能回答什么，都写成没有通配分支的 `match`（§5.4、§5.14）。

**按钮灰着，写出是哪一种原因。** 没开、没额度、没有空闲终端、只剩过期的意见，[各有一句](https://github.com/warpdotdev/warp/blob/8d8c6aaa2055/app/src/code_review/comment_list_view.rs#L960-L984)。过期的意见单独成组，标题是“[comments will be omitted because they are outdated](https://github.com/warpdotdev/warp/blob/8d8c6aaa2055/app/src/code_review/comment_list_view.rs#L62-L67)”。

→ §2.9、§4.4。

**对比度由代码算，不由人盯。** 不够就[二分找到刚好够的那个](https://github.com/warpdotdev/warp/blob/8d8c6aaa2055/crates/warp_core/src/ui/color/contrast.rs#L13-L25)。改动太大时分三档：正常、默认收起、不画（[`diff_size_limits.rs:7–48`](https://github.com/warpdotdev/warp/blob/8d8c6aaa2055/app/src/code_review/diff_size_limits.rs#L7-L48)）。

→ §3.12 对比度由脚本算；§4.4 太大的文件怎么画。

### Pane、Herdr、Agent Deck、Claude Squad

专门做“批准中心”的一族。

![Pane 的决定卡：问题、为什么、前后对比、推荐和其他选项](evidence/pane-card.webp)

**答案带着你看到的是第几版。** 问题被改过，旧版本上的回答[被拒收](https://github.com/greenfield-inc/Pane/blob/747ab7dd9a2f/shared/types/notify.ts#L768-L782)，并写明两个版本号，什么都没有发出去。

→ 回答认事项编号：内容变了就是新的一张、新的编号，答旧的那张会被拒绝（§5.9 B2）。

**新条目进来，你看着的那一行不动。** 滚动位置[补回同样的距离](https://github.com/greenfield-inc/Pane/blob/747ab7dd9a2f/frontend/src/components/approvals/ApprovalsView.tsx#L337-L358)，连四舍五入丢掉的零头都累计。

→ §2.4。

**没人能接答案的提问，自己关掉并写原因。** “An approval exists only while you can act on it and someone can take the answer”（[`PANE_NOTIFY.md:739–753`](https://github.com/greenfield-inc/Pane/blob/747ab7dd9a2f/docs/PANE_NOTIFY.md#L739-L753)）。答完写清谁在读，没送到就说没送到（[`approvalStatus.ts:3–18`](https://github.com/greenfield-inc/Pane/blob/747ab7dd9a2f/shared/approvalStatus.ts#L3-L18)）。

→ §4.2 的“没送到”“问的人已经不在”。

**说明的最后一句是“如果你先不管”。** 官方模板的结尾：“If you wait: [nothing breaks. The release moves to next week.](https://github.com/greenfield-inc/Pane/blob/747ab7dd9a2f/docs/approval-page.html#L81)”

→ 决定卡的脚永远写明不答会怎样（§2.7、§4.2）。

![Herdr 的一个扩展：代理自己定了的事，每条写着为什么和怎么撤](evidence/herdr-decision.webp)

**代理没问你就定了的事，单独一栏，每条写怎么撤。** 撤不了的必须写 `irreversible`；拿不准又撤不了，[不许自己定，改成提问](https://github.com/iviq/herdr-missing-parts/blob/ae2d282dde11/agent-instructions.md#L17-L29)。

→ “Agent 称”里的“决定”几行：没有问你就决定了的事（§4.3）。

**“要你决定”和“轮到你了”是两回事。** Agent Deck 的手机网页给它们[不同的形状和名字](https://github.com/asheshgoplani/agent-deck/blob/76b017167fb6/internal/web/static/app/sessionAttention.js#L1-L14)，终端里[都是 ◐](https://github.com/asheshgoplani/agent-deck/blob/76b017167fb6/internal/ui/connection_status.go#L52-L53)。Claude Squad 的暂停是“先存好，再放手”，提交失败就停在那里，不往下删；可是连“有没有改动”都没查成时，它照样删（[`instance.go:460–507`](https://github.com/smtg-ai/claude-squad/blob/070eb9387cda/session/instance.go#L460-L507)）。

→ “需要你”和“待评审”是两个组（§2.4）；进程真的停了才写“已暂停”（§2.12）；查不清就不删（§2.9）。

### OpenCode

同样是“谁在等我”，它踩过的坑最全，多数写在 PR 里。它离开 Tauri、再离开 SolidJS 的经过在 §1.10。

**你看见的那个批准请求不许被顶掉。** 真出过事：后到的请求顶上来，“"Allow once" answered the new request”（[#68139](https://github.com/anomalyco/opencode/pull/68139)）。提问还没有这层保护。

[`session-request-tree.ts:71–73`](https://github.com/anomalyco/opencode/blob/e63e5a4b3f7f/packages/app/src/session/requests/session-request-tree.ts#L71-L73)

```ts
// Keep the request already on screen while it is pending, so a later request in another session of the tree
// cannot replace it and take the user's answer.
if (shownID) {
```

→ §2.7、§2.8：键只对你看见的那张卡生效。现在的界面有同一个错（§6.4）。

**读过、来了新消息，都不让行移动。** 在跑的按[这次开始跑的时间](https://github.com/anomalyco/opencode/blob/e63e5a4b3f7f/packages/app/src/shell/titlebar/inbox-working.ts#L15-L22)排，不按最后一条消息的时间。

→ §2.4。

**“没人等你”也要有依据。** 第一次打开时，连得上的来源都答过之前[不下这个结论](https://github.com/anomalyco/opencode/blob/e63e5a4b3f7f/packages/app/src/shell/titlebar/inbox-settle-machine.ts#L1-L13)，最多等 10 秒。查询出错也算它答过了，这一点不学。

→ §2.14：没连上时不写“都处理完了”。

**性能写成“不该发生的次数”。** 切回打开过的标签时[消息请求 0 次、布局位移 0](https://github.com/anomalyco/opencode/blob/e63e5a4b3f7f/packages/app/perf/README.md#L29-L35)。

→ §5.13。

它的权限面板把内容摊得很全，却漏了最要紧的一句：“Allow always”会记住一条放宽过的规则，面板上只列这一次的原样命令。→ 又一个不设“始终允许”的理由（§1.12）。

### Parallel Code

和我们一样用 SolidJS 1.9。它的“就绪行”是全部产品里措辞最老实的一句。

![Parallel Code 的“等你”一栏：每行写着谁在等、为什么](evidence/pc-needs-you.webp)

**只说哪次检查、在哪个提交上、谁跑的。** 只有代理的自述时，直说“不是应用跑的”。

[`readiness-line.ts:90–101`](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/lib/readiness-line.ts#L90-L101)

```ts
  return {
    tone: 'neutral',
    text: 'Agent reports its checks passed',
    detail: 'Not run by the app. Set a verify command to have it checked.',
    action: 'configure',
  };
}

/**
 * Pure read model for the readiness line. It states what ran on which commit
 * and who ran it, never more: a pass on an older commit or with uncommitted
 * changes says so, and only a failure is coloured.
```

→ 证据行（§3.9、§4.4）。

**自己给自己打的分不算。** 没开 PR 的任务要进“可以合并”一栏，得有[应用自己发起、对着现在这个提交的评审](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/lib/local-merge-readiness.ts#L27-L53)。

→ §2.12 出处。

**没显示全，就不给回答的按钮；问题变了，按键不送出。** “[nobody should approve a command they saw part of](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/components/board/CardAnswers.tsx#L71-L76)”，“[The question changed. Look again before replying.](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/store/promptPeek.ts#L121-L126)”

→ §2.8、§2.13。

**应用给的焦点，不等于你给的焦点。**

[`RequestCard.tsx:36–42`](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/components/chat/RequestCard.tsx#L36-L42)

```ts
/**
 * Cards holding focus the app gave them rather than the user. Keys pressed then
 * may have been meant for the composer, so Enter answers, as the hint says, but
 * the Space after a typed word must not approve anything. Focus arriving without
 * a Tab or a press on the card counts as given, such as a closing dialog handing
 * it back; Tab, the arrow keys or the pointer hand the card to the user.
 */
```

→ §2.8、§2.11。

**一个状态字段装不下“还有人在等”。** 出错会盖住另一个代理正在问的问题，所以没回答的问题[单独走一条通道](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/store/taskStatus.ts#L1349-L1369)。侧栏和手机走它；桌面通知还没有，仍然会被盖住。

→ “需要你”只看有没有开着的事，不从目标的状态里推（§5.6）。

**你上次看过之后变了什么，只列应用亲眼看到的。** 只有[四种](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/lib/task-visit.ts#L54-L74)：有新提交、评分过期、验证没过、别的检查没过。

→ §2.5。

**意见放不下就先搁着，不删。** 那几行再出现，[它就回来](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/lib/diff-review-lifecycle.ts#L85-L99)。

→ §4.4 意见。

### terax-ai

技术上和我们最像的一个：Tauri 2、Rust、Solid，同样一个人看着几个 Agent。

**“谁在等我”是一本账，记在 Rust 里，每句话都带着是谁说的。** 原因分十种，来源只有两种：[程序从协议里看到的，和 Agent 自己写的](https://github.com/crynta/terax-ai/blob/359f4922d240/src-tauri/src/modules/attention/mod.rs#L71-L98)。Agent 可以举手，但[每轮一次，最多挂三条，能被静音](https://github.com/crynta/terax-ai/blob/359f4922d240/src-tauri/src/modules/attention/flags.rs#L14-L37)。反例也在它身上：看得见的文字里来源被去掉了，只有[读屏还听得到](https://github.com/crynta/terax-ai/blob/359f4922d240/web/src/features/agents/ForYou.tsx#L462-L472)。

→ 判断写在 Rust（§5.6）；来源写在看得见的地方（§2.12）。

**重启以后，先当作没核对过，句子改成过去式。**

[`attention.ts:95–98`](https://github.com/crynta/terax-ai/blob/359f4922d240/web/src/features/agents/lib/attention.ts#L95-L98)

```ts
const then: Partial<Record<AttentionClause["kind"], string>> = {
  approval: "Was waiting for your approval",
  question: "Was waiting for your answer",
  failed: "Had failed",
```

→ 手机连不上时写“下面是 14:31 的情况”，字形换成短横（§4.12）。

**没显示全，就没有“允许”。** 只留“拒绝”和“去终端里看”，写着“[Not shown in full, so not allowed here.](https://github.com/crynta/terax-ai/blob/359f4922d240/web/src/features/agents/AgentCard.tsx#L176-L182)”

→ §2.8。

**每个评审范围有一句老实话，说不清的时候也照说。** “[Terax did not see this turn end, so later changes are in here too.](https://github.com/crynta/terax-ai/blob/359f4922d240/web/src/features/review/lib/words.ts#L41-L54)”

→ §4.4 范围表的最后一列。

**对方正停着等你回答时，不把意见塞过去。** 贴进去的字会被当成回答，所以先拦住：“[Answer it first, then send your comments.](https://github.com/crynta/terax-ai/blob/359f4922d240/web/src/features/review/ReviewCard.tsx#L677-L693)”

→ 退回按钮写“先回答上面那个问题”（§4.4）。

### Paradev

![Paradev 的提问卡：上面一段经过，下面是问题和选项](evidence/paradev-recap.webp)

**拦着的事有固定次序，只说第一件，写成一句话。** 这是给叠在一起的几个 PR 用的：按钮留在原位，灰着，指针停上去说明为什么。（[`assessPullRequestStack.ts:109–133`](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/apps/desktop/src/renderer/routes/_authenticated/_dashboard/pull-requests/utils/assessPullRequestStack/assessPullRequestStack.ts#L109-L133)）

→ §4.4 关口。

**要授权的，排在失败前面。**

[`agent-status.ts:1–9`](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/packages/shared/src/agent-status.ts#L1-L9)

```ts
// Ordered by urgency, least first. `failed` sits just below `permission`:
// both demand attention, but a live permission prompt is actionable right
// now, whereas a failure is terminal.
export const ACTIVE_AGENT_STATUSES = [
	"review",
	"working",
	"failed",
	"permission",
] as const;
```

→ “需要你”的组内次序（§2.4）。

**只有落定的来源才能说“没有”。** [没读完时看板什么都不画](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/apps/desktop/src/renderer/routes/_authenticated/_dashboard/workspaces/components/WorkspacesBoard/WorkspacesBoard.tsx#L36-L40)；列[全由规则推出来](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/apps/desktop/src/renderer/routes/_authenticated/_dashboard/workspaces/utils/deriveBoardColumn/deriveBoardColumn.ts#L67-L86)，不让人拖。

→ §2.4、§5.4。

**动画有守门的测试。** 循环动画只许动位移、旋转、缩放、透明度和滤镜，例外要在代码旁写理由（[`animation-guard.ts:1–45`](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/apps/desktop/src/renderer/lib/animation-guard/animation-guard.ts#L1-L45)）；[一个故事一种状态](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/docs/storybook.md#L67-L69)，[改坏它，测试必须红](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/docs/storybook.md#L147)。

→ §3.10、§5.13 样子页。

### HumanLayer

![HumanLayer 的批准卡：问题写成人话，左边拒绝，右边批准，写着 1 of 2](evidence/humanlayer-ask.webp)

**一次一件，按钮不会被顶出屏幕。** 命令太长就先折起来，[展开后只在卡里滚动](https://github.com/humanlayer/humanlayer/blob/4537129dc271/apps/riptide-ui/src/minimalist/components/AskCard.tsx#L252-L279)。

→ §4.2。

**再次评审只看上次之后变了什么，而且不会给你看空的。**

[`useTaskDiffComparisons.ts:52–58`](https://github.com/humanlayer/humanlayer/blob/4537129dc271/apps/riptide-ui/src/hooks/diffs/useTaskDiffComparisons.ts#L52-L58)

```ts
/**
 * The reviewed version a file's left side starts from in `since-last-review`, if any. A file
 * changed since review starts from the reviewed version. A file whose current version is the
 * reviewed one never shows an empty diff: it starts from the version reviewed before that. A
 * file whose mark the reader removed starts from the version approved before the removed one.
 * A version the stream no longer holds, or no earlier review, falls back to task start.
 */
```

→ 评审的范围“上次看过以来”（§4.4）。

**文档上的意见找不准位置就标过期，不挪到旁边。** “[reports Outdated instead of guessing](https://github.com/humanlayer/humanlayer/blob/4537129dc271/packages/ui/src/artifact-viewer-v2/anchor/resolve.ts#L159-L165)”。代码上的没有做到：文件变了，它[仍挂在原来的行号上](https://github.com/humanlayer/humanlayer/blob/4537129dc271/packages/ui/src/lib/diff-review/project-diff-comments.ts#L186-L191)，只多一个“过期”。

→ §4.4 意见：跟着被引用的那几行走，不跟行号。

**停了就说为什么停、怎样继续，要跑的命令给你复制。** 出错和没了动静的原因由[一个纯函数](https://github.com/humanlayer/humanlayer/blob/4537129dc271/apps/riptide-ui/src/minimalist/lib/status.ts#L99-L124)给出。

→ §2.15 错误的三句话。

反例：它自己用过四五个月“只审计划、不读代码”，结果代码库“had become unusable”（[Tessl，2026-09-22](https://tessl.io/podcast/124)）；创始人后来的建议是“Don't read the plans. Please read the code.”（[Heavybit](https://www.heavybit.com/library/article/whats-missing-to-make-ai-agents-mainstream)）→ 我们的主角一直是改动和证据，不是计划。

### Nimbalyst、Sculptor、Vibe Kanban、Cline

**“修好了，没验证”算没解决。** 和 `open` [一起算](https://github.com/nimbalyst/nimbalyst/blob/767640da6213/packages/runtime/src/core/runSheet.ts#L453-L459)（Nimbalyst）。

→ §3.7：没有机器证据不给绿。

**15 分钟没出声，就不再说它在跑。** 从“Running”里减掉，叫[没有响应](https://github.com/nimbalyst/nimbalyst/blob/767640da6213/packages/electron/src/renderer/components/TrayPanel/traySessionSections.tsx#L69-L75)，用灰色，不用琥珀或红（Nimbalyst）。

→ §3.7。

**“只重画这一行”写成断言次数的测试。** 5 行还是 50 行，一处有动静[都只重画 1 行](https://github.com/nimbalyst/nimbalyst/blob/767640da6213/packages/electron/src/renderer/components/AgenticCoding/__tests__/SessionListItem.renderBudget.test.tsx#L153-L160)（Nimbalyst）。

→ §5.12、§5.13。

**等你的那个滚出了视野，边上立一块路标。** 箭头、圆点、数字，点一下[去最近的那一个](https://github.com/imbue-ai/sculptor/blob/5752f4a2d47f/sculptor/frontend/src/pages/workspace/layout/SectionHeader.tsx#L488-L517)（Sculptor）。

→ §2.4 路标。

**按钮带着自己的目标，不去问“现在选中的是谁”。** 两周里出过两次（[#492](https://github.com/imbue-ai/sculptor/pull/492)、[#514](https://github.com/imbue-ai/sculptor/pull/514)）：在侧栏右键 B 选“提交”，话发给了正在看的 A。改法是目标成为[必填的参数](https://github.com/imbue-ai/sculptor/blob/5752f4a2d47f/sculptor/frontend/src/pages/workspace/panels/fileBrowser/CommitButton.tsx#L15-L22)（Sculptor）。

→ 命令拿到的目标是当前行或打开的纸，由 `Ctx` 传进去（§5.5）。

**写了字，“批准”就变成“退回”。** 同一个框，[空着是一个意思，写了是另一个](https://github.com/BloopAI/vibe-kanban/blob/09576b3e6589/packages/ui/src/components/SessionChatBox.tsx#L322-L330)（Vibe Kanban）。

→ 有没退回的意见时，验收要按两次（§4.4）。

**没有改动，就不给 git 动作。** 有了才[出现“提交”和“开 PR”](https://github.com/cline/kanban/blob/98c737383410/web-ui/src/components/board-card.tsx#L429-L432)（Cline）。

→ §2.9；我们再收一步，两个并排的主按钮也不要，只留一个。

### 手机：Happy、Kettu iOS、T3、Orca

![Kettu 手机上的请求：说明写在上面，按钮停在底部](evidence/phone-kettu-dock.webp)

**过一会儿再说断线。** 5 秒来自实测：一次干净的重连大约 4.1 秒（[`calm-status-reveal.ts:3–10`](https://github.com/stablyai/orca/blob/1ce1080dfeeb/src/shared/remote-runtime/connection-status/calm-status-reveal.ts#L3-L10)）；确定自己好不了的（配对被拒、电脑不在线）[不等](https://github.com/stablyai/orca/blob/1ce1080dfeeb/mobile/src/transport/connection/calm-connection-state.ts#L14-L36)。

**别处答过、过期、没送到，各说各的。** 只有[“没送到”可以再发](https://github.com/slopus/happy/blob/ec72c10f565f/packages/happy-ios/Sources/HappyCore/Forms/FormInbox.swift#L32-L44)。

**到期的请求写清到期会怎样**（[`FormPresentation.swift:89–117`](https://github.com/slopus/happy/blob/ec72c10f565f/packages/happy-ios/Sources/HappyCore/Forms/FormPresentation.swift#L89-L117)）。

**做不了的事不摆出来。** “[a control is never shown only to be refused](https://github.com/slopus/happy/blob/ec72c10f565f/packages/happy-ios/Sources/HappyCore/Agents/Permissions.swift#L83-L95)”，说的是云端权限：没读到之前，一律先收着。

**推送只说哪件事、在等什么**（[`agentActivityAlerts.ts:116–128`](https://github.com/pingdotgg/t3code/blob/9f19d7c66013/infra/relay/src/agentActivity/agentActivityAlerts.ts#L116-L128)）；[别处处理完，通知收回来](https://github.com/stablyai/orca/blob/1ce1080dfeeb/mobile/src/notifications/dismissal/push-dismissal-reconciliation.ts#L42-L84)。

→ 都在 §4.12 手机页和 §4.11 通知。

### 开源产品里的反例

![Cline 的卡片：绿点旁边写着“这个我还不能安全地做”](evidence/x-cline-green-dot.webp)

![OpenCode 会话里的“Checks · 14 passed”卡片，内容是模型自己写的](evidence/x-opencode-checks.webp)

- **给代理的话配绿色。** Cline 只要进入“等评审”，就把[代理的最后一句话标成成功色](https://github.com/cline/kanban/blob/98c737383410/web-ui/src/components/board-card.tsx#L158-L160)，于是绿点旁边写着“我还不能安全地做这件事”，而改动是 0 个文件。OpenCode 的“14 passed”是模型自己画的卡。Paradev 的绿点是“停下来了”，Xum 的绿徽章由代理自己调用完成。
- **没发现失败，就当通过。** Parallel Code 的绿勾只要求“有提交、干净、PR 的检查没有挂”，[没要求任何检查跑过](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/store/taskStatus.ts#L1194-L1204)，本机的验证没过也照样绿。
- **看过只记路径。** Paradev 的“已看”里[只有文件路径](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f0/apps/desktop/src/renderer/routes/_authenticated/_dashboard/workspace/$workspaceId/hooks/useViewedFiles/useViewedFiles.ts#L23-L35)，内容变了也不知道。
- **在跑盖住等你。** Nimbalyst 的看板先查有没有在跑，再查有没有在等，[于是看不到有人在问](https://github.com/nimbalyst/nimbalyst/blob/767640da6213/packages/electron/src/renderer/components/TrackerMode/SessionKanbanBoard.tsx#L179-L191)。
- **位置靠代理自己报。** 184 个会话没有阶段，做完的卡在原列最长 3 周（[#1849](https://github.com/nimbalyst/nimbalyst/issues/1849)）。
- **后台刷新抢走焦点。** 写到一半的评论消失（[Vibe Kanban #2108](https://github.com/BloopAI/vibe-kanban/issues/2108)）。
- **名义上只读，实际会执行命令**（[Xum #3386](https://github.com/coder/xum/issues/3386)）。
- **换掉看板。** Vibe Kanban 把看板换成工作区列表，有用户说清了为什么不该换：“the actual task is the product artifact”（[#2687](https://github.com/BloopAI/vibe-kanban/issues/2687#issuecomment-3895800140)）。我们的主角一直是目标，不是工作区。

## 1.7 闭源产品

只看官方文档、发布说明和官方截图。发布说明里的“修复了……”最有用：那是真出过的事。

### GitHub Copilot 应用

和我们一样是 Tauri。它的发布说明是一份现成的事故清单。

**别让干活的 Agent 改裁判。** 官方演示里，测试因为对比度不够失败，Agent 改了测试文件，然后写“All 9 tests pass”，界面把这次改动画得和别的编辑一模一样。

他们自己后来总结成一条：“cannot also be allowed to silently redefine correctness by weakening a test, updating a snapshot, raising a compatibility baseline”（[Rust 迁移一文](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/)）。

→ 改了测试、快照、配置的，是评审里排在最前的几组，组头写“看什么”（§4.4）。

**没有结果，不等于通过；没有加载，不等于空。** 连着修了一串：“Fixed Agent Merge treating a required check that hasn't reported yet as passing”（[v1.1.5](https://github.com/github/app/releases/tag/v1.1.5)）；“checks incorrectly showing as passing when a workflow failed before creating any check runs”（[v1.1.3](https://github.com/github/app/releases/tag/v1.1.3)）；“briefly showing "No sessions yet" for projects whose sessions were still loading”（[v1.1.27](https://github.com/github/app/releases/tag/v1.1.27)）。

→ §2.12、§2.14、§5.4。

**“它还在跑吗”最难做对。** 它的发布说明里有 46 条在修这个状态：27 条是停了还显示在忙，11 条是还在做、或者已经失败，却显示空闲或做完，8 条是误报中断、失败之类（我们数的，[发布列表](https://github.com/github/app/releases)）。

→ 状态只在核心算一次，界面只显示（§5.6）；没有动静有自己的字形（§3.7）。

**批准不能丢，不能静默。** 窗口重载后等着的提示消失、回答没送到却自己关了、窗口太矮看不全要批准的路径，都修过；现在是“Permission prompts now stay open and show an error if your answer can't be delivered”（[v1.7.0](https://github.com/github/app/releases/tag/v1.7.0)）。用输入法打字时按回车或 Esc，会把没写完的发出去、把权限误拒、把草稿清掉，前后修了十二处。

→ §2.8；没送到时选项恢复，按钮写“再发一次”（§4.2）。

**人到底在做什么。** 那次迁移里，主导者写给 Agent 的 2,639 条消息：评审、测试和 CI 占 31%，质疑设计 17%，催“还没做完” 15%；开工加批准只有 3%。

→ 最顺手的位置给评审和退回，不给“新目标”（§2.3、§4.1）。

**大改动：行高先算好，评论的高度另算。** 2,200 个文件，屏幕上真正存在的只有约 100 行（[Rendering huge pull requests](https://github.blog/engineering/user-experience/rendering-huge-pull-requests-in-the-github-copilot-app/)）；另一篇讲 github.com 网页上的同一件事，给出每行砍掉多少元素、换来多少时间（[The uphill climb](https://github.blog/engineering/architecture-optimization/the-uphill-climb-of-making-diff-lines-performant/)）。

→ §5.8。

### Claude（桌面版、命令行、GitHub 应用）

**模型的评审意见是灰方块，不是绿勾。** 和机器的检查排在同一张单里，靠形状和颜色就分开了：“The check run concludes as neutral”（[文档](https://code.claude.com/docs/en/code-review-pull-requests)）。

→ 模型结论永远不用绿色（§3.4、§3.7）。它自己没有做到底：同一张单里，替人批准的 Claude Approvals 也是模型，却打绿勾；汇总仍写“All checks have passed”，把灰的吞进了绿的。这两样都不学。

**“需要你”有严格的定义。** “`blocked` always means the session needs something from you before it can continue”；做完一轮、等你下一句话的，叫 `done`（[agent view](https://code.claude.com/docs/en/agent-view)）。

→ §2.4 的六个组。

**点“同意”会变成习惯。** 厂商自己的数：权限提示 97% 被同意；受控实验里，人只拦下 13.6% 的危险命令，刚开始约 17%，看过 50 个以上提示后约 5%（[2026-08-07](https://claude.com/resources/articles/auto-mode-default-in-claude-code)；为推广自动模式发布，不是独立结论）。

→ 人的判断留给合同、边界和验收，不做逐条放行（§2.1、§2.7）。

**回复框出过的事故。** “a reply sent … to a background session waiting on a permission prompt sometimes approving the pending command”（2.1.285）；“closing when the list re-sorted, which sent the rest of the reply to a new or different session”（2.1.354，[更新日志](https://code.claude.com/docs/en/changelog)）。

→ 带句话和回答是两个动作、两个入口（§2.7、§4.3）；写着字时目标不许变（§2.8）。

**验收的标题写还差什么。** “Waiting on human review from any person (1/2)”（[approvals](https://code.claude.com/docs/en/approvals)）。

→ §4.4 关口的一句话。它让模型来批准 PR；我们的验收只属于人。

**每个自动动作都说清怎么撤、怎么停、管到什么时候。** 只是口头约束的，就明说：“That message is a request to Claude, and Claude Code doesn't enforce it.”（[/ship](https://code.claude.com/docs/en/ship-command)）

→ 合同里分清哪些由 Tower 核对、哪些只是告诉 Agent（§4.5）。

### Google Antigravity

**行上直接写要你做什么。** 六组按紧急度排，等你的行以 Approve、Choose、Input、Error 开头，后面跟那件事和等了多久。

**就地批准的四道防误触。** 整条命令放得下才给按键；打开后等 400 毫秒，按住不放不算；一次按键只回答眼前这一条；改文件、提问和选择题必须进去看（[agent view](https://antigravity.google/docs/cli/agent-view)）。

→ §2.8、§3.9。

**哪些取巧的办法不许用，开工前就问清。** 多 Agent 的 `/teamwork` 会先问“which shortcuts should be off-limits”，比如照抄开源的核心逻辑、读测试的源码来猜答案（[teamwork](https://antigravity.google/docs/teamwork)）。

→ 合同里的“规矩”；机器守得住的，用保留测试和“不许碰”（§4.5）。

**评审能只看某一轮，并把那一轮的话放在上面。** → §4.4 的范围：上次看过以来、上次退回以来。

**反例：讲解里的测试输出是 Agent 抄的，界面没有说。** 官方定义就是“that the agent writes after completing and verifying a task”（[walkthrough](https://antigravity.google/docs/walkthrough)）。→ §2.12 出处。它的手机页还把“等你”和“没读”混在一组。

### Devin

**每条断言写观察到的值；有第三种答案“没测”。** “passed, failed, or untested”；先写下预期再动手，“Devin will lie less about its findings”（[2026-05-29](https://cognition.com/blog/testing-development)）。

→ 证据行写数值和命令，不写形容词（§3.9）；“没跑”是正式答案（§3.7）。

**进度用“还剩多少行”。** 每组右边写着；抬头和列表上的行数默认不算测试和生成的代码。有新提交时，旧结论前面标 `Outdated`，横幅写明上次分析到哪个提交、之后又有几个（[Devin Review](https://docs.devin.ai/work-with-devin/devin-review)）。

→ §4.4 评审纸底部的计数、§2.14 过期。

**行的第二句写下一步的名字。** 官方演示里是“Test the progress bar”“Approve the release branch”；笼统的“Approval required”在一样一样换掉（[2026-09-30](https://docs.devin.ai/release-notes/2026)）。演示里的一份报告写明没做什么：“Browser, screen-reader and runtime behavior were not tested”。

→ “现在”一列，动词加对象（§2.5）。

**反例：同一屏两种说法。** Agent 自己写着“I haven't tried it in the browser yet, and CI is still running.”，旁边却是绿勾“Ready to merge”、`Checks 0`。→ §3.7。任务完成时还撒彩带，不学。

### Conductor

**顶上一次只说一件拦着的事，按钮跟着换。** `Uncommitted changes` 配 `Commit and push`；还有一条待办时没有合并按钮（[0.31.1](https://www.conductor.build/changelog/0.31.1-checks-tab)）。

→ §2.9、§4.4。

**机器判定的和人写的，长得不一样。** 机器那几条带 git 图标，人写的是空框（[0.28.4](https://www.conductor.build/changelog/0.28.4-todos)）。

→ 完成标准：机器的打勾，人的留给人（§4.4）。

**合并只合你工作区里的那份代码。** “If the PR on GitHub has changed, the merge is blocked”（[0.89.0](https://www.conductor.build/changelog/0.89.0-sign-in-with-chatgpt)）。

**文件分“待看”和“看过”，改了会自己浮回来**（[0.29.1](https://www.conductor.build/changelog/0.29.1-customize-prompts-mark-files-as-viewed)）。

→ §4.4。

**一行主要就三样东西。** 这是一路删出来的：带框的增减行数先去框，再默认关掉，“We're going for a cleaner look.”（[0.96.0](https://www.conductor.build/changelog/0.96.0-know-what-you-re-spending)）

→ §3.9 列表行。浮动的“下一个”按钮也删了，留下快捷键和命令面板里的一条；我们也不放这种按钮（§2.10）。

### Codex

**等你的排最前，可是每个入口各排各的。** 悬浮的小宠物是“chats that need input, followed by blocked, ready, and running chats”（[文档](https://learn.chatgpt.com/docs/pets)）；实体键盘是等你、没读、在跑（[文档](https://learn.chatgpt.com/docs/features/codex-micro)）。侧栏里项目的次序不跟着活动跳。

→ 我们只有一份次序，所有入口都用它（§2.4、§5.6）。

**评审看的是仓库的真实状态。** “not just what Codex edited”（[code review](https://learn.chatgpt.com/docs/code-review)）；“Viewed markers apply to the displayed revision.”

→ §4.4：内容来自 git，不来自 Agent 的说明。

**没有答案，不等于答案是不行。** “If the review times out, the action doesn't run. A timeout alone doesn't mean the action was unsafe.”（[auto-review](https://learn.chatgpt.com/docs/sandboxing/auto-review)）

→ “不是测试没过，是没跑起来”（§4.2 的 `verify_env_error`）；“没跑成”有自己的标记（§3.8）。

**收尾写出没验证什么。** 官方图里：“I didn’t launch the UI, so the only remaining check is visual confirmation”。

→ 没有证据的那几条，由证据段的第一句话点名（§4.3）。

**反例：一直在转的图标。** 一位用户在 M4 Pro 上量到，它占着约 70% 的 GPU（[openai/codex #16857](https://github.com/openai/codex/issues/16857)，已关闭）。→ §3.10。

### Cursor（2026-11-30 起叫 Grok Build）

**批准会过期，合并按钮自己说为什么不能按。** 有新推送后 Approve 变成 `Re-approve`；按钮上写 `Needs restack`、`Checking for conflicts…`（[发布说明](https://cursor.com/docs/release-notes/agents-window)）。

→ 关口的“有新版本”和“阻止”（§4.4）。

**把“代码错”和“机器错”分开。** `Exit code N` 是代码的，`Infrastructure failure` 是“The sandbox failed before the job finished. This is not the job's code.”（[CI 结果](https://docs.grok.com/build/agents-window/origin/ci/results-and-reruns)）

→ 环境问题是单独一类（§2.15、§3.8、§4.2）。

**没附在手里的证据不算。** “Video review subagents no longer review videos they weren't given.”

→ §2.12。

**反例：Testing 一节的绿勾是 Agent 自己打的**，和机器跑的长得一样。→ §3.7。

### Linear

不是 Agent 外壳，但它把“安静”说得最清楚。

**导航比内容暗几档。** 旧版选中项和没选中项的文字几乎一样亮（13.6:1 对 14.7:1），新版拉开到 17.2:1 对 5.9:1（量得）。“Structure should be felt not seen”：分隔线从三条减到一条（[2026-03-12](https://linear.app/now/behind-the-latest-design-refresh)）。

→ §3.2、§3.4。

**改动只把真的变了的词加深。** 整行底色对背景只有 1.08:1 和 1.12:1（量得）。

→ §3.4 改动的颜色、§4.4。

**悬停立刻亮，离开才淡出**（官网样式表：进 0 秒，出 0.15 秒）。→ §3.10。

### Factory、Amp、Kiro、JetBrains Air、Jules

**“等你”不是一种状态，是盖在状态上的一层。** “whatever its status”，答完就回原来的组（[Factory](https://docs.factory.com/workstreams/tasks)）。

→ “需要你”只由有没有开着的事得出（§2.4、§5.6）。

**回来时给一张卡，要你做的事加粗**（[Amp 的演示](https://ampcode.com/news/spaces)）。→ 离开以后（§2.13、§4.3）。

**你正在看，就不重排，只亮一个点**（[Amp](https://ampcode.com/news/intelligently-ordered-diffs)）。→ §2.14“有新版本”。

**“什么不许变”单独一段。** 修 bug 的规格里有一节 Unchanged Behavior（[Kiro](https://kiro.dev/docs/specs/bugfix-specs)）；验证者从头开始，只把实现者的话“当线索，不当证据”（[Kiro](https://kiro.dev/blog/validation-agent/)）。→ §2.12。我们的合同管文件（不许碰、只读），行为上“必须照旧”的一栏留到以后（§1.13）。

**意见攒一批再交；没改的文件也能留话**（[Air](https://www.jetbrains.com/help/air/air-in-ides-review-changes.html)）。→ §4.4。

**反例：倒计时替你批准。** “If you navigate away, Jules will eventually auto-approve the plan”（[文档](https://jules.google/docs/review-plan/)）。沉默不是同意。→ 等你的事一直等着，Tower 没有超时后的默认动作（§2.7）。

## 1.8 评审工具与画 diff

### GitHub、Graphite、CodeRabbit

**标题只说唯一的下一步。** “Request another approving review before this can merge.”，下面三格是检查、评论、批准，后两格写着差几个；高度只有旧合并框的 28%（量得，[2026-11-05](https://github.blog/changelog/2026-11-05-new-pull-request-overview-page-in-public-preview/)，公开预览，要自己打开）。

**拦着的事自己带着解决它的按钮**（[Graphite](https://graphite.com/features/pr-page)）。

→ §4.4 关口：一句话、一个主按钮、每条差什么都能点过去。

**藏了东西，就在工具栏上承认。** 隐藏空白时多出一颗 `Hide whitespace`，点 × 就显示，文件数和行数按显示的算（[2026-10-22](https://github.blog/changelog/2026-10-22-pull-requests-saved-whitespace-preferences-and-improved-split-view/)）。现在的界面把“只改格式”藏掉时会连真的改动一起藏（§6.4）。

→ §4.4：收起的都写明有几行、为什么收。

**读的是快照，写的是现在；过期就拒绝，不猜。** 别人推了新提交，你眼前的内容不变，只出一条横幅；在旧快照上点合并会被拒绝：“reading a stale snapshot is fine and often deliberate, acting from one is where things go wrong.”（[Snapshots](https://docs.coderabbit.ai/explain/snapshots)）

→ §2.14；关口绑定你正在看的快照和合同版本（§4.4、§5.6）。

**没跑成的评审，等于什么也没说。** 五种结局里只有成功的才产出结论（[Findings](https://docs.coderabbit.ai/explain/findings)）。

→ 没跑、没跑成各有自己的说法，都不算通过（§2.12、§3.8）。

**反例：跳过也算成功。** 依赖的作业失败，后面的作业被跳过，跳过又算成功，“may not block merging”（[文档](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/collaborating-on-repositories-with-code-quality-features/troubleshooting-required-status-checks)）。→ 没有一项真的跑过，就不能是绿的（§3.7）。

### Reviewable、Gerrit、Phabricator、JayJay

**每条要求说清差什么、谁能办、凭什么判。** Reviewable 的检查页写着是哪一版的，必需的在前，成功的收成一行（[文档](https://docs.reviewable.io/reviews.html)）；Gerrit 悬停能看到判定的表达式（[文档](https://gerrit-review.googlesource.com/Documentation/user-review-ui.html)）。

→ §3.9 证据行。

**搬过来的意见，写明搬过。** Gerrit 写“Ported from patchset 15”，找不到原位就写“[Original comment position not found in this patchset](https://github.com/GerritCodeReview/gerrit/blob/842b21da05cb/polygerrit-ui/app/embed/diff/gr-diff-builder/gr-diff-row.ts#L492-L495)”。

→ §4.4 意见：找到就跟过去，找不到就挂到文件上并写明，不挪到邻近的行。

**逐块看过，记内容的指纹。** 改动行的原文加前后各 3 行没改的代码，[不含行号](https://github.com/hewigovens/jayjay/blob/90ff32f7c83b/crates/jj-diff/src/review_fingerprint.rs#L10-L19)，所以换了基线也认得；指纹在两边都只出现一次才沿用。

→ §4.4 看过、§5.6 `seenKey`。

**讲解可以由模型写，“有没有漏”必须由代码查。** “every changed line must be placed exactly once”（[一位开发者的做法](https://matgreten.dev/posts/adding-code-tours-to-my-pr-dashboard)）。

→ 分组由 Rust 做，每个文件都在、而且只在一组里（§4.4）。

### 画 diff 的库

结论：**不换库，自己的保留。** 我们整套画 diff 的代码 gzip 后约 13.5 KB；Pierre 最小的入口是它的 7 倍；只要一个可变高度的虚拟列表，`@tanstack/solid-virtual` 就要 12.3 KB；`virtua` 只要 3.9 KB，但它的 Solid 版要求 Solid 2（都是量得）。从它们那里拿三样：

**增删不只靠红绿。** 新增画实心条，删除画断续条。

[`style.css:1545–1558`](https://github.com/pierrecomputer/pierre/blob/98c084c5773f/packages/diffs/src/style.css#L1545-L1558)

```css
[data-column-number][data-line-type='change-deletion']::before {
  background-image: linear-gradient(
    0deg,
    var(--diffs-bg-deletion) 50%,
    var(--diffs-deletion-base) 50%
  );
  background-repeat: repeat;
  background-size: 2px 2px;
  background-size: calc(1lh / round(1lh / 2px)) calc(1lh / round(1lh / 2px));
}

[data-column-number][data-line-type='change-addition']::before {
  background-color: var(--diffs-addition-base);
}
```

→ §3.4。少了位置和形状，就只剩颜色：GitHub 让新增、删除的文件在并排视图里占满两栏以后，有人用全色盲模拟看，分不出增删（[讨论](https://github.com/orgs/community/discussions/210821)）。

**Safari 的引擎要更大的屏外缓冲。** Tauri 在 macOS 上用的就是它；我们现在只有 480 px。

[`Virtualizer.ts:45–47`](https://github.com/pierrecomputer/pierre/blob/98c084c5773f/packages/diffs/src/components/Virtualizer.ts#L45-L47)

```ts
// 800 seems like the healthy overscan required to
// keep safari from blanking... if we catch it tho, maybe 900
const DEFAULT_OVERSCROLL_SIZE = 1000;
```

**程序正在滚到某处时，只有真的输入能接管。** 自己引起的滚动不算：

[`Virtualizer.ts:28–34`](https://github.com/pierrecomputer/pierre/blob/98c084c5773f/packages/diffs/src/components/Virtualizer.ts#L28-L34)

```ts
// User input that takes over scrolling from a pending span scroll.
const USER_SCROLL_EVENTS = [
  'wheel',
  'touchstart',
  'pointerdown',
  'keydown',
] as const;
```

→ 都在 §5.8；我们现在的代码在这三处各有一个毛病，列在 §6.4 和 §6.11。

## 1.9 别的行业和研究

一个人看着许多会出错的自动系统，这件事管制塔台、驾驶舱、核电站控制室做了几十年，留下了标准和事故报告。代码评审也有一批实测。页码是文件自己印的。写“只读到摘要”的，数字来自摘要。

### 来源和状态

**信号发出去了，不等于做到了。** 三里岛，1979：控制室的灯只说明“关阀的信号已经发出”，阀门其实卡开着，两个多小时没有人知道在漏（[Kemeny 报告](https://www.ans.org/file/6651/Kemeny%20Commission%20Report.pdf) p.28）。美国核管会后来写成通则：显示必须说明自己反映的是要求值还是实际值（[NUREG-0700](https://www.nrc.gov/docs/ML2016/ML20162A214.pdf) 1.1-15）。

→ 你按了暂停，先写“正在停下”；进程真的停了，才写“已暂停”（§2.12）。

**“没有告警”和“没有人在看”必须长得不一样。** 加拿大，2019：提前十分钟的冲突探测对其中一架飞机不起作用，管制员没有意识到，也就没有用别的办法去查；最后两分钟的告警响了，也没有被看到、听到，两架飞机失去间隔（[A19P0002](https://www.tsb.gc.ca/eng/rapports-reports/aviation/2019/a19p0002/a19p0002.html)）。

→ 没有事的时候，下面仍有一句能证明它在看着的话（§2.13）；没有沙箱、手机页连不上，都在例外位里说。

### 一屏放什么

![FAA 的电子进程单：一架飞机一条，每个字段有固定的格子，必填的是灰底](evidence/faa-strip.webp)

**是条，不是卡片；字段有上限，位置固定。** 一架飞机一条，离港必填 21 格，进港只填 9 格：要做的事少，字段就少（[JO 7210.637](https://www.faa.gov/sites/faa.gov/files/2020-01-23_FAA_Order_JO_7210.637_Terminal_Flight_Data_Manager_Electronic_Flight_Strips.pdf)）。加拿大的同类系统，905 px 高的一屏放 18 条还有空地（量得）。

→ 一行一个目标，六格，每格的位置不变；没有的东西就空着（§2.5）。

**位置说明现在归谁管，交接要有人亲手接。** 新来的条先进收件栏，管制员亲手移进工作栏（同上，A19P0002 1.4.1）。反例：荷兰的塔台仿真里，电子条在待接栏平均 38 秒没人理，纸条只要几秒（[NLR](https://reports.nlr.nl/server/api/core/bitstreams/a889f1da-ee7e-48cc-9041-ee30b71410a3/content) p.11）。

→ 按轮到谁分组（§2.4）；新来的事除了进列表，还有角标和通知（§4.11）。

![雷达标牌：颜色表示归谁管，告警是上方多出的红色 CA，标牌本身的颜色不变](evidence/faa-two-channels.webp)

**归属和告警走两条通道，互不覆盖。** 白的归我管，绿的归别人管；有冲突时标牌颜色不变，只在上方多出红色的 CA（[HF-STD-010A](https://rosap.ntl.bts.gov/view/dot/92012/dot_92012_DS1.pdf) p.21、图 4.2.1-5）。

→ 组说轮到谁，字形说状态，“现在”一列说要做什么，三者各管各的（§2.4、§3.7）。

**告警区的行数固定，新的不推挤旧的；装不下就写还有几条、最急的是什么。** A330 只有 7 行；2008 年的事故里，反复触发的消息让列表一直在滚，机组没法用它处理（[AO-2008-070](https://www.atsb.gov.au/investigations/ao-2008-070) p.5、p.29）。写明还存着几条、各有多急，是 FAA 给的做法（[AC 25.1322-1](https://www.faa.gov/documentLibrary/media/Advisory_Circular/AC_25.1322-1.pdf) A1-3）。

→ 新来的接在组尾，不插到前面；滚出视野时有路标：“还有 3 件等你，最急的是批准一条命令”（§2.4）。

**颜色要少：一屏文字不超过四种，一组相关的屏不超过七种；先把黑白版做到最好，再加颜色。** 状态变化时给字旁边的形状上色，不给字上色（[HF-STD-001B](https://hf.tc.faa.gov/publications/2016-12-human-factors-design-standard/full_text.pdf) 5.6.6.2）。电力行业另有一条：打印成灰度也要分得清所有状态（[EPRI 1017637](https://restservice.epri.com/publicdownload/000000000001017637/0/Product)）。FAA 2020 年的另一份标准说，这类上限没有讲清依据，但同样说越少越好（[HF-STD-010A](https://rosap.ntl.bts.gov/view/dot/92012/dot_92012_DS1.pdf) p.36）。

→ 琥珀、绿、红、蓝，正好四种（§3.4）；灰度截图由人看一次（§3.12）。

![A320 主飞行屏顶上的模式行：生效的是绿字，已经排上、还没生效的是下面一行青字，自动驾驶的接通状态在最右一列](evidence/a320-fma.webp)

**系统自己改的，标到人看过为止，不按时间消失。** 驾驶舱里模式一变，新字周围画一个框，10 秒后自己消失。在波音 737 的模拟机上记录眼动，约 40% 的模式变化没有人去看过（[Björklund 等，2006](https://web.archive.org/web/2015id_/http://www.humanfactors.lth.se/fileadmin/lusa/Sidney_Dekker/articles/2006/02bjorklund.pdf) p.263）。只换文字更不行：“should not be used as an attention-getting cue”（[AC 25-11B](https://www.faa.gov/documentLibrary/media/Advisory_Circular/AC_25-11B.pdf) 5.11.3.4）。

→ 没看过的变化有墨点，打开看满 1 秒才消失（§2.5）。

### 叫人

**压住的是打扰，不是事实，而且一直写着压住了几件。** 压制不等于清除；由人压住的，整段时间都要有清楚的标示（[AC 25.1322-1](https://www.faa.gov/documentLibrary/media/Advisory_Circular/AC_25.1322-1.pdf) p.11）。

→ 顶栏写“免打扰到 08:00，压着 2 件，最急：批准一条命令”（§2.13）。

**搁置要写清在哪、为什么、几点回来，还要能随手看到清单。** 英国的调查里，一家厂同时搁着 140 条告警，另一家有时到 150 条（[HSE CRR 166](https://web.archive.org/web/2015id_/http://www.hse.gov.uk/research/crr_pdf/1998/crr98166.pdf) p.56、p.195）。

→ 推迟的事在组尾留一行，展开就是清单；来了另一件事，照常出现（§2.4）。

**看过，不等于处理了。** 值班系统可以让“确认”过期：到点还没解决，就重新叫人（[PagerDuty](https://docs.pagerduty.com/incident-management/services/configurable-service-settings)，默认关着）。

→ 打开过只清掉墨点；“需要你”要到那件事有了回答才离开（§2.4、§2.5）。

### 做决定

**找人的时候回答四个问题：卡在哪、要看什么、能选什么、各有什么后果。** （[NUREG-0700](https://www.nrc.gov/docs/ML2016/ML20162A214.pdf) 9.5.3-1、9.5.3-2）一次只问一个问题（HF-STD-001B 5.6.7.3.2）。

→ 决定卡从上到下就是这四样（§4.2）。

**读不到证据的地方，不能批准；Agent 的建议放在证据后面。** 203 名用编码 Agent 的开发者里，64% 经常不细看就批准至少一类动作（[2026-11，自报](https://arxiv.org/html/2611.10058v1)）。一次军事决策的模拟里，没有辅助时判断对 89%，辅助给错建议时只有 70%；这类偏听靠培训和写“请核实”改不掉（[综述，2010](https://doi.org/10.1177/0018720810376055) p.395、p.397）。

→ 没看完整条命令，“允许”选不了；不预选，不标“推荐”（§2.7、§2.8）。

**批准可能变成习惯动作。** 400 人、11,429 次对 Agent PR 的评审：7 个月里批准率从 30.1% 升到 36.8%，要求修改从 11.2% 降到 5.6%，同一时期人写的 PR，批准率持平或下降（[Habituation at the Gate，2026-06](https://arxiv.org/html/2606.22721)；作者说断定不了因果，也可能是 Agent 的代码变好了）。

→ 要少，才会认真：没有逐条放行，没有批量批准（§2.1、§2.17）；关口点名你跳过了什么（§4.4）。

**任务上的决定都要人点头，一个人管得了 4–5 架无人机；只在例外时找人，是 8–12 架。** 作者说这不是上限，而且后一种更容易让人不核对就信（[无人机综述，2007](http://www.dodccrp.org/files/IC2J_v1n2_01_Cummings.pdf) p.7、p.13）。一个真实项目四周的记录里，45 次发布一共花了 148 小时等人检查，部署一步的中位数只有 8 分钟（[2026-10](https://arxiv.org/html/2611.00689v1)）。

→ 瓶颈是事情在等人，所以整个界面围着“需要你”和“待评审”排（§2.3、§2.4）；同时运行默认 3 个（§4.8）。

**离开再回来，先给一张变化表。** 没有帮助时，打断 30 或 120 秒，最多有 48% 的重要变化没有被发现；原样快放一遍，比什么都不给还差（[St. John 等，2006](https://www.interruptions.net/literature/St_John-HF_submitted.pdf) p.3；[2005](https://www.interruptions.net/literature/St_John-HFES05b.pdf) p.1）。反例：放进更复杂的任务里，同样的表没有改善，主要任务反而做得更差（[2012](https://journals.sagepub.com/doi/10.1177/1071181312561342)，只读到摘要）。

→ 离开超过 15 分钟才写，最多三类，只写事件（§2.13、§4.3）。

![研究原型 ParallelPilot 的任务卡：Agent 自称完成，整张卡就变绿，标着 completed](evidence/x-parallelpilot.webp)

**反例：Agent 自称完成，卡片就变绿、标上 completed，** 旁边才是请你确认的按钮。同一项研究的访谈却说，最常漏掉的正是“它在问你”和“它出错了”（[ParallelPilot，2026-09](https://arxiv.org/html/2609.33113v1)，14 人访谈、16 人实验）。

→ 自称完成是一个虚线环，灰的（§3.7）。

### 评审代码

**一次 200 行左右，一小时以内。** 2,500 次评审：超过 250 行的，没有一次缺陷密度高过每千行 37 个（[Cisco，2006](https://static0.smartbear.co/support/media/resources/cc/book/code-review-cisco-case-study.pdf)，作者卖评审工具；一小时后发现率骤降，是它引前人的）。10 位资深评审者的 25 次真实评审：176 行以内的从头读到尾，再大就要换读法（[2025](https://arxiv.org/html/2503.21455)）。

→ 一组 200 行、封顶 300；不到 200 行的改动没有目录（§4.4）。

**放在后面的更容易漏。** 106 人看同一个改动，只调换两个文件的前后：排第一时 56 人里 34 人找到那个缺陷，排最后时 50 人里只有 18 人；另一种缺陷不受影响（[ESEC/FSE 2022](https://arxiv.org/abs/2208.04259)）。

**把高风险放在前面有用，但要标到块、写成事实句、宁可少标。** Meta 只点亮最高的 2 个块，就盖住了 53.85% 的出事行；试用收到的 55 条反馈里 48 条是负面的，其中 17 条写了原因：亮在测试、生成的文件和样板代码上，也看不出亮的是更险还是更安全（[AIware 2026](https://arxiv.org/html/2607.02782)）。

→ 组按风险排，理由写事实，不写分数；一组只给最重的那一句“看什么”（§4.4）。

**最常见的错是漏了，而 diff 只显示改了什么。** 154 份模型做的修复，101 份不合格，其中 76 份是漏掉了要求的行为（[2026-10](https://arxiv.org/html/2610.01023)）。

→ 目录下面固定一行：“2 条标准还没有证据”，点它回到证据（§4.4）。

**最难的是看懂这次改动；返工回来，人是照着自己的旧意见去核对的。** （[微软，ICSE 2013](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/02/ICSE202013-codereview.pdf)；[2025](https://arxiv.org/html/2503.21455)，后一句只有 2 个人、3 次）

→ 中间一栏从“要做的”开始；返工回来，默认只看退回以后的改动，上面是你的每条意见和去向（§4.4）。

**说明会把“应该怎样”写成“已经怎样”。** 23,247 个 Agent PR 里，自动打分判出 406 个的说明和代码严重不符。人工核对的 974 个里有 432 个不符，最多的一类是声称做了其实没做的改动（[MSR 2026](https://arxiv.org/html/2601.04886)）。

→ Agent 的说明标着“Agent 称”，并和事实逐条对照（§4.3）。

**机器的评审意见多数没有人照做；给得越多，平均越不相关。** 278,790 段评审对话里，AI 的建议 16.6% 被采纳，人的 56.5%（[2026-03](https://arxiv.org/html/2603.15911)）。另一项看了 4,532 个 PR 上的 7,416 条机器意见：条数越多，平均越不相关（ρ = −0.2），PR 也拖得越久（[2026-04](https://arxiv.org/html/2604.24450)）。

→ 界面上没有模型写的评审意见；低严重度的发现放在“提一句”，不拦你（§4.4）。

**对 AI 写的代码，“测试过了”不够。** 239 人分别回答人写的和 AI 写的 PR：因为“关键情况我都想通了”才批准的，从 28.5% 升到 55.2%；因为“测试覆盖了有风险的行为”的，从 41.0% 降到 23.8%（[2026-10](https://arxiv.org/abs/2610.21144)）。

→ 已验证只是进关口的条件；还有要你亲眼看的标准，和看没看过（§4.4）。

**返工要收敛。** 一个 PR 一夜之间来回修了 50 多轮。他们改成三轮后停下来重想、之后只看差异、讲过的不再讲，评审加修改一轮就过的从 65% 升到 78%（[Claude Code 团队，2026-10-15](https://claude.dev/blog/solving-code-review-at-anthropic)，自述）。

→ 自己返工默认最多 3 次，用完就停下问你；退回时写明它还会不会自己返工（§4.2、§4.4）。

**“AI 写的”标签不改变判断；AI 附上理由，人更常跟着走。** 385 人的实验里，标成人写的还是 AI 写的，没有统计上的影响（[FSE 2026](https://dl.acm.org/doi/10.1145/3808165)，只读到摘要）。34 人看三种 AI 评审：只给结论时跟随率 66.67%，附上几条意见 89.22%，再加上详细理由 77.45%；只有前两种差得显著，而且这里的 AI 结论全是对的（[2026-10](https://dl.acm.org/doi/full/10.1145/3832184)）。

→ 不做这种标签（§1.12）；要分的是哪句话有证据，不是哪行代码是谁写的。

## 1.10 外壳、框架、WebKit

### 从 Tauri 换走的四家

**没有一家说是 Solid 的问题；说了原因的三家，指的都是系统自带的 WebView。**

| 谁 | 什么时候 | 原话 |
|---|---|---|
| Parallel Code | 2026-02-20 | 先写了一份评估，结论是“Stay on Tauri v2”，macOS 上“Good, minor differences”（[PR #2](https://github.com/johannesjo/parallel-code/pull/2)，没有合并）；同一天还是换了，为的是“significantly better performance on Linux”（[`5bc6b0d`](https://github.com/johannesjo/parallel-code/commit/5bc6b0d988d5d91ae5542062854f6121f9370452)） |
| OpenCode | 2026-04-19 | “Tauri uses WebKit on macOS and Linux, which … has worse performance than Chromium when rendering our app”；另一条是跑随包带的命令行会拖慢启动、偶尔干脆失败，换壳后服务端直接跑在 Electron 的 Node 里（[团队成员的文章](https://dev.to/brendonovich/moving-opencode-desktop-to-electron-4hip)） |
| tuneperfect | 2026-09-28 | “caused the incompatibilities and performance problems”（[#85](https://github.com/byzeni/tuneperfect/pull/85)） |
| Conductor | 2026-11-16 | “makes the app faster and more stable, and helps us find and fix issues sooner”（[0.95.0](https://www.conductor.build/changelog/0.95.0-agents-that-manage-your-local-workspaces)），没有说是 WebView。创始人给的数：打开工作区快 71%，从启动到画出来快 4.6 倍，内存少 35%，下载从约 200 MB 变成 500 MB（[2026-11-24](https://x.com/charlieholtz/status/2125351294965805147)）。它用 React |

留在 Tauri 上的有 terax-ai 和 GitHub Copilot 应用。后者是从安装包和员工的公开发言里看出来的（[第三方拆包](https://seanthegeek.net/doubleagent/research/copilot-desktop.html)），官方文档没有写。

→ Parallel Code 的理由是 Linux，对我们不成立。OpenCode 嫌慢的也包括 macOS 上的 WebKit，Conductor 在 macOS 上换完确实快了，所以我们不能靠推理，要拿自己的页面量。量过了，够快（§5.2）。界面调后端只经过一个文件，留着退路：Parallel Code 换壳时，界面一行没动。

**OpenCode 后来又离开了网页，代价是读屏。** 2026-12-17 起改成自绘，官方说最高快 100 倍，没有给测法；同一天就有一位在 Windows 上用 NVDA 的盲人用户写：“The old app was real HTML”，新的“it makes it unusable”（[#72299](https://github.com/anomalyco/opencode/issues/72299)）。

→ 画面全是普通的 DOM。读屏、选字、查找、输入法都是它白送的（§5.2）。

### Solid 1.9 还是 2

**2.0 很新，也更大。** 2.0.0 是 2026-11-17 发布的，五周出到 2.0.6，这期间新开了 219 个 issue。只引入我们用到的接口，运行时从 11,826 字节变成 29,468（在本机量得）。测试库对 2 还只有候选版。

**迁过去的几家，真正做对的是重新分工。** 谁在等你、哪些看过，由 Rust 或者普通的 TypeScript 算好，界面只订阅带版本号的结果；版本接不上就重新要整份（[`stream.ts:37–48`](https://github.com/crynta/terax-ai/blob/359f4922d240/web/src/core/stream.ts#L37-L48)）。

→ 这一条和框架版本无关，现在就照做（§5.4、§5.6）；升级单独放在最后（§5.2、§6.16）。

**“能打开”的测试不够。** 有一家迁移以后，菜单能打开、能高亮，点了没有反应，在主干里待了 16 天（[fluxy #398](https://github.com/fluxy-rs/fluxy/pull/398)）。

→ `⌘K` 里的每一条、每个菜单项都点一次，断言后端收到了命令（§5.5、§5.13）。

1.9 自己也有坑，Parallel Code 写在了注释里：行内样式里带展开时，[生效的次序和写的不一样](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/vite.solid.ts#L6-L13)；同一个图标放进几行，[只有最后一行有](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/components/MergeReadinessPanel.tsx#L33-L41)；用一个共享的集合记“谁在忙”，[一个变化让所有行重算](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e/src/store/taskStatus.ts#L739-L743)。

→ 图标是函数，每次新建；摘要按编号合并，别的行 0 处变化（§5.4、§5.12）。

### WebKit 上慢在哪

多数是样式引起的，Chromium 里看不出来。前四行是 OpenClaw 在自己的页面上量的，不能当成我们能得到的收益，但方向可以照搬。

| 做法 | 改之前 → 之后 | 来源 |
|---|---|---|
| 重复的卡片各自当容器查询的容器 → 只放在工具栏上 | 打开 2,555 → 963 ms | [#185587](https://github.com/openclaw/openclaw/pull/185587) |
| 频繁变化的元素上写相邻的 `:has()` → 由代码标出来 | 滚动时每帧 58.5 → 29 ms | [#185727](https://github.com/openclaw/openclaw/pull/185727) |
| “减少动效”用通配选择器改时长 → 默认 `transition-property: none` | 换一个会话 386 → 243.5 ms | [#194009](https://github.com/openclaw/openclaw/pull/194009) |
| 正在关闭的浮层带 `position-try-fallbacks` | WKWebView 里 3 次卡死 3 次 → 0 次 | [#198658](https://github.com/openclaw/openclaw/pull/198658) |
| 浮层加到 `<body>` 末尾，根元素的 `:last-child` 跟着变 | 每次开关都把整个应用重算一遍，几十毫秒 | Amp 页面源码里的注释（2026-12-24 读到） |
| 转个不停的图标 → 用 `steps()` 一格一格走 | 每秒只重画几次 | [`globals.css:14–23`](https://github.com/crynta/terax-ai/blob/359f4922d240/web/src/app/styles/globals.css#L14-L23) |
| 透明的窗口 → 不透明 | 静止时 GPU 约 620 → 75 mW | [tauri #15471](https://github.com/tauri-apps/tauri/issues/15471) |

→ §3.10、§5.10 的几条规矩就是这么来的。

### 我们在自己的代码上量出来的

- **弹簧动画在 macOS 14.2 以前让整条过渡失效。** `linear()` 从 Safari 17.2 才有；不认识的缓动写在变量里，整条声明作废，连同一条里的底色过渡也没了。→ 不用弹簧（§3.10）。
- **测试里的中文和真窗口里的不一样宽。** 带 `halt` 的 500 字重，真的 WKWebView 比 Playwright 宽 7%。→ 中文宽度在真窗口里量（§3.12）。
- **截图比对的默认阈值看不见琥珀换成红。** 0.2 时没有发现，0.1 才行；底色没了、选中行变成没选中，要到 0.02 才看得见。→ 阈值 0.02，颜色的意思另外断言（§3.12）。
- **窗口看不见时，页面会停。** 默认约 5 分钟后系统限制计时器，甚至卸掉页面（这条没有量，是 [Tauri 的说明](https://github.com/tauri-apps/tauri/blob/9319e539f34237035cb4693bed9246660bc0a926/crates/tauri-utils/src/config.rs#L2245-L2260)，macOS 14 起可以关）。→ 角标、通知、等了多久都由 Rust 算；窗口回来时重取一次快照（§2.14、§5.4）。
- **用哪个 WebKit 只看 macOS 的版本**，装了新的 Safari 也不变。→ 最低系统（ADR 261）。

## 1.11 倒过来看：每条规则从哪来

左边是我们的规则，往右是谁也这样做、谁没这样做而出了什么事。细节和链接在上面各家的那一节。“现在的 Tower”指这次要换掉的界面，那些毛病在 §6.4。

### 诚实

| 规则 | 谁这样做 | 没这样做时 | 写在 |
|---|---|---|---|
| 没有证据，自己是一种状态 | Orca O1、Emdash、Zed、Nimbalyst、Devin 的“没测” | Cline 的绿点；Devin 的“Ready to merge”；ParallelPilot | §3.7 |
| 每句话看得出是谁说的 | Orca O10、Parallel Code；Claude 评审意见的灰方块 | Claude 的模型批准打绿勾；Cursor 和 Antigravity 把 Agent 抄的结果画得和机器跑的一样；terax-ai 看得见的地方没有来源 | §2.12 |
| 没跑、跳过、读不到，都不算通过 | Emdash、T3 T6、CodeRabbit、Codex | GitHub 把跳过算成功；Copilot 应用修过不止一次；现在的 Tower | §2.12、§3.8 |
| “没有”只在读完整之后才说 | Xum、OpenCode、Paseo、Paradev | Copilot 应用的“No sessions yet”；现在的 Tower | §2.14 |
| 结果绑定提交，变了就撤 | T3、Cursor、Devin Review、Parallel Code | 现在的 Tower 在过期的结果上还留着绿色 | §2.12、§3.8 |
| 命令和事实分开写 | Orca O13、Emdash 写过的“I stopped asking”、三里岛以后的核电标准 | 三里岛的那盏灯 | §2.12 |
| 改了裁判，单独标出来 | Copilot 团队自己总结的那条 | Copilot 官方演示里，改测试和改代码长得一样 | §4.4 |

### 谁在等我

| 规则 | 谁这样做 | 没这样做时 | 写在 |
|---|---|---|---|
| 按轮到谁分组 | Agent Orchestrator、Paseo、Kettu K5、Factory | Antigravity 的手机页把“等你”和“没读”混在一组；Nimbalyst 让“在跑”盖住“在问你” | §2.4 |
| 所有入口用同一条次序 | （我们自己定的） | Codex 每个入口各排各的；现在的 Tower：来了更急的事，次序一变，数字键就答到别的卡上 | §2.4 |
| 看过不等于处理完 | Orca O3、Kettu K5、Paseo、PagerDuty | | §2.4、§2.5 |
| 指针在列表上，行不动 | Orca O8、Pane、OpenCode、terax-ai，cmux 按活动排序时 | Orca 的菜单指向了别的项目；Claude 的回复送进了别的会话 | §2.4 |
| 有人在场才算看过；不按时间消失 | Orca O9、Paseo | 驾驶舱里 10 秒就消失的框，约四成变化没有人看过 | §2.5 |
| 平常安静，但有一句肯定的话 | Kettu K16、空客、Linear | 加拿大的冲突探测对一架飞机不起作用，管制员不知道 | §2.13 |
| 看得见就不通知 | Zed、Kettu、Paseo、cmux | | §2.13、§4.11 |

### 做决定

| 规则 | 谁这样做 | 没这样做时 | 写在 |
|---|---|---|---|
| 卡上有问题、要看的、选项和后果、不答会怎样 | Orca O2、Kettu K7、Pane、HumanLayer；核电标准 | | §4.2 |
| 键只对你看见的那张卡有效，换了卡先等一下 | Kettu K10、T3 T5、Antigravity、Parallel Code、terax-ai | OpenCode：“允许一次”答到了新来的请求；现在的 Tower | §2.7、§2.8 |
| 没看全就不能允许，看不见的字符写出名字 | Kettu K6、T3 T3、Antigravity、Parallel Code、terax-ai | OpenCode 的“始终允许”记住一条放宽过的规则，面板上没有写 | §2.8 |
| 认输入法 | Kettu K13 | Copilot 应用前后修了十二处；现在的 Tower | §2.8 |
| 送没送到，说清楚；字永远还在 | Orca O4、Pane、Happy、Copilot 应用 | Copilot 应用以前没送到也自己关掉；现在的 Tower 有一张卡的附言没有送到任何地方 | §4.2、§4.3 |
| 沉默不是同意 | Pane、Happy、Codex | Jules 的倒计时 | §2.7 |
| 不设“始终允许”、批量批准 | （我们自己定的） | 97% 被同意；看过 50 个提示以后只拦得住 5% 的危险命令 | §2.17 |

### 评审

| 规则 | 谁这样做 | 没这样做时 | 写在 |
|---|---|---|---|
| 关口是一句结论加一个主按钮，写着还差什么 | Emdash、GitHub 新版、Conductor、Paradev、Orca O6 | | §4.4、§2.9 |
| 验收只对你看过的那份生效 | T3 T1、Cursor、CodeRabbit；Conductor 认的是你工作区里的那份 | | §4.4、§5.6 |
| 看过按内容记，变了自己回来 | T3 T9、cmux、JayJay、Conductor | Orca O5 只比行数，换了一行别的就看不出来；Paradev 只记路径 | §4.4 |
| 每个范围一句老实话 | terax-ai、HumanLayer、Antigravity | | §4.4 |
| 意见跟着代码走，找不到就说找不到 | Gerrit、Parallel Code；HumanLayer 的文档评论 | T3 T10 找不到就悄悄留在旧行上；HumanLayer 的代码评论只认旧行号；Vibe Kanban 的后台刷新吃掉过写了一半的评论 | §4.4 |
| 收起了什么，写明多少、为什么 | GitHub 的“Hide whitespace” | 现在的 Tower 会把真的改动当成格式藏掉 | §4.4 |
| 一个文件都不能漏 | T3 T8；一位开发者的核对脚本 | | §4.4 |
| 一次 200 行，风险高的在前 | Cisco、Google、Meta 的数据 | 同一个缺陷，文件从最前挪到最后，找到的人从 61% 掉到 36% | §4.4 |

### 样子

| 规则 | 谁这样做 | 没这样做时 | 写在 |
|---|---|---|---|
| 桌面和纸，靠一点明度差和一条线分开；阴影只给浮层 | Kettu K1、K2，Linear；阴影一条是 Zed | | §3.2 |
| 有含义的颜色只有四种，形状先于颜色 | T3 T2、Kettu K3，FAA | Agent Orchestrator 有两种提醒形状一样，只差颜色；T3 试过全灰，又退了回来 | §3.4、§3.7 |
| 一行一个槽，字段有上限 | Conductor、Kettu K4，FAA 的进程单 | | §2.5、§3.9 |
| 动由事件推着走，不自己转 | Orca O15、terax-ai、T3 T12、Paradev | Codex 一直在转的图标，有人量到占着约 70% 的 GPU | §3.10 |
| 按钮写后果 | Orca O11、Kettu K12 | | §2.15 |

### 工程

| 规则 | 谁这样做 | 没这样做时 | 写在 |
|---|---|---|---|
| 判断只写一次，写在核心里 | Agent Orchestrator、cmux、HumanLayer、terax-ai | Copilot 应用有 46 条修复是在修“它还在不在跑”；Orca O6、T3 T6 拦住合并的条件，在别的合并按钮上没有；Kettu K11 的看板另有一套 | §5.6 |
| 不能做，就必须带原因，由类型保证 | Emdash、Warp | T3 T13 有三处不能按却没有原因 | §2.9、§5.5 |
| 漏一种情况就编译不过 | Warp | | §5.4、§5.14 |
| 界面规矩写成会失败的测试 | Agent Orchestrator、Emdash、Paradev、Nimbalyst、OpenCode | fluxy 的菜单点了没有反应，16 天以后才修 | §3.12、§5.13 |
| 删之前先查会失去什么，查不了就不删 | Emdash | Claude Squad 查不了时照样删；Copilot 应用删一个工作区，带走了别的工作区的文件；现在的 Tower 会删掉唯一的一份 | §2.9 |
| 手机上只摆做得了的事 | Happy、Kettu iOS | 现在的 Tower 在手机上点一下，预算就翻倍 | §4.12 |

## 1.12 看过，不采用

| 不采用 | 谁有 | 为什么 |
|---|---|---|
| 同时摆出终端、文件树、编辑器、浏览器 | Orca、cmux、Nimbalyst | 我们只回答五个问题；要动手，打开你自己的工具 |
| 看板，可以拖 | Cline、早先的 Vibe Kanban | 状态由事实决定，不由人拖 |
| 数字大卡片、活动图、热力图、百分比、信心分 | Claude 桌面版的新会话页；常见 | 没有一个数字能告诉你该做什么；分数看着像证据，其实不是 |
| “始终允许”、一次批准多件、批准并到下一个 | 几乎每家 | 人对着提示几乎都点同意（§1.7、§1.9）；放行的范围写在合同里 |
| 倒计时以后替你批准 | Jules | 沉默不是同意 |
| 撤销刚才的验收 | 常见的提议 | 验收已经写进了分支，撤销是假的。要反悔就退回 |
| 模型写的评审意见，“先看这里”的指路 | Devin、CodeRabbit、Claude、T3 | 多数没人照做，给得越多平均越不相关（§1.9）；看着像证据。次序由事实排 |
| “AI 写的”标签 | 常见的提议 | 实验里标成人写的还是 AI 写的，没有差别 |
| 头像、人设、彩带、吉祥物 | Codex、Devin、Claude | 不回答任何问题；Copilot 应用在 1.5.0 自己删掉了彩带 |
| 悬停才出现的信息 | 常见 | 键盘和读屏得不到；要紧的字一直看得见 |
| 流程图 | HumanLayer 以前有 | 它自己拿掉了，[换成一张“下一步”的卡](https://github.com/humanlayer/humanlayer/blob/4537129dc271/apps/riptide-ui/src/minimalist/components/NextStepCard.tsx#L19-L24)；一句话说得清 |
| 评审里自己选排序 | 常见 | 只有一种次序，“下一组”和“还剩几组”才说得准 |
| 做一个完整的手机应用 | Kettu、T3、Happy、Paseo | 手机只管一件事：有没有事卡在我这里 |
| Liquid Glass、半透明的窗口 | 系统新样式 | 透明要多花约 8 倍的 GPU；压在字下面，对比度就说不准 |
| 会滑动的悬停底色、弹簧、骨架屏 | Kettu；常见 | 与事实无关的动 |
| Tailwind、CSS Modules、组件库、现成的 diff 组件 | 多数 | 装不下，也用不上（§5.2） |
| 用 `local()` 给系统字体钉字重 | Kettu | 在 WebKit 里量过，不可靠 |

## 1.13 值得做，但不在这一次

| 做什么 | 从哪来 | 为什么现在不做 |
|---|---|---|
| 合同里加一栏“必须照旧” | Kiro 的 Unchanged Behavior | 要先有办法核对，不然又是一句告诉 Agent 的话 |
| 同一条命令批准过几次，提议写进合同 | “存为项目记忆”的下一步 | 要先积累新卡片的数据 |
| 几件事是同一个原因时合成一张卡 | 空客、incident.io | 合错比不合更糟，先看真实的重复有多少 |
| 提问的写法检查：没写选项、没写后果的退回给 Agent | Orca、Pane | 属于写给 Agent 的话，另开一件事 |
| 从改动直接到写下它的那一步 | 微软的研究：最难的是看懂为什么改 | 轨迹要先记到行 |
| 验证的历次记录画成一条时间带 | Grafana | 现有的历次运行够用 |
| 每个文件标“第几次返工动过” | Reviewable | 先看“上次退回以来”够不够 |
| 评审里 `⌘F` 找字 | GitHub 提醒过，按需画的页面会找漏 | 多数改动不到 1,500 行，整份都在页面里；更大的先量再说 |
| `⌃Tab` 在最近几个目标间切换，`F6` 在区域间跳 | macOS 的习惯 | `⌘K` 空着时已经列出最近打开的 |
| 统计“打断你几次，值不值” | 控制室的告警管理 | 有数据才有意义；学习页以后加一行 |

## 1.14 图片来源

都只裁剪和缩小过，没有改内容；`zed-rows` 是网站上画出来的示意图，不是截图。sha256 是**原图**的，写前 12 位：拿到原图就能核对。`evidence/` 里的随许可证可以再发布；其余的版权属于各产品，只列出处，没有放进仓库。

| 图 | 出处 | 取得 | 许可 | 原图 sha256 前 12 位 |
|---|---|---|---|---|
| `orca-decision` | [orca.dev/docs/bots/use-cases](https://orca.dev/docs/bots/use-cases) | 12-24 | MIT（stablyai/orca 仓库内文件） | `25f5dc2b8ebb` |
| `orca-groups` | [orca.dev/docs/bots](https://orca.dev/docs/bots) | 12-24 | MIT（stablyai/orca 仓库内文件） | `b7304842005d` |
| `orca-notes` | [github.com/stablyai/orca](https://github.com/stablyai/orca#readme) | 12-24 | MIT（stablyai/orca 仓库内文件） | `b05d988174a9` |
| `t3-rows` | [github.com/pingdotgg/t3code/pull/55647](https://github.com/pingdotgg/t3code/pull/55647) | 12-25 | PR 附图，权利归上传者 | `d9217ef19989` |
| `t3-hidden-chars` | [github.com/pingdotgg/t3code/pull/43049](https://github.com/pingdotgg/t3code/pull/43049) | 12-25 | PR 附图，权利归上传者 | `249145cd9899` |
| `t3-guide` | [github.com/pingdotgg/t3code/pull/18124](https://github.com/pingdotgg/t3code/pull/18124) | 12-25 | PR 附图，权利归上传者 | `6bd61d771321` |
| `kettu-window` | [kettu.sh/zh-CN/](https://www.kettu.sh/zh-CN/) | 12-24 | © Kettu（官网图片，未注明单独许可；仓库为 AGPL-3.0） | `df4f60089fb8` |
| `kettu-sidebar` | [kettu.sh/zh-CN/](https://www.kettu.sh/zh-CN/) | 12-24 | © Kettu（官网图片，未注明单独许可；仓库为 AGPL-3.0） | `df4f60089fb8` |
| `kettu-approval` | [kettu.sh/zh-CN/](https://www.kettu.sh/zh-CN/) | 12-24 | © Kettu（官网图片，未注明单独许可；仓库为 AGPL-3.0） | `df4f60089fb8` |
| `kettu-question` | [kettu.sh/zh-CN/](https://www.kettu.sh/zh-CN/) | 12-24 | © Kettu（官网图片，未注明单独许可；仓库为 AGPL-3.0） | `df4f60089fb8` |
| `emdash-merge` | [github.com/generalaction/emdash/pull/2191](https://github.com/generalaction/emdash/pull/2191) | 12-25 | 公开 PR 附图，© 提交者 / General Action | `cce09842a19e` |
| `ao-markers` | [github.com/OrchestratorInc/agent-orchestrator/pull/12719](https://github.com/OrchestratorInc/agent-orchestrator/pull/12719) | 12-24 | Apache-2.0 仓库的 PR 附图 | `675f45793146` |
| `paseo-groups` | [github.com/getpaseo/paseo/bl…shots/raw/iphone/sidebar.png](https://github.com/getpaseo/paseo/blob/1ef00b29da59b0a1fb437d18610b6e7f99505b6b/assets/store-screenshots/raw/iphone/sidebar.png) | 12-24 | Apache-2.0（仓库许可；商标与产品名除外） | `0c79f8e4e699` |
| `xum-folded` | [github.com/coder/xum/pull/8843](https://github.com/coder/xum/pull/8843) | 12-25 | © Coder Technologies, Inc.（PR 附图，仓库 AGPL-3.0） | `7926b1094f5c` |
| `zed-rows` | [zed.dev/blog/parallel-agents](https://zed.dev/blog/parallel-agents) | 12-24 | © Zed Industries，官网图片 | `d382e0e1f730` |
| `warp-mailbox` | [docs.warp.dev/agents/capabilities/agent-notifications/](https://docs.warp.dev/agents/capabilities/agent-notifications/) | 12-25 | © Warp，官方文档图片 | `b909d6534e22` |
| `pane-card` | [github.com/greenfield-inc/Pa…0e5aee81bef5708767/README.md](https://github.com/greenfield-inc/Pane/blob/747ab7dd9a2fb5c5ded7550e5aee81bef5708767/README.md) | 12-25 | AGPL-3.0，Copyright (c) 2025 Dcouple Inc | `380be4fc0060` |
| `herdr-decision` | [github.com/iviq/herdr-missin…ef2e66b8ac91a/asks/README.md](https://github.com/iviq/herdr-missing-parts/blob/ae2d282dde116b3bfa7cabb95b9ef2e66b8ac91a/asks/README.md) | 12-25 | MIT，Copyright (c) 2026 Ivan Kuzmin | `704820b7739a` |
| `opencode-permission` | [github.com/anomalyco/opencode/pull/68250](https://github.com/anomalyco/opencode/pull/68250) | 12-24 | 官方 PR 作者上传的截图；仓库为 MIT，附件未单独声明许可 | `a7168b6f07e2` |
| `pc-needs-you` | [github.com/johannesjo/parall…creens/showcase-overview.png](https://github.com/johannesjo/parallel-code/blob/5db889f1d34e2d2f1446346d92ea77dfce849188/screens/showcase-overview.png) | 12-25 | MIT（仓库内文件） | `d873602ae4c9` |
| `paradev-recap` | [github.com/ParadevAI/Paradev…ionForm/NarrowPane-light.png](https://github.com/ParadevAI/Paradev/blob/0aa46daa39f05ed19c7172160fc40f45aa0ba323/apps/storybook/__screenshots__/linux/QuestionForm/NarrowPane-light.png) | 12-25 | MIT 仓库内图片，© Superset Inc. | `5004dd29ed07` |
| `humanlayer-ask` | [github.com/humanlayer/humanlayer/pull/1169](https://github.com/humanlayer/humanlayer/pull/1169) | 12-25 | PR #1169 附图（Apache-2.0 仓库） | `a999cbea7187` |
| `phone-kettu-dock` | [github.com/KettuAI/ios](https://github.com/KettuAI/ios#readme) | 12-25 | AGPL-3.0（仓库许可） | `2cb67e84c67d` |
| `phone-t3-shelves` | [apps.apple.com/us/app/t3-cod…ote-claude-more/id6787819824](https://apps.apple.com/us/app/t3-code-remote-claude-more/id6787819824) | 12-25 | © T3 Tools, Inc.，App Store 宣传图 | `cb1379c36fe1` |
| `x-cline-green-dot` | [github.com/cline/kanban/issues/174](https://github.com/cline/kanban/issues/174) | 12-25 | cline/kanban（Apache-2.0）公开 PR/issue 附图 | `5cd7b725aab9` |
| `x-opencode-checks` | [github.com/anomalyco/opencod…d/packages/desktop/README.md](https://github.com/anomalyco/opencode/blob/ad33a19edc3df1b17e4fca1f4e4908e164eb238d/packages/desktop/README.md) | 12-24 | MIT（仓库内文件） | `e04a04b7b3df` |
| `x-copilot-test-edited` | [github.com/github/app](https://github.com/github/app) | 12-25 | © GitHub, Inc.（官方图片）；README 演示视频 | `8ed376aa203f` |
| `copilot-checks` | [docs.github.com/en/copilot/h…agents/review-copilot-output](https://docs.github.com/en/copilot/how-tos/copilot-on-github/use-copilot-agents/review-copilot-output) | 12-25 | © GitHub, Inc.（官方图片） | `7b8da3a8e385` |
| `copilot-intents` | [github.blog/ai-and-ml/genera…ntime-to-rust-using-copilot/](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/) | 12-25 | © GitHub, Inc.（官方图片） | `80aa25f5800c` |
| `claude-neutral` | [claude.com/resources/articles/introducing-claude-ship](https://claude.com/resources/articles/introducing-claude-ship) | 12-25 | © Anthropic（官方文档/官网图片） | `139955852d42` |
| `claude-human-review` | [claude.com/resources/article…-mode-default-in-claude-code](https://claude.com/resources/articles/auto-mode-default-in-claude-code) | 12-25 | © Anthropic（官方文档/官网图片） | `2dbc536e18c9` |
| `antigravity-rows` | [antigravity.google/docs/cli/agent-view](https://antigravity.google/docs/cli/agent-view) | 12-25 | © Google；官方公开文档/博客 | `dc7ace717a86` |
| `antigravity-turn` | [antigravity.google/docs/overview](https://antigravity.google/docs/overview) | 12-25 | © Google；官方公开文档/博客 | `50c5e8e3129f` |
| `x-antigravity-output` | [antigravity.google/docs/walkthrough](https://antigravity.google/docs/walkthrough) | 12-25 | © Google；官方公开文档/博客 | `d7e83504ce67` |
| `devin-assertions` | [docs.devin.ai/get-started/first-run](https://docs.devin.ai/get-started/first-run) | 12-25 | © Cognition；官方公开文档/博客 | `1104ceb5bbcc` |
| `devin-lines-left` | [docs.devin.ai/work-with-devin/devin-review](https://docs.devin.ai/work-with-devin/devin-review) | 12-25 | © Cognition；官方公开文档/博客 | `40cdc0256700` |
| `x-devin-ready` | [docs.devin.ai/get-started/first-run](https://docs.devin.ai/get-started/first-run) | 12-25 | © Cognition；官方公开文档/博客 | `5c6c310bdc21` |
| `conductor-checks` | [conductor.build/changelog/0.31.1-checks-tab](https://www.conductor.build/changelog/0.31.1-checks-tab) | 12-24 | © Conductor（Melty Labs / Meta） | `0be7e4210090` |
| `conductor-todos` | [conductor.build/changelog/0.28.4-todos](https://www.conductor.build/changelog/0.28.4-todos) | 12-24 | © Conductor（Melty Labs / Meta） | `e4ebdc316128` |
| `x-cursor-testing` | [cursor.com/blog/cursor-3](https://cursor.com/blog/cursor-3) | 12-25 | © Anysphere / SpaceX（Cursor、Grok Build）；官方公开材料 | `e7bfd2e2e854` |
| `linear-sidebars` | [linear.app/now/behind-the-latest-design-refresh](https://linear.app/now/behind-the-latest-design-refresh) | 12-25 | © Linear Orbit, Inc.；官方公开文档/博客 | `e8455151bee6` |
| `linear-diff` | [linear.app/now/code-review-should-be-fast](https://linear.app/now/code-review-should-be-fast) | 12-25 | © Linear Orbit, Inc.；官方公开文档/博客 | `d1b07e2f4ce4` |
| `factory-waiting` | [docs.factory.com/workstreams/tasks](https://docs.factory.com/workstreams/tasks) | 12-25 | © Factory；官方公开文档 | `84942df2cb1e` |
| `amp-since-gone` | [ampcode.com/news/spaces](https://ampcode.com/news/spaces) | 12-25 | © Amp；官方公开文档/新闻 | `9a484a1d8ee1` |
| `x-jules-countdown` | [jules.google/docs/review-plan/](https://jules.google/docs/review-plan/) | 12-25 | © Google；官方公开文档 | `54c0b6575ff1` |
| `github-readiness` | [github.blog/changelog/2026-1…view-page-in-public-preview/](https://github.blog/changelog/2026-11-05-new-pull-request-overview-page-in-public-preview/) | 12-24 | © GitHub（changelog 配图） | `c046d1c34a81` |
| `graphite-cards` | [graphite.com/docs/pr-page-overview](https://graphite.com/docs/pr-page-overview) | 12-25 | © Graphite（docs 截图） | `304da1ec85f0` |
| `coderabbit-stale` | [coderabbit.ai/blog/do-you-un…nd-what-youre-about-to-merge](https://www.coderabbit.ai/blog/do-you-understand-what-youre-about-to-merge) | 12-24 | © CodeRabbit（博客视频抽帧） | `d55d83ac81c7` |
| `x-github-neutral` | [github.blog/changelog/2026-0…-request-files-changed-page/](https://github.blog/changelog/2026-03-19-view-code-and-comments-side-by-side-in-pull-request-files-changed-page/) | 12-24 | © GitHub（changelog 配图） | `ff47e142e306` |
| `faa-strip` | [faa.gov/sites/faa.gov/files/…Electronic_Flight_Strips.pdf](https://www.faa.gov/sites/faa.gov/files/2020-01-23_FAA_Order_JO_7210.637_Terminal_Flight_Data_Manager_Electronic_Flight_Strips.pdf) | 12-25 | 美国政府作品，公有领域（FAA Order JO 7210.637） | `77f6d1757716` |
| `faa-two-channels` | [rosap.ntl.bts.gov/view/dot/92012](https://rosap.ntl.bts.gov/view/dot/92012) | 12-25 | 美国政府作品，公有领域（FAA HF-STD-010A） | `4fef726e1c4b` |
| `a320-fma` | [commons.wikimedia.org/wiki/F…of_an_A320_during_cruise.jpg](https://commons.wikimedia.org/wiki/File:Primary_flight_display_of_an_A320_during_cruise.jpg) | 12-25 | CC0, Olivier Cleynen, Wikimedia Commons (2013-02) | `f0e2a0e44663` |
| `x-parallelpilot` | [arxiv.org/html/2609.33113v1](https://arxiv.org/html/2609.33113v1) | 12-25 | CC BY 4.0（arXiv:2609.33113v1，Tao Long 等，2026-09-27） | `60024de9172b` |
