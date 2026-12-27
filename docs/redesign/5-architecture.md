# 5 · 前端架构

> 目标设计，尚未实现。现行的进程模型在 [`docs/06`](../06-system-architecture.md)，代码地图在 [`docs/17`](../17-implementation.md) §17.2。
> 本文写怎么搭：框架、目录、数据怎么来、判断写在哪、难的几处怎么做、预算与测试。页面长什么样见 [`4-pages.md`](4-pages.md)，先后次序见 [`6-plan.md`](6-plan.md)。
> 【B3】这样的记号是要后端加的东西，全部列在 §5.9。

## 5.1 一页看完

| 决定 | 一句话 | ADR |
|---|---|---|
| 框架 | 重做期间留在 SolidJS 1.9。升到 2 是最后单独的一步 | 258 |
| 外壳 | 留在 Tauri 与系统的 WebView。三个最重的场面已经在真的 WKWebView 里量过，都在预算以内 | 258 |
| 不引入 | 路由库、状态库、组件库、CSS 框架、动画库 | 258 |
| 判断只写一次 | “轮到谁、现在写什么、能不能做、能不能验收”由 Rust 的纯函数算好；桌面、手机、通知、菜单栏只画 | 259 |
| 一条流 | 后端的每次更新带一个递增的编号；界面只有一处入库，漏了号就整份重取 | 259 |
| 没有乐观更新 | 按下去只表示“正在送出”，事实变了才换画面 | 259 |
| 桌子与纸 | 列表永远挂着，上面最多挂一张纸 | 253 |
| 命令 | 一张登记表；按键、按钮、`⌘K`、`?`、菜单栏、测试都读它 | 253 |
| 改动视图 | 自己写：静态的行，按块挂上，位置交给浏览器 | 257 |
| 手机页 | 与桌面同一份令牌、字形、文字与数据，仍是一个 HTML 文件 | 260 |
| 最低系统 | 建议 macOS 15.4；没有定下来之前，只用 13.1 就有的能力 | 261 |

现在的界面源码约 24,900 行（不含测试和生成的类型），其中样式 7,457 行、两种语言的文案 2,350 行。目标是重做完不超过 18,000 行。少掉的来自三处：五个视图画同一批东西变成一套零件；散在界面里的判断搬进 Rust 并合并；三代样式变成一代。

## 5.2 框架与外壳

### 为什么先不升 Solid 2

重写前端的念头是 Solid 2 的升级提出来的，所以先把这件事说清楚。运行时的体积是只引入我们用到的接口、在本机打包后 gzip 量得的字节数。启动脚本现在 55,829 字节，上限 65,536。

| 选项 | 运行时 | 代价 | 结论 |
|---|---|---|---|
| 一 · 留在 1.9 重做，做完再单独升 | 11,826 | 新代码要守十条写法（见下），好让以后的升级接近机械 | **选它** |
| 二 · 先升到 2，画面不变，再重做 | 29,468 | 启动脚本变成约 73,500，超过上限；`classList` 109 处、`createResource` 18 处、`on` 14 处等要改，而这些旧页面随后就删 | 不选 |
| 三 · 两件一起 | 29,468 | 出了错分不清是框架的还是设计的；测试库对 2 还只有候选版 | 不选 |
| 四 · 换 React 19 | 67,482 | 只这一项就超过启动上限；全部重写 | 不选 |
| 五 · 换 Svelte 5 | 12,142 | 和 Solid 一样大，全部重写，没有换来什么 | 不选 |

1 和 2 不能装在同一个包里，所以“一页一页换框架”做不到；一页一页换界面做得到。

**重看的条件**，四条都成立时开第 12 阶段：旧页面已经全部删掉；`@solidjs/testing-library` 出了支持 2 的正式版；`solidjs/solid` 的 #5608（后台刷新时输入框打字没反应）、#5609（移走又放回的行会被重建，正中我们的列表换组）、#5292（引入 `isPending` 就让普通更新变慢）已经关闭；启动上限为它调高得到同意。在那之前，Dependabot 忽略 `solid-js` 的主版本，理由写在 `.github/dependabot.yml` 里。

### 十条写法

现在就照 2 能接受的方式写 1.9。由 `tools/ui-rules.mjs` 查得到的都查。

1. 副作用写成 `createEffect(on(deps, fn))`，依赖列在前面。
2. 不用 `createResource`、`Suspense`、`startTransition`。按需的数据只走 §5.4 的 `cell`。
3. 不用 `use:` 指令、`classList`、`/*@once*/`。类名用一个小函数 `cx()` 拼。
4. 清理函数写在 `onCleanup`，不写在 `ref` 回调里。
5. ARIA 状态写成字符串 `"true"`、`"false"`。
6. 刚写过的信号不马上读；要用就用手里的值。
7. 列表按编号保持对象不变（`reconcile(next, { key: "id" })`），只用 `For`，不用 `Index`。
8. `solid-js/web`、`solid-js/store` 只从 `data/solid.ts` 一处转出，用例除外。
9. 浮层、长列表、地址各在自己的组件里，页面不直接碰。
10. 测试只用一个 `settled()` 等画面稳定。

### 外壳

有四个应用从 Tauri 换到了 Electron，出处见 [`1-research.md`](1-research.md)：

| 谁 | 什么时候 | 它给的理由 | 和我们的关系 |
|---|---|---|---|
| Parallel Code（也用 Solid） | 2026-02 | Linux 的 WebView 画终端太慢；macOS 上“很好，差别很小” | 我们不做 Linux，不画终端 |
| OpenCode（当时也用 Solid） | 2026-04 | WebKit 比 Chromium 慢，macOS 上也是；跑随包带的命令行拖慢启动，偶尔失败 | 前一条要量；后一条没有，监督进程就在应用里 |
| tuneperfect | 2026-09 | 系统 WebView 的兼容与性能 | 要量 |
| Conductor（用 React） | 2026-11 | 更快、更稳、好排错，没有说是 WebView。换完打开工作区快 71%，启动快 4.6 倍，内存少 35%，下载大了 300 MB | 要量 |

没有一个说是 Solid 的问题。反过来，GitHub Copilot 桌面版和 terax-ai 都在 Tauri 上。

我们留下，因为：最重的三个场面在真的 WKWebView 里量过，都在上限以内（见下）；不画终端；监督进程本来就是 Rust，和界面在同一个进程里；安装包小。换壳能快多少，要等真的慢了才值得问。同时把退路留好：

- 界面调后端只经过 `data/api.ts` 一个文件。Parallel Code 换外壳时界面没动，靠的就是这一层。
- 画面全是普通的 DOM，不自绘。OpenCode 改成自绘以后，读屏软件读不了它。

**三个最重的场面已经量过。** [`tools/webview/`](../../tools/webview) 用计划里的写法做了三个最小页面，在真的 WKWebView 里跑（2026-12-25，M4，macOS 27.2.1，窗口 1440×900，真的滚轮事件）：

| 场面 | 量到 | 上限 |
|---|---|---|
| 列表，50 个目标 | 首屏 76 ms；更新一个目标 1–2 ms，别的行 0 处变化；换组不超过 4 ms；开、收一张纸 10–12 ms，最慢 26 | 150 ms |
| 改动，40 个文件 6,000 行 | 首屏 82 ms；一路滚到底（每秒约 28,600 px）452 帧里 2 帧超过 50 ms，没有一帧空白；上面插进一条意见 19 ms，眼前的行没有移动；内存 110–153 MB | 首屏 150 ms，没有空白 |
| 改动，一个文件 2 万行 | 首屏 38 ms；1,298 帧里没有一帧超过 50 ms，没有空白；内存 103–165 MB | 同上 |
| 轨迹，每秒 30 条 | 主线程占用 1.3%；572 帧里没有一帧超过 50 ms；往上翻以后，眼前的行没有移动；内存 56 MB | 主线程 20% |
| 闲着，每秒走一次时钟 | 页面进程 0.45% CPU，画图进程 0.28%；内存 64 MB | 见 §5.12 |

“空白”按每一帧视口里有没有还没挂上的行算。一条命令能重跑：`tools/webview/run.sh`，约一分钟（2 万行那一行是当时另外量的，它不量）。这台机器很快，所以第 1 阶段要在能找到的最老的机器和系统上再跑一遍。那里达不到上限又修不好，就停下来重新讨论外壳，不往下做。

### 最低系统

现在声明支持 macOS 13.0，但从没有在 13、14 上测过；按钮和抽屉的弹簧动画在 14.2 以前会整条失效。建议提到 **15.4**：15 是 CI 上还能真正跑起来的最老一代（镜像里是 15.8.3，15.4 本身测不到），代价是按 Homebrew 的统计约 3% 的用户。要你点头（ADR 261）。设计不等这个决定：新界面只用 macOS 13.1 就有的能力（容器查询、`@layer`、`oklch`、`:has()`、`<dialog>`、`inert`）。

### 不引入什么

| 不引入 | 量过的体积 | 用什么代替 |
|---|---|---|
| 组件库（Kobalte 等） | 用到的六件 40 KB | §5.8 的三种浮层，自己写；右键菜单用系统的 |
| 现成的 diff 组件（Pierre 等） | 最小入口 96.6 KB；我们自己的 13.5 KB | §5.8 的改动视图 |
| 虚拟列表库 | `virtua` 0.56 只认 Solid 2；TanStack 12 KB | 按块挂，约 60 行（§5.8） |
| 路由库、状态库 | | 一个栈（§5.7），一个 store（§5.4） |
| Tailwind、CSS Modules、vanilla-extract | | 手写 CSS 加 `@layer`；类名是现有测试的定位依据，换掉要多改 859 处 |
| 动画库 | | 六种动作都是 CSS |

整份界面脚本的上限是 163,840 字节，现在用了 162,775，只剩 1,065。上面任何一样都要先删掉同样多的东西才装得下。

## 5.3 目录与依赖方向

```
apps/desktop/src/
  main.tsx          启动：取快照、挂载。不超过 40 行
  lazy.ts           全部的 import() 都写在这里
  rest.ts           按需的那一块：只转出，只被 lazy.ts 引用
  shell/            桌子和纸的框架
    App.tsx  Sheet.tsx  TopBar.tsx
    Fleet.tsx  FleetRow.tsx  Snoozed.tsx  Receipts.tsx
  data/             唯一知道后端存在的地方
    api.ts          每个后端命令一个带类型的函数
    store.ts        流 → 状态（§5.4）
    route.ts        地址栈（§5.7）
    cell.ts  send.ts  drafts.ts  prefs.ts  clock.ts  solid.ts
  rules/            纯函数，不依赖 Solid、不依赖 DOM
    order.ts  things.ts  hold.ts  verdict.ts  seen.ts  fold.ts  columns.ts
    time.ts  number.ts  search.ts  pinyin.ts
  kit/              小零件：不读 data，只收参数
    Glyph.tsx  Ticks.tsx  Words.tsx  Matrix.tsx  Button.tsx  Field.tsx
    Command.tsx  Output.tsx  Lines.tsx  Float.tsx  Menu.tsx  Dialog.tsx  glyphs.json
  parts/            大零件：读 data，被两处以上使用
    Decision/  Evidence.tsx  Said.tsx  Changes.tsx  Trace/  Say.tsx  Attach.tsx  Look.tsx  Diff/
    Identity.tsx  engines.ts
  sheets/           一张纸一个目录
    goal/  review/  contract/  learning/  operations/  settings/  welcome/
  floats/           Palette.tsx  Keys.tsx  Activity.tsx  Confirm.tsx
  commands/         table.ts  keys.ts  ime.ts  menu.ts  Do.tsx
  locales/          index.ts  zh-CN.ts  en.ts，各带后半份
  styles/           app.css（入口）  tokens.css  base.css  kit.css  parts.css  sheets/*.css
  test/setup.ts     单元测试的准备
  gen/              ts-rs 生成，不手改
```

依赖只朝一个方向：

```
gen、rules  ←  data  ←  parts  ←  sheets、floats  ←  shell
        ↖  kit  ↗                    commands 可被 parts 以上引用
```

两个文件例外，谁都可以引用，它们自己不引用别的：`data/solid.ts`、`commands/ime.ts`。`locales/` 也一样，只有 `rules/` 不引用它：它自己存着当前语言，由 `data/store.ts` 在快照和 `Settings` 到的时候设；`rules/time.ts`、`rules/number.ts` 收语言作参数，“刚刚”“分前”这几个字写在它们自己里面。键帽的写法 `keyHint` 按钮要用，放 `kit/Button.tsx`。

`tools/ui-rules.mjs`（一个文件，不加依赖，约 200 行）接进 `apps/desktop/package.json` 的 `check`：CI、`pnpm check`、`tools/pre-push.sh` 跑的都是它。规则不一次写完，各从第一次用得上的那个 PR 起查：

| 查什么 | 不过的例子 | 从哪个 PR 起 |
|---|---|---|
| 用例的类名 | 端到端测试里用到的类名在源码里不存在（怎么取、怎么认见下） | 1.2 |
| `!important` | 总数和脚本里记的不一样。现在记 43；少了也不过，在同一个 PR 里把它改小 | 1.2 |
| 链接 | `docs/` 与几份根目录的说明里，相对链接指向不存在的文件或标题。现在一个也不坏 | 1.2 |
| 依赖方向 | `kit/` 引用 `data/`。旧的 `lib/` 清空之前，不管 `data/` 引用 `lib/` | 3.1 |
| 写法 | 新目录里出现 `createResource`、`classList`、`use:`，或直接引用 Solid 的子包 | 3.1 |
| 样式 | 不在 `old` 里的样式文件：`oklch(`、`#` 色值出现在 `tokens.css` 以外；类名别的样式文件（包括旧的）里也有；出现 `infinite`、`backdrop-filter`、`will-change` | 4.2 |
| 启动图 | 从 `main.tsx` 静态引用得到 `parts/Diff`、`shiki`、`parts/Trace`；`lazy.ts`、`locales/index.ts`、`test/setup.ts` 以外的地方写了 `import("./…")` | 4.5 |
| 验收 | `docs/04` 里一条没有标（人）的验收（[`4-pages.md`](4-pages.md) 换一页搬一节过去）没有同名的用例。Rust 的写成 `notify_1_…`，真窗口的是 `tools/webview/` 的场面 | 4.9 |
| 归属 | `--amber` 出现在名单之外的新样式文件；`--green` 同样 | 5.3、6.2 |

用例的类名照下面这样取和认。试过几种更省事的，不是误报就是漏报；这一种查了 384 个名字，正好报出现在就在空过的 4 处，没有误报：

- **用到的**：端到端用例里每个长得像选择器的字符串，和 `toHaveClass(/…/)`；`tauri.ts` 的 `LANDMARK` 也算。单元测试不查。
- **对着谁查**：`phone.spec.ts` 对 `remote.html`（去掉 `<style>`），其余的对 `src/**/*.{ts,tsx}`（不含 `__tests__`、`gen`），两边共用的 `tauri.ts`、`rich.ts`、`command.ts` 在哪边有都行。先去掉注释；样式文件不算源码，不然只剩样式的死名字查不出来。
- **怎样算有**：整个词出现过；或者源码里有以它前半段开头的模板（`btn-${…}`），而后半段是源码里带引号的词或对象的键。

单个源文件不超过 800 行照旧（`tools/line-limit.sh`）。

## 5.4 数据

### 现在的问题

同一个目标有四套刷新规则：目标页延迟 800 ms、按一份“不相关事件”的清单跳过；评审按另外两份清单；速览从不重取；学习、运维、设置只在自己动手之后重取。于是同一时刻四处可以显示四个答案。启动时发 12 个请求（开着手机页是 13 个），各自和更新流抢先后。

新的规则只有一条：**后端说“变了”，界面才重取；说的话带编号，漏了就整份重来。**

### 一条流，一个编号【B21】

```rust
// crates/tower-supervisor/src/api.rs
pub struct Envelope { pub rev: u64, pub update: UiUpdate }

pub enum UiUpdate {
    // 现在就有的六种
    Goal { goal: GoalSummary },              // 整个对象，不是补丁
    Inbox { items: Vec<InboxItem>, snoozed: Vec<InboxItem> },
    Projects { projects: Vec<ProjectView> },
    Traces { entries: Vec<TraceEntry> },
    Stream { goal_id: String, text: String },// 正在写的话，不入库
    Toast { level: ToastLevel, text: String, goal_id: Option<String> },
    // 3.2 加的三种
    Settings { settings: Settings },
    Desk { desk: Desk },                     // 环境、沙箱、引擎能不能用、手机页、推送、更新
    Counts { counts: Counts },               // 待批准的经验、冲突的队列、没跑成的定时目标，各一个数；加一个 rev
    // 5.2：在哪答的（电脑、手机，或 Tower 自己收回）、答了什么、换成了哪一件【B2】。排在少了这一件的 Inbox 前面
    Settled { item_id: String, goal_id: String, response: String, by: SettledBy, at: i64, replaced_by: Option<String> },
    // 9.3：归档、放弃、随项目移除【B29】
    Gone { goal_ids: Vec<String> },
}

pub struct Snapshot {
    pub rev: u64,
    pub goals: Vec<GoalSummary>,             // 9.3 起不含已归档、已放弃的
    pub inbox: Vec<InboxItem>, pub snoozed: Vec<InboxItem>,
    pub projects: Vec<ProjectView>,          // 3.1 到这里为止，下面的 3.2 加
    pub settings: Settings, pub desk: Desk, pub counts: Counts,
}

pub struct Desk {
    pub env: Option<EnvironmentStatus>,      // None：还没查完，写“正在检查”，不写“没装”
    pub sandbox: Option<SandboxPosture>,
    pub engines: Vec<EngineDescriptor>,      // installed、available 换成 health：ok、missing、too_old、no_models、unknown
    pub phone: Option<String>,               // 开着却打不开的原因；地址与二维码仍由 remote_info 取
    pub push: Option<PushStatus>,            // 4.9 再加 quiet、update【B39】
}
pub struct Counts { pub rev: u64, pub proposals: u32, pub conflicts: u32, pub missed: u32 }
```

- 现在散在四个文件里的 10 处 `sink.emit` 收成 `Inner::emit` 一处。它收一个闭包，**在同一把锁里读数据、加一、交出去**：编号的次序就是发出的次序，编号大的也不会比编号小的旧。先读好了再来排队就不行：编号没有断，内容却可能倒退，谁也发现不了。反过来拿也不行：**拿着 `store` 的锁时不许发**，内存里的库读和写共用那把锁，两个线程会互相等死。
- **外壳收到只排队，不处理。** `UiSink::emit` 是在那把锁里被调用的，所以它把信封放进一条通道就返回；一个专门的线程按次序取出来，先送进窗口，再算角标和通知，并取代现在的 `notify-waker`。在锁里直接算通知会把整个应用卡死：别的线程上的 `window.is_focused()` 要等主线程回答，而主线程上的 `snooze`、`mark_viewed` 正等着这把锁（照 Tauri 2.12 的源码核过）。
- `snapshot()` 先读编号，再读数据。之后到的更新可能已经包含在快照里，再应用一次也没有害处，因为每条都是整个对象。提示、轨迹、正在写的话不在快照里，编号再小也要应用；轨迹按 `seq` 去重，刚取回的一页里可能已经有它。`Settled` 只对正开着的那张卡有意义，别的时候不理。
- 发送的节奏照旧：需要你的事立即发，目标摘要每 100 ms 合一次，正在写的话每 150 ms 一次。
- `Desk` 在 `Inner` 里存一份，`snapshot()` 只读它，不现查：查一遍要起 `pi --version`，还要再起一次 Pi 列模型。启动以后、存过设置、换了语言、按“再查一次”时在后台查，变了才发。引擎能不能用由后端说清是哪一种：没装、太旧、装了但列不出模型（Pi 多半没登录；只看 Pi 自己列出的，写死的三个 Claude 型号不算）。现在首次运行和设置两页各自去列一遍模型来猜。
- 合并队列有没有冲突跟着每分钟那一轮重查，手机页照旧 20 秒一轮，变了才发：今天前一样没有人定时查，后一样查了不发。经验、校准、合并队列、定时目标每写一次库，`counts.rev` 加一。

界面这边：

```ts
// data/store.ts —— 全应用唯一会写 store 的地方，旧页面换完后约 300 行
let last = 0, base = 0;                       // 最近一条更新的编号；最近一份快照的编号
let failed = false;                           // 上次没取到：漏没漏，从编号上已经看不出来
const have = () => Math.max(last, base);
const held = new Set(["goal", "inbox", "projects"]);   // 快照里有的种类，3.2 再加三种

function take(e: Envelope) {
  if (!ready || e.rev > have() + 1) {         // 快照还没到，或者中间漏了
    waiting.push(e);
    return void resync();
  }
  accept(e);
}
function accept(e: Envelope) {
  if (e.rev <= last) return;                  // 来过了
  last = e.rev;
  if (e.rev > base || !held.has(e.update.type)) apply(e.update);
}
async function resync() {
  if (!ready) return;                         // 同时只取一次
  ready = false;
  const s = await api.snapshot().catch(() => null);
  if (s) return put(s);
  failed = ready = true;                      // 没取到：旧画面留着，排着的照样应用
  waiting.splice(0).forEach(accept);
  setTimeout(resync, 2_000);                  // 取到为止
}
function put(s: Snapshot) {
  const came = waiting.splice(0);             // 快照说有、排着的里面没有的，就是漏掉的
  const lost = failed || s.rev - have() > came.filter((e) => e.rev > have() && e.rev <= s.rev).length;
  base = s.rev; ready = true; failed = false;
  show(s, lost);                              // 整份换上；漏过就把 state.lost 加一
  came.forEach(take);
}
```

三个时候重取：漏了编号；窗口从隐藏变成可见（藏起来约 5 分钟后页面会被系统冻结）；后端说这个目标不存在，而界面手里还有它（没有的不算，不然会一直取下去）。旧画面在新快照到来之前不清空。

重取以后，目标细节这类 `cell` 不用另外通知：快照里它们的编号变了，自己会去取。只有轨迹是靠流一条条接上的，所以 `put` 发现真的漏过，就把一个数 `lost` 加一，轨迹看着它重取最后一页；“正在写的话”和“正在用哪个工具”同时清空，免得收尾那一条丢了就一直转。丢掉的提示补不回来，不补。窗口只是藏了一会儿、编号没断，打开着的页面就不动。编号从头数的情形只有一种：9.5 的“再试一次”重新起了监督进程；那时整页重新加载，这里不为它特判。

### 按需的数据：cell

目标的细节、改动、轨迹、截图不在快照里，用到才取：

```ts
export interface Cell<T> {
  data: Accessor<T | undefined>;        // 旧的一直留到新的来
  error: Accessor<Failure | undefined>; // 没取到；data 还在
  stale: Accessor<boolean>;             // 手里这份不是当前这把键的，或者正在重取：撤销、直接改等它变假
  late: Accessor<boolean>;              // 等了 400 ms 还没有第一份
  reload(): void;
}
export function cell<T>(key: () => string | undefined, rev: () => unknown, fetch: (key: string) => Promise<T>): Cell<T>;
```

- 同一个 `key` 同时最多一个请求在路上；期间又变了，结束后只补一次。
- 换了 `key`，旧请求的结果丢掉。换了目标，手里那份立刻清空；同一个目标只换了从、到，就留着，`stale` 为真。
- 新数据用 `reconcile` 按编号合并：没变的行不重画，展开、选区、滚动位置都在。一次只认一个键名，默认 `id`；队列、存储用 `goal_id`，改动用 `path`。标准、运行、发现没有这样的键，合并时按位置对，所以展开没展开按标准的编号记在页上，不放在行里。
- 取失败：旧的留着，`error` 有值，画面按 §2.14 写一句话和“再试一次”。
- `data` 是 `undefined` 而 `error` 也没有，就是“还没到”。**“没有内容”只能从 `data` 里判断。**

| cell | 键 | 什么时候重取 | 留多久 |
|---|---|---|---|
| 目标细节 | 目标 | `detail_rev` 变了 | 最近 3 个目标。再打开时先画手里那份，同时补取一次；换语言时全部丢掉 |
| 改动 | 目标、从、到 | `detail_rev` 变了：文字不变，风险、Agent 的说法、时间线会变。目标在跑时不重取，按“更新到现在”才换 | 最近 3 份 |
| 文件全文、截图 | 目标、路径、快照 | 从不 | 开着这张纸的时候 |
| 轨迹 | 目标 | 新条目由流追加；`lost` 变了，重取最后一页 | 开着的时候 |
| 提议、校准、定时目标、合并队列、历史 | 页；项目 | `counts.rev` 变了 | 开着的时候 |
| 各目标占的磁盘 | 没有 | 打开时、清理以后。要去量磁盘，不跟着别的变 | 开着的时候 |
| 引擎的模型 | 引擎 | `desk.engines` 变了。别的几样变了不重取，不然推送一次也会再起一次 Pi | 开着的时候 |
| 手机页的地址与二维码 | 没有 | `desk.phone` 变了 | 开着的时候 |

改动的“到”总是写明的：`GoalDetail.pin`；目标在跑时，是返回的那一份里写的快照。

`detail_rev`【B21】是一个只用来比相不相等的字符串，两段接起来：最近一条会改变目标细节的事件的序号；不写事件就会变的几样东西的指纹，就是草稿的 `updated_at`、项目的准备命令和保留测试、合并队列里的位置、附图的数目。这几样变了，就把有关的目标重发一遍。不加列：序号用现成的索引倒着找。

哪些事件算，由 Rust 的 `EventKind::changes_detail()` 说，写成没有通配分支的 `match`：以后加一种事件，不想清楚就编译不过。不算的只有这几种：`tool_started`、`tool_ended`、`mode_changed`、`assistant_message`、`cost_updated`、`inbox_resolved`、`steered`、`injected`、`pr_checked`，和 `undid_rollback` 为假的 `note`。它取代界面里的 `DETAIL_IRRELEVANT`、`RELOAD_DETAIL`、`RELOAD_VIEW` 三份清单。

语法色不是 `cell`：它由 worker 在本机算，是改动视图自己的一个信号。

### 写

```ts
const send = useSend((v: Answer) => api.answer(item.id, v));
// send.run(v)、send.busy()、send.error()
```

- **没有乐观更新。** 按下去：按钮停用、写“正在送出”。命令返回只表示后端收到；画面因为流里来了新事实才换。
- 失败：内容留着，写原因，按钮变“再发一次”。**从不自动重发**，回答和放行尤其不行。
- 10 秒没有回音：写“还没有回音”，仍不重发，也不说失败。
- 被拒绝的错误是有结构的：`{ why: { text, go } }`，Rust 里是 `Refused(Why)`，和 §5.6 的理由同一个类型，所以“点一下跳到挡住它的地方”在失败时也能用；手机接口和日志用它的 `text`。别的错误分“会自己恢复”和“Tower 的错”两种（§2.15）。
- 存设置、换手机页口令返回存好的那一份，界面用返回的，不等流：后端会补上配对的令牌。

### 写到一半的字

一个模块 `data/drafts.ts`，所有输入框都用它，不各存各的：

| 名字 | 内容 |
|---|---|
| `item:<事项编号>` | 决定卡上写的字；同一件事换了编号时，由 `Settled.replaced_by` 带过去 |
| `say` | 带句话的框，连同去处和图 |
| `sendback` | 退回的总说明 |
| `comment:<编号>` | 一条没退回的意见：路径、改动前还是后、第几到第几行、那几行的原文、你写的字、写的时候看的快照 |
| `seen` | 看过的改动：路径 → 指纹的列表（§5.6）。不是写到一半的字，但存法一样 |
| `contract` | 合同的整份草稿 |

都存在现有的 `goal_ui_state` 表里，主键是“目标，名字”。**目标一栏总写真的目标编号**：移除项目时按它一起删，写成别的就永远留在库里。还没有编号的新目标写 `new`。停笔 300 ms 后存一次；失去焦点、窗口隐藏时立即存。退出应用不等页面，最多丢掉最后不到 300 毫秒里打的字。收到“已送达”的事实之后才删。

### 其余几个小模块

- **`prefs.ts`**：这台电脑上的界面偏好，一张登记表写明键、类型、默认值。现有的 `tower.theme`、`tower.size` 搬进设置【B26】；`tower.overviewProject`、`tower.recentCommands` 保留，另加一个记着收起了哪几组；`tower.overviewSeenAt`、`sessionStorage` 里的两个读一次、并入新的位置、删掉。
- **`clock.ts`**：全窗口一个时钟，每秒一次，窗口不可见时停，取代现在 15 秒一次的 `state.now` 和标题栏自己的那个。只有画着“多久”的零件订阅它。
- **`desk.away`**【B5】：离开多久、期间发生了什么，由 Rust 按窗口的焦点算，不由页面算。

## 5.5 命令登记表

每个能做的动作在 `commands/table.ts` 里有且只有一行。约 45 行，全是静态的：

```ts
export interface Command {
  id: CommandId;                         // "goal.pause"
  title: (c: Ctx) => string;             // “暂停” / “继续”，随状态
  keys?: readonly Key[];                 // 与 docs/16 的表一致，由测试核对
  repeats?: true;                        // 按住不放时继续：移动、翻页
  where: "anywhere" | "fleet" | "goal" | "review" | "look" | "contract" | "learning" | "operations";
  action?: Action;                       // 有它：能不能做直接问 goal.cannot[action]
  state?: (c: Ctx) => State;             // 没有它：自己算（例如“搜索”总是可以）
  run?: (c: Ctx) => void;                // 没有它：由开着的那张纸 provide
  confirm?: "twice" | DialogId;
  menu?: MenuId;                         // 菜单栏里对应的那一项
}
export type State = { on: true } | { on: false; why: string; go?: Go } | { hidden: true };
```

`on: false` 时 `why` 是必填的，所以写不出“灰着但不说为什么”的按钮。`Ctx` 是 `{ goal, item, sheet, focus }`，指当前行或打开的纸。

只动一张纸自己的状态的命令（下一组、看过、右栏换成轨迹），静态的表够不着，就不写 `run`：那张纸挂上时 `provide(id, run)`，卸下时收回。没有人提供时等于 `hidden`。键、标题、能不能做仍只写在表里。

谁读它：

| 谁 | 读什么 |
|---|---|
| 按键 | `keys`、`where`、`state`、`run` |
| 纸头、答案下、“…”、关口里的按钮 | `<Do id="goal.pause" />`：标题、键帽、停用的原因都从表里来 |
| `⌘K` | 全部，连“先看示范”这样没有键的；不能做的照列，写 `why` |
| `?` | 此刻 `where` 有效的那些 |
| 菜单栏 | `menu`；能不能点由 `set_menu_state` 告诉 Rust【B27】。点了照样过下面的第 4 步和第 9 步 |
| 测试 | 逐条：同一个 `where` 之内键不冲突；除了移动、`Esc` 和看图的键，每条都能从 `⌘K` 点到，点了画面有变化 |

### 一个按键怎么走

整个窗口只有一个 `keydown` 监听器（`commands/keys.ts`），捕获阶段，按次序过：

1. **输入法**：`ime(event)` 为真就完全不管。它是全应用唯一一处判断：`isComposing`，或 `keyCode === 229`，或离上一次 `compositionend` 不到 50 ms。三条都要：macOS 的 WebKit 里，结束组字的那一下 `isComposing` 已经是假，只有 `keyCode` 还是 229，而 WebKit 自己今年改过两次这里的次序。
2. **认键**：`⌘` 与 `Ctrl` 等价；带 `⇧`、`⌥` 的字母按 `event.code` 认，其余按 `event.key`。表里有的 `⌘` 组合键在这一步就 `preventDefault`，后面做没做成都一样：页面没拦下的，macOS 会再交给菜单栏，同一个键就做两遍（照 `wry` 0.57 的源码）。
3. **`Esc`** 总是拦下来自己处理，交给 §5.7 的那条次序。不拦的话，第二下 `Esc` 会让原生的 `<dialog>` 自己关掉（在 WebKit 27 里量过）。
4. **浮层**开着：只有浮层自己的键和 `where` 是 `anywhere` 的 `⌘` 组合键有效，所以 `⌘K` 盖着评审时 `⌘⇧↩` 不会验收；打开它的那个键再按一次，就收起它（按住不放的重复不算）。
5. **在打字**：单键全部放过，`⌘` 组合键继续。勾选框与滑块不算打字。
6. **焦点在按钮、链接、开关、勾选框、单选、`summary`、树的节点上**：`↩` 与 `Space` 归它们。列表的行是 `option`，不算在内，所以这两个键在行上照样归命令表。
7. **找命令**：按 `where` 从里到外；`look` 只在焦点落在图上时算数，`↩` 的去处按 §2.10 那一条次序取。找到了就先 `preventDefault`：不然按住 `Space` 看图时，页面会跟着往下滚（在 WebKit 里试过）。
8. **按住不放**：标了 `repeats` 的才继续。
9. 能做就 `run`；不能做，把 `why` 写在回执的位置，不静默。

数字键与 `↩` 归决定卡自己登记，条件写在 §5.8。`keyup` 只听一件事，也写在这个文件里：看图时松开 `Space`，画面换回现在的样子。

## 5.6 判断只写一次

### 写在哪

`crates/tower-core/src/judge/`，都是纯函数：进去一份 `Facts`，出来一个值，不读库、不看时钟。`tower-store` 造摘要时调用它们，命令处理函数在动手之前也调用它们，所以界面说“不能”的理由和后端拒绝的理由是同一句话。`Facts` 每个 PR 只加自己用到的：库里有的由 `tower-store` 填；库里没有的（在不在跑、在不在起、第几个排队、验证到第几条、沉默了没有、有没有 `origin` 和 `gh`）由监督进程作为参数交进造摘要和造细节的那三个函数。`origin`、`gh` 随 `Desk` 一起查，存在内存里。

| 函数 | 给出 | 放在 | 取代 |
|---|---|---|---|
| `turn(&Facts) -> Turn` | 属于哪一组：`needs_you`、`to_review`、`moving`、`waiting`、`paused`、`done`；“需要你”的，是不是只有假设要确认 | `GoalSummary.turn`、`.since`、`.only_assumptions` | 界面里各写一遍的分组 |
| `marks(&Facts) -> String` | 一条标准一个字符，按合同次序 | `.marks` | `Honesty.tsx` 里按数量拼的分段条 |
| `words(&Facts, Lang) -> Words` | “现在”一列、灰字、读数、答案、事实、下一步 | `.words` | `labels.ts` 与五个视图各自的句子 |
| `refuse(&Facts, Action, Lang) -> Option<Why>` | 不能做的理由；没有就是能做 | `.cannot: BTreeMap<Action, Why>`，只列不能做的 | 散在七个文件里的约二十处状态检查 |
| `gate(&Facts, Lang) -> Gate` | 验收前的三类：阻止、需要判断、提一句 | `GoalDetail.gate` | 验收面板里的条件与 `accept` 里的检查 |
| `options(&Facts, Lang)`，由现有的 `pause_options` 长成 | 问话、选项、后果、动词 | `InboxItem.ask`、`.options` | 两处画法里各写一份的问话和后果 |

```rust
pub struct Words {
    pub now: Vec<Span>,          // 编辑 `src/pricing/discount.ts`
    pub more: Vec<Span>,         // 第 2 次运行
    pub evidence: String,        // 已验证 4/4
    pub answer: Vec<Span>,       // 目标页与手机页的第一句
    pub facts: Vec<Vec<Span>>,   // 答案下面的几句
    pub next: Option<Action>,    // 最多一个下一步
}
/// 时间不写死在句子里，由画面自己走，所以读秒不用重发摘要。
pub enum Span { Text(String), Code(String), For(Millis), Ago(Millis), At(Millis) }

pub struct Why { pub text: String, pub go: Option<Go> }
pub enum Go { Criterion(String), Item(String), Comment(String), File(String), Field(String), Setting(String) }

pub struct Gate { pub block: Vec<Point>, pub judge: Vec<Point>, pub note: Vec<Point> }
pub struct Point { pub text: String, pub more: Option<String>, pub go: Option<Go> }
```

`Action` 就是 §2.9 的每一行，加上撤销回退、移出队列、在队列里重新验证；只在“下一步”里出现的接着写、现在就处理、在 GitHub 上打开也算，它们从不被拒绝。

`marks` 一条标准一个字符。一条标准同时合几种时，从上到下取第一条成立的：

| 这条标准 | 字符 |
|---|---|
| 要你看或勾的 | 判断过 `H`，没有 `h` |
| 当前快照、当前合同上有 Tower 的结果 | 没过 `x`；过了而不作数 `n`；过了而有保留 `q`；否则 `v` |
| 没有这样的结果 | Agent 那边观测到通过 `o`；其余 `.`：没跑、没跑成、观测到没过，或结果过期 |

不作数有两种来由：最近一次验证里有高严重度的发现，你放行了也一样，作用于每一条通过的；必须失败的检查也通过了，只作用于那一条。保留有三种：测试的机器被改过，作用于每一条；断言没能检查，由发现说的作用于每一条，由没跑成的必须失败的检查说的只作用于那一条；重跑才过，只作用于那一条。

因为答案和事实就在摘要里，**纸打开的第一帧就有答案**，不等细节取回来。

容易漏的几处：

- 已验收的目标，`refuse(send_back)` 没有理由，`refuse(accept)` 写“已经验收过了”；一个文件都没改的目标能验收，`gate` 把它列进“需要判断”。
- **刚答完卡、引擎还没起来的几秒**算“进行中”。答卡时先占住这个目标，再关卡、发摘要；反过来，它会闪进“已暂停”。
- **`turn` 不能用现成的 `needs_you` 计数**：那个数把待评审也算进去。推迟一件事、推迟的事到点回来，都要重发那个目标的摘要：手机上的推迟和每分钟那一轮今天只发事项清单，桌面上它就不换组。
- 已归档、已放弃的是 `done`，列表按 `state` 去掉它们。
- **“标准已满足”靠的通过不作数，这句话就“没法确认”。** 今天只有 Agent 自己说动过测试时才这样，被高严重度的发现压着的通过仍算“一致”（`honesty.rs` 的 `judge_criterion_claim`）。3.5 有了记号，照记号判：是 `n` 就是 `cannot_confirm`。
- **沉默由监督进程看**，`judge` 不看时钟：现成的每 30 秒那一轮发现超过 2 分钟没有动静、也没有命令在跑，就在内存里记下 `silent_since`，随摘要重发一次；有了动静就清掉，再发一次。字形、句子、顶栏都读它，门槛只有这一个。同一轮里，一条命令跑满 1 分钟也重发一次：灰字从那时起写已跑多久。
- 合并队列动了，队里每个目标都重发：不然“队列第 2 个”是旧的。

### 界面自己判断的

只有后端不知道的事，写在 `rules/`，同样是纯函数：

| 函数 | 说明 |
|---|---|
| `order(goals)` | 目标的次序：按 `turn`、`only_assumptions`、`since`、编号排。列表、`⇧R`、手机页用同一个结果 |
| `things(goals, inbox)` | 事情的次序：照目标的次序，每个目标里先急后早。`G` 和卡头的“2 / 3”用它 |
| `hold(shown, want, frozen)` | 冻结时：已有的行不动，新的接在组尾 |
| `verdict(gate, view)` | 关口的结论。`view` 是四件事：正看的快照是不是最新的、目标在哪个状态、几条意见没退回、哪几组没看过（风险 2 以上的要你判断，其余进“提一句”）。输出唯一的 `{ kind, text, button, primary, twice }`，`kind` 六种，次序与 §4.4 的表相同；`primary` 只在都好了、或已经按过第一下时为真 |
| `seenKey(path, hunk)` | 一处改动的指纹：路径，加上这一处的全部行（上下各 3 行也算，行号不算），再加它在这个文件里是相同几处中的第几处。没有改动块的文件（只改名、只改权限、二进制）用 Git 写在前面的那几行【B36】；有截断的行时也加上它们，藏着的部分变了才认得出 |
| `columns(width)`、`fold(entries, waiting)`、`time(...)`、`search(...)` | 列、轨迹折叠、时间写法、命令面板的排序 |

**看过怎么记。** 一组总是整份的文件，按 `V` 就把其中每个文件在“全部改动”里的指纹整份换成现在的。所以返工后只有变了的那几处重新算没看，也分得清“从没看过”和“上次看过之后改了”。在较窄的范围里按 `V`，先拿“基线 → 起点”那份改动的指纹和记录比：都在，才照样记；不然你只看过后来的一段，不能算看过整处。关口总按“全部改动”数。

### 必须成立的定律

`judge` 的输入空间很小：11 个状态（其中暂停分 17 种原因）× 在跑、在起、都不是 × 验证的八种情形（没有；全过；没过；过了而不作数；过了而有保留；快照、合同版本、准备命令或保留测试，各有一样不同）× 有没有机器标准 × 人的标准看没看 × 有没有快照 × 有没有分支 × 有没有 Git 身份 × 开着的事（没有，或七种之一；推迟了的当没有），约十七万种，测试里全部走一遍，核对：

1. 待评审时，`refuse(accept)` 就是 `gate.block` 的第一条，没有就能验收；其余状态，`refuse(accept)` 一定有理由。
2. 待评审而 `gate.block` 是空的：验证时的合同版本、准备命令、保留测试都和现在的相同；有机器标准的，验证过的提交还等于当前快照。
3. 没有机器标准的目标，任何地方都不出现“已验证”；英文按 `Verified` 整个词查，不然“not verified”也会中。
4. 没有归档、没有放弃的目标，`turn == needs_you`，当且仅当有一件没推迟的、不是 `review_ready` 的事开着。
5. `words.next` 是某个动作，则那个动作没有被 `refuse`。
6. Agent 的说法怎么变，`marks` 都不变。`marks` 的输入里本来没有说法，会错的是 `tower-store` 填 `Facts` 的那一段，所以这一条在那里测。
7. 每个 `Why.text` 不是空的，中英文都有。

再加一组从同类产品的发布说明里收来的真实情形：后台的构建还没停、子任务没有返回、窗口重载、刚送出的话还在排队、从没打开过的目标。它们至少在 46 条修复里让“在跑”与“停了”显示反了。

## 5.7 纸、地址与焦点

- **地址**是一个栈，最多三层（`data/route.ts`；命令、零件、浮层都要用它，所以不在 `shell/`）。`open(a)` 压一层，满了就丢掉最下面那层，`swap(a)` 换最上面那层，`close()` 收一层。最上面那层同步到 `location.hash`，用 `replaceState`，不进浏览器历史。写法见 §2.3 的表，参数 `peek`、`item`、`pane`、`scope` 也在那张表里；解析与拼写各一个函数，互为反函数，有测试。
- **挂载**：列表一直挂着；纸只挂最上面一张。收起再打开时，按地址记住的滚动位置、展开的行、选中的组从一个 `Map` 里恢复，不靠把页面留在内存里。
- **第一帧**：窗口在 Rust 里创建【B26】，创建时带上主题、字号、语言、要打开的地址和底色，所以没有白闪，也不先闪一下概览。初始化脚本重新加载时会再跑一遍，那时以 `location.hash` 为准。`public/theme-boot.js` 删除。
- **焦点**：打开速览和目标不动焦点，打开评审到改动区，收起回到原来的行。回去的行没有了，就到它所在组的第一行。
- **被完全盖住的列表**（评审、窄窗）加 `inert`：看不见的东西 Tab 不到、读屏也读不到。
- **一层一层收**：`Esc` 只有一个处理函数，按“浮层 → 正在写的框 → 关口清单 → 纸”的次序，每次收一层。框收起时草稿已经存好。
- **离开时有没存的合同**：`route` 在 `open`、`swap`、`close` 之前都先问一次当前的纸（压上一张新的，下面那张也会卸下），问法只有 §4.5 那一种。

## 5.8 难的几处

### 列表

- `For` 按编号，次序是 `hold(order(goals))`。目标更新只改它自己那一行。
- 冻结的条件是一个信号：指针在列表上、列表里开着菜单、1 秒内按过移动键，任一成立。
- 离开“进行中”等 2 秒：用一个按目标的定时，不用全局延迟。
- 不做虚拟滚动：没结束的目标几十个，已验收只列 5 个，归档的不在这里。超过 300 行再考虑。
- 每组一个 `listbox`，每行一个 `option`；分隔线是行自己的伪元素，不用 `:has()`（§3.9）。
- 右键菜单是系统的（`kit/Menu.tsx` 的 `popupActions`），内容来自命令表。
- 当前行变了就 `scrollIntoView({ block: "nearest" })`；行上写 `scroll-margin-top`，不停在上沿的路标底下。悬停的底色只由 CSS 管，不听 `mousemove`。要听的只有 `Menu`，它得比 `screenX`、`screenY`：WebKit 在页面滚动以后约 100 ms，会给停着的指针补发一次 `mousemove`，坐标没变（`EventHandler.cpp`，在 WebKit 里试过）。只听事件不比坐标，`J` 刚走到的那一行马上又被指针抢回去。

### 决定卡

一张卡一个状态机，写在 `parts/Decision/state.ts`，是纯函数，用真值表测：

| 状态 | 进入 | 能做什么 |
|---|---|---|
| `settling` | 眼前刚换成这件事，而且不是你自己翻过去的（§2.8）；600 ms。它替换了旧的一张时，写一句换了什么，旧卡上的字带过来 | 什么都不接受 |
| `open` | | 选、写、推迟 |
| `armed` | 不可撤销的选项按了第一次；2 s | 再按一次同一个；别的动作都回到 `open` |
| `sending` | 送出；10 秒没有回音，多写一句“还没有回音” | 什么都不接受 |
| `failed` | 命令报错，而这件事还开着 | 再发一次、改 |
| `settled` | 流里来了 `Settled`，或重取以后没有这件事了 | 停 1 秒，收成一行；写了一半的字还能复制 |

- 卡片按**事项编号**挂载，不按“第几张”。回答带上编号；内容变了就是新的一张、新的编号。
- 数字与 `↩` 有效的条件：状态是 `open` 或 `armed`；焦点在这张卡、它的纸或列表的当前行；离最后一次打字超过 1.5 秒；不是重复按下；选项在看得见的地方。最后一样不满足时，这一下把卡滚回来。
- 鼠标、数字键、`↩` 都调同一个 `act()`。
- “看不全就不能允许”：命令的盒子报告自己是否完整显示过，没有就给“允许”一个 `why`。

### 改动

`parts/Diff/` 换掉 `FileDiff`、`VirtualBody`、`virtualDiff`、`diffview`。画法在真的 WKWebView 里比较过六种，定下来的这一种有约 120 行的[参考实现](../../tools/webview/blocks.ts)。结构照它写；原型的 `review.js` 只管样子：

1. **行不是组件。** 行是一段静态的 HTML，里面没有信号、没有监听器；点击、拖选、悬停由整个改动区的一个监听器按 `data-` 属性认。GitHub 的改动页量过：贵的不是 DOM 多，是每行的组件和监听器；DOM 只少了一成，一次点击的响应从约 450 ms 降到 100 ms。
2. **按块挂，不按行挂。** 一个文件的行分成块，每块最多 100 行。没挂上的块是一个高度正确的空盒子（代码行 20，块抬头 26，收起行 28），所以每一行的位置始终由浏览器给，不算偏移，也不做二分。离视口 1,600 px 以内的在滚到之前挂好；其余的空闲时挂，合计不超过 1,500 行，超了先卸离眼前最远的。大多数改动不到 1,500 行，整份都在页面里，选中、复制、读屏全是原生的。
3. **行号每块钉一列。** 一块分左右两列：左边整列行号是一个 `position: sticky; left: 0` 的元素，右边是代码。**不能逐行钉**：那样 WebKit 换一次主题要 376 ms，滚动 40 秒没有跑完。每个文件自己横向滚，不折行；文件头和组头粘在顶上，父元素用 `overflow: clip`。
4. **意见把所在的块切成两段**，框放在中间，有多高就多高。
5. **眼前的行不动。** 上面有东西变高变矮时，由我们补滚动位置，位移小于 1 px。Safari 27 起浏览器自己也会补一次，更早的不会，所以自己补的两处（改动、轨迹）各在滚动的容器上写一行 `overflow-anchor: none`；不写明，新系统上就补两次。程序自己滚的不算你在滚。
6. **颜色后到**：先画纯文字，语法色由 worker 分段算：1,000 行一段，接着上一段的语法状态（Shiki 的 `grammarState`；6,000 行量过，和整份一次算的逐字相同，一段 0.1 到 0.8 秒）。算完一段，重画那几块，约 7 ms 一块，不改高度；眼前的先算。今天一处超过 20 万字就不上色，新建的大文件整份就是一处。词级差别在排版时就算好，两段只隔一个字符就连起来。每行都有，和文件多大无关。
7. **复制是原生的**：行号列、正负号、块抬头写 `user-select: none`，跨块选中复制出来的就是代码，缩进原样，不用自己处理。
8. **读屏**：每个文件一个有名字的 `role="table"`，代码那一列里每行 `role="row"`，写 `aria-rowindex`，里面一格 `role="cell"`；合计超过 1,500 行时写明 `aria-rowcount`。不用原生的 `<table>`：它装不进“一块两列、行号整列钉住”。行号列对读屏隐藏，`aria-rowindex` 又不是文件里的行号，所以每行开头有看不见也选不中的行号，增删的再加“新增”“删除”。
9. **并排**：同样的块，另一段模板；两半一起横向滚，左右两列行号各钉各的。

量过又放弃的画法：

| 画法（6,000 行） | 量到 | 为什么不用 |
|---|---|---|
| 按行窗口化，只挂视口附近约 270 行 | 首屏 35–63 ms，滚动一样顺 | 每一行的位置要自己算；选中的内容滚远就断；复制和读屏都要另写 |
| 一次全挂上 | 首屏 725 ms，内存 374 MB | 慢，占内存 |
| 先挂眼前的，随后全挂上 | 首屏 94 ms，内存 373 MB，换主题 177 ms | 改动越大越慢，没有上限 |
| 按块挂，每行各钉自己的行号 | 换主题 376 ms，滚动 40 秒没有跑完 | WebKit 受不了一千多个 `sticky` |

回归样本固定一组：只改名、只改权限、二进制、空文件、CRLF、没有结尾换行、非 UTF-8、一行 10 万字、内容以 `-- ` 或 `++ ` 开头的行、带引号的路径、目录名以 ` b` 结尾的路径（今天读错）、`diff.suppressBlankEmpty` 打开时的空行、中文长行。

### 轨迹

- 从最后一页往前翻，一页 200 条。跟随时挂着的行不超过 200。往上翻以后，新来的只计数、不挂，按“回到现在”重新从最后一页开始。所以行数有上限，眼前的行也不会动。
- `fold(entries, waiting)` 是纯函数，`waiting` 是开着的审批。按一张写全 52 种事件的表分三类，没有通配，以后加一种事件必须想清楚：
  - 动作（`tool_ended`）：连着两条以上折成一行，按改、执行、读、查的次序分别数：“改了 2 个文件，执行 1 条命令，读了 2 个，查了 1 次”。
  - 验证的逐条结果（`criterion_result`、`baseline_result`、`original_tests_result`、`canary_checked`、`look_captured`）：同一次验证折成一行。
  - 其余不折。没有结束的 `tool_started` 自己占一行；它和开着的审批的第一行对得上时，就是“等审批”（事件里只留命令的第一行、160 个字）。`steered` 和跟着它的 `injected` 画成一行。
  - 折叠头带出里面最要紧的状态（出错、没过），展开状态按第一条的编号记。
- 只看一种时不折，由后端按类取【B41】：一页 200 条都是这一类的，所以“一条也没有”说的是整个目标，不是手里这几页。流里新来的，照条目自己带的类别筛，界面不另写一张表。
- 跟随是一个显式的状态，不从滚动位置猜：到底部时为真；你自己往上滚（滚轮、拖动、按键）变假；内容变高、程序滚动都不改它。
- 正在写的话是最后一行，只这一行随流变。

### 浮层

三种，都在 `kit/`，互斥，同时最多一个：

| 种类 | 用在 | 怎么做 |
|---|---|---|
| `Dialog` | 对话框、`⌘K`、`?` | 原生 `<dialog>` 加 `showModal()`：后面的内容自动不能点、不能聚焦。`Esc` 由我们拦 |
| `Menu` | 推迟、项目、“…”、选择框 | 自己写的列表：方向键、首字母、`Home`、`End` |
| `Hint` | 提示 | 只写字，不含能点的东西；悬停 500 ms，键盘焦点立即 |

- 不用 `popover` 属性（macOS 14 才有）和 CSS 锚定位（26 才有）；`position-try-fallbacks` 会卡住 WKWebView。
- 位置由一个函数 `place(anchor, size)` 算。界面放大用的是 `zoom`，`getBoundingClientRect` 给的是放大后的像素，而 `left`、`top` 写的是放大前的，所以要除以倍数。除法只写在这个函数里。
- 关闭时把焦点还给打开它的元素。原生 `<dialog>` 不一定还，要自己记。

### 放大

“大 / 小”仍用 `body { zoom }`。在 WebKit 里量过：1040 px 的窗口放大 1.1 倍，`@media` 仍按 1040 算，容器查询按 945 算。所以把所有宽度断点从 `@media` 换成容器查询，“大”就不再横向溢出，不用别的改动。现有 20 处按窗口宽度写的 `@media` 全部换掉。

## 5.9 要后端加的

“先给谁”是 [`6-plan.md`](6-plan.md) 的阶段。没有列出的字段沿用现有的。类型都在 `tower-core/src/view.rs`，只有 `Envelope`、`UiUpdate`、`Snapshot` 在 `tower-supervisor/src/api.rs`，都由 `ts-rs` 生成到 `gen/`。

| 编号 | 加什么 | 改哪里 | 用在 | 没有它时 | 先给谁 |
|---|---|---|---|---|---|
| B1 | 选项带结构：`options: { id, key, label, tone, text, then, verb }[]`，另加问话 `ask`。`key` 是按哪个数字；`text` 是 `none`、`optional`、`required`；`then` 是选了会怎样；`verb` 是按钮上的动词。都由 `judge/options.rs` 按事实写好，桌面、手机、通知用同一份。`id` 是 `Choice` 的名字；Agent 自己给的选项是 `pick:1`；自己写的那一项是 `say`，`key` 是 0，`text` 是 `required`，扩展的输入框只有这一项。库里照旧存 `label`。Tower 自己开的事项，读的时候用 `Choice::parse` 认出名字再配上其余几样；**提问一律不认**，按原样编成 `pick:1`、`pick:2`：Agent 的选项可以恰好叫“继续”“拒绝”，认错了就换掉了它的原话和后果 | `view.rs` `InboxItem`；`judge/options.rs`；`inbox.rs`；`actions.rs` | 决定卡、手机页、通知 | 按现有的 `options` + `tones` 画，不显示附言框 | 5 |
| B2 | 回答变成 `answer(item, { option?, note? })`。提问和拒绝审批的附言就写在那次回答里：另送一句话要排到这一轮之后，它在这一轮里交卷，那句话就丢了。别的卡交给 `steer`；不启动 Agent 的选项（放弃、重新验证、联网安装、我已确认、先不管、继续等、暂停）没有附言，带着字选它就被拒绝。编号就是内容的凭证：一张卡开出以后内容不再改，变了就关掉旧的、开一张新编号的，答旧编号被拒绝；`dependencies_changed` 多一个“让 Agent 换个做法”（0.19）。流里多一条 `Settled { item_id, goal_id, response, by, at, replaced_by }`，办成了才发；`by` 是 `desktop`、`phone`、`tower`，存在 `inbox.answered_by`，旧的行是空的，就不写是谁 | `actions.rs` `answer`；`remote.rs`；`i18n.rs` `Choice` | 决定卡的全部状态 | 附言送不到 | 0（附言送达），5（其余） |
| B3 | 事项带“要看的”：`about: About[]`，种类有命令、输出块、没过的标准、被拒绝的路径、发现、花费、引用的话、检查；另有 `pause_reason`、`expires_at`。`about` 不另存一份，读的时候得出：暂停的卡来自 `body` 里的 `PauseNote`，审批、提问、可能卡住、CI 来自现有的几列；审批多记一样工具名（`run/asks.rs` 今天丢掉了它），改文件的那种列出路径和碰到合同的哪一条。今天拼成一句话存的几种（发现、磁盘、依赖、保留测试、沙箱、开始不了、引擎和模型出错）也改成 `PauseNote`；`FailedAfter` 多记一样“为什么没有让它返工”。认不出的旧行，原样画 `body` | `i18n.rs`、`view.rs`；`tower-store` 的 `inbox.rs`、`schema.rs`；暂停目标的地方：`verify/`、`run/`、`instructions.rs`、`control.rs` | 决定卡中段 | 画现有的 `body` | 5 |
| B4 | `marks` | `judge/marks.rs`；`summaries.rs` | 列表的刻度 | 用 `progress` 的数，不画刻度 | 3 |
| B5 | 离开以后：`desk.away { since, asked, failed, verified, merged }`；`changes(goal, since) -> Change[]` 取代 `GoalDetail.briefing`，句子沿用 `briefing.rs`，“验证没过”带上没过的标准，合成一行 | `src-tauri` 的 `Focused(false)` 记下时刻，`Focused(true)` 时算；按目标的 `events_since` 已有，全桌子的计数要加一条查询 | 概览的第二句；目标页第四段 | 不写这半句、不画这一段 | 6 |
| B6 | 摘要里的“先看哪里”：`lead { units, path, reason }`，验证完成时算一次，写进 `verify_finished` 的一个可选字段，不升库。分组和评审用同一个函数，不然行里写 3 组，点进去是 4 组；只在验证过的那一份还是当前快照时才给 | `verify/mod.rs`；`review.rs`、`event.rs` | 待评审的行、速览的改动 | 写“9 个文件” | 6 |
| B7 | 验证的进度 `verifying { step, criterion, index, of, started_at }`，在内存里，不入库。`step` 是 §4.3 的那九步，`criterion`、`index`、`of` 只在跑标准时有。准备命令跑成了也记真的耗时，现在记的是 0 | `verify/progress.rs`、`verify/bench.rs` | 答案、行、步骤 | 写“验证中” | 6 |
| B8 | 排队的位置 `queue { ahead }`：比它早、也就绪、不在等别人的有几个，次序和调度的相同；有目标进出“就绪”时，其余就绪的都重发一遍，不然前面的开跑了，后面还写着旧数。在等谁 `waits_for { goal_id, title }`：第一个还没验收的；暂停过、你又按了继续的没有 | `run/mod.rs`、`inner.rs`；`run/dependencies.rs` 的 `continued` 搬到 `tower-store`，两边共用；`summaries.rs` | 就绪的行与答案 | 写“排队” | 4 |
| B9 | 标准的基线状态分四种（过、没过、没跑成、没跑）；被拒绝的行；为什么不作数、有哪些保留，和 `marks` 出自同一个函数；保留测试跑了几个；过期的结果当时跑的命令；输出有没有截短 `truncated`；能撤销的那次回退 `undo { run_no, at }`，取自 `rolled_back` 事件 | `view.rs` `CriterionView`、`CriterionResultView`、`GoalDetail` | 矩阵；经过 | 用现有的 `passed_on_base`、`base_error` 与 `can_undo_rollback` | 6 |
| B10 | 发现带结构：`class`、牵涉的标准、`paths: { path, class }[]`、代码行，后三样都可以没有。`held_out_*` 的几种不带文件名和代码行：发现会写进给 Agent 的返工说明，带上就等于把保密的测试告诉它 | `sentinel.rs` | “先看这个”、关口 | 用标题与细节两句话 | 6 |
| B11 | 评审的组：理由带结构 `{ file, class, label, risk }[]`，`class` 就是已有的 `Risk`，由发现来的没有；要读的行数与各类收起的行数；目标 200 行、封顶 300，更大的文件自己一组；组内先定义后使用。记位置、跳转都用路径，不用 `U1` 这种序号：返工以后它会指到别的组 | `review.rs` `build_units`；`tower-ast` | 评审目录与组头 | 用现有的 `risk_reasons` 文字 | 7 |
| B12 | 上次退回的内容与每条意见的去向：`last_sendback { at, pin, text, comments: { …, fate }[] }`。退回时记下路径、改动前还是后、第几到第几行、原文、话、当时的快照；`fate` 拿那时到现在的改动判：这几行里有改有删，是改了，写现在的行号；没碰到，是没动，行号跟着换算；全删了或文件没了，是原代码不在；写在已删掉的旧行上的，只说这个文件后来改过没有 | `Steered` 加一个可选的 `sent_back`，不另立事件：重带你的话、从中提经验、轨迹写“你”，靠的都是 `Steered`；旧版读到不认识的字段会跳过，不用升库 | 返工回来的评审 | 列出原话，不写去向 | 7 |
| B13 | `live_line.code`：对象是不是代码，由工具名定：`bash`、`read`、`edit`、`write`、`grep`、`find`、`ls` 是，其余不是 | `view.rs`；`tower-store` 的 `events.rs`；`run/asks.rs` | 行、答案 | 都用等宽 | 3 |
| B14 | 假设是什么时候裁定的：取那一条假设自己最后一次 `claim_reviewed` 的时间，不加列 | `view.rs` `ClaimView`；`tower-store` 的 `goals.rs` | “你在 14:05 批准” | 只写“你批准过” | 6 |
| B15 | 删除前先查：`removal_check(goal) -> { bytes, unsaved, never_accepted, unknown }`；不能删的写原因。`unsaved` 是没写进任何分支的文件：拿工作区和最后一次写进分支的提交比，从没写过的和基线比；不能看 `git status`，Agent 自己提交过的在那里显示“没有改动”。另外 `ProjectView` 带上目标数和定时目标数 | `storage.rs`；`lib.rs` `remove_workspace`；`tower_git` 的 `snapshot` 和 `changed_between`：先给工作区拍一份，再和那个提交比。`touched` 不行，没 `git add` 过的新文件写进了分支，它照样列出来 | 删除、清理、移除项目的对话框 | 不能做：先补这个再做清理 | 0（从没验收过的），9（其余） |
| B16 | 设置逐项存：`set_setting(key, value)`，只校验这一项；换引擎时后端把默认模型一起清空；`remote_token` 不收。项目的 `update_project` 每一项可缺：`null` 是没有改，文字项的空串才是清空。存的前后要做的照旧：打开手机页时生成口令、开关手机页、换语言重发、清掉模型列表、重新排队。`settings_defaults()` 给出默认值 | `settings_api.rs`；`tower-store/src/settings.rs`、`projects.rs` | 设置 | 整份保存，会盖掉别处刚改的 | 9 |
| B17 | 合同里“返工几次后换模型”能写成“不换”：`escalation_after_reworks` 写 0。`escalation_model` 空着时，模型和次数都跟着设置走。字段不变，旧合同缺省是 2，照旧读，不用升库 | `contract.rs` | 合同 | 空等于跟全局，写明 | 8 |
| B18 | “只改了格式”“只挪了位置”只信语法树，注释算内容；语法树不认得的只收行尾空格与空行，缩进变了不算 | `tower-core/src/review.rs` `classify_hunk_noise`；`tower-ast/src/moved.rs` | 改动 | 不能做：会藏掉真的改动 | 0 |
| B19 | 只写回几行：`write_lines(goal, path, pin, from, to, before, after)`，原文对不上就拒绝并带回现在的内容。比原文时不算行尾的 `\r`：界面拿到的行里没有它。写回走 0.9 的同一段；有截断的行（B35）不能直接改 | `edits.rs` | 直接改 | 不提供直接改 | 7 |
| B20 | 手机：`POST /api/resume`，只收你自己按下的、没有等你的卡的暂停；`GET /api/goal/<编号>` 只给首页那份摘要，和每条标准的编号、名称、标记、结果的字（观测到的写明是 Agent 跑的），不给整份 `GoalDetail`：里面有合同、路径、命令和声明；能回答什么改成白名单 | `remote.rs` | 手机页 | | 0（白名单），10（其余） |
| B21 | 流带编号、`snapshot()`、`detail_rev`，和 `Settings`、`Desk`、`Counts` 三种更新 | `api.rs`、`inner.rs`、`events.rs`；外壳 `src-tauri/src/lib.rs` | §5.4 | 不能做：其余都建在它上面 | 3 |
| B22 | 归档没验收的工作要明说：`archive(goal, unaccepted: true)` | `control.rs` | 归档 | 不能做：现在会丢东西 | 0 |
| B23 | 带句话的送达状态：排队、已送达、没送到；引擎读到后轨迹写“已看到”。结果写成 `injected` 的两个新 `channel`：`seen`、`refused`，不升库。下次开场不带被拒绝的；接着同一个会话时，也不带已看到的；换了新会话照样带，新会话里没有那句话。`EngineDescriptor.interjects`：引擎是下一步就读，还是说完一轮才读 | `control.rs` `steer`；`run/say.rs`、`run/events.rs`、`run/session.rs`；`extensions/tower-goal/acp.ts` | 带句话 | 只写“已发出” | 6 |
| B24 | `turn`、`since`、`words`、`cannot` | `judge/`；`summaries.rs` | 列表、答案、所有按钮 | 不能做 | 3 |
| B25 | `gate`，连同基线之后又有几个提交、有没有 Git 身份，都由 `Supervisor::goal()` 现查；“正在写进分支”按钮自己知道，不在里面 | `judge/gate.rs`；`actions.rs` `accept` 改为调用它 | 关口 | 不能做 | 7 |
| B26 | 主题、字号进设置（`Option`，没设过是 `None`）；窗口在 Rust 里创建，带初始化脚本和底色 | `view.rs` `Settings`；`src-tauri/src/lib.rs` | 第一帧；手机页跟随主题 | 深色底闪一下 | 4 |
| B27 | `set_menu_state(ids)`：菜单栏里哪些能点。每一项的句柄自己留着，Tauri 的 `Menu::get` 只找得到顶层；换语言会重建菜单，重建后照最近一次的再灰一遍 | `menu.rs` | 菜单栏 | 全部能点，点了写原因 | 4 |
| B28 | 点通知打开那件事：用插件已有的 `on_action`，每条通知带上事项编号。那件事不在快照里时，先看这次启动以来的 `Settled`，没有再用 `settled_item(id)` 从库里读它是怎么处理的 | `src-tauri` 的 `notify.rs`、`lib.rs`；`tower-store` 的 `inbox.rs` | 通知 | 沿用“两分钟内切回来就当你点了” | 5 |
| B29 | 已归档、已放弃的另外取：`history(query, before)`，一页 50 条，按 `state_since` 倒序，`before` 是上一页最后一个的编号；每条带归档前的状态。快照另取没结束的，`summaries()` 不动，清理磁盘和诊断包还要用它。发目标更新的那一处看状态：结束了的发 `Gone`，不发 `Goal`，不然清理、换语言时又会把它加回来。合同的前置目标、定时目标的上次结果，后端连标题和状态一起给 | `summaries.rs`、`api.rs`、`inner.rs` | 历史、`⌘K` | 全部放进快照 | 9 |
| B30 | 开始前看一眼：`before_start(project, goal?, contract) -> { errors, notes }`，合并现有的 `validate_contract`，另查依赖成环、标准在基线上过不过、有几个没提交的文件。只读，不跑：命令和项目测试命令相同的标准读 `test_check`，写明哪天、哪个提交；别的写“没有跑过”。错误的 `field` 写到格：`criteria.C1.command` | `goal_contract.rs`、`project_check.rs`、`run/dependencies.rs` | 合同的依据栏 | 只写项目测试命令的结果 | 8 |
| B31 | 定时目标没跑成时记下 `last_error { at, why, goal_id }`，跑成就清掉，`Counts` 数的就是它。算没跑成的：时间写法坏了、上次起到一半、建不成、批准不了、手动跑失败；占不到这一格的下一轮再试，不算。`why` 存种类和原文，读的时候按界面语言写成句子；草稿已经建了，就带上它的编号。定时目标能改：`update_scheduled_goal(id, input)`，合同和时间都行 | `schedule.rs`；`tower-store/src/schedule.rs`、`schema.rs` | 运维；概览页脚 | 不写原因、不计数；只能删了重建 | 3（记原因，和 B24 同一次升库），9（能改） |
| B32 | 提议带上批准不了的理由 `cannot: { why, rewrite } \| null`：像密钥、只对一个目标成立、来自外部内容或含可疑指令因而要先改成你的话。读的时候按界面语言算，不入库；`rewrite` 为真时，“批准”换成“改成我的话…”。批准变成 `approve_proposal(id, text, scope)`，用同一个函数拒绝；能换写到哪里；输入 `CONFIRM` 那条路去掉 | `learning.rs`；`tower-core/src/ops.rs` `MemoryProposal`；`docs/09` §9.3.3 | 学习 | 按了才知道被拒绝；写到哪里换不了 | 9 |
| B33 | 把你的一句话记进项目记忆：`remember(goal, text)`，只动记忆这一项，已经有的不重复 | `learning.rs`，和 B32 用同一个 `append_memory_line` | 轨迹 | 不提供：界面整份写回项目设置，会盖掉别处刚改的 | 6 |
| B34 | GitHub 的检查补上两个值：没跑（`SKIPPED`、`NEUTRAL`，现在算进“过了”）；读不到（现在留着上次的数，不说）。另给“分支比 PR 新”：多取一个 `headRefOid` 和本地分支比；`branch_pushed` 记下推的是哪个提交，没带 PR 地址的也更新 `goals.pr`，不然推完一分钟里还写着旧话。新字段都有缺省值，旧库照读；“读不到”只记在内存里。哪些结论算没过只写一处：`send_ci_failures` 今天另有一份，漏了 `ACTION_REQUIRED`，卡上写它没过，发给 Agent 的却是空的 | `view.rs` `PrStatus`、`PrView`；`event.rs`；`tower-store` 的 `events.rs`；`pr.rs` `parse_pr_status`、`send_ci_failures`、`check_pr` | 行、答案 | 不能做：没跑的会说成过了 | 3 |
| B35 | 一行藏了多少字：`DiffLine.cut`。`text` 只放前 2,000 个字，“还有 n 字没有显示”由界面写 | `text.rs` `shown_line`；`view.rs`；`edits.rs` | 改动 | 那句话混在代码里，复制会带走，也认不出哪行被截断 | 7 |
| B36 | `DiffFile.head`：Git 写在一个文件前面的 `old mode`、`new mode`、`similarity`、`index` 几行 | `tower-git/src/diff.rs`；`view.rs` | 看过的指纹 | 二进制、只改名、只改权限的，内容变了也认不出 | 7 |
| B37 | `GoalDetail.conflicts`：已验收、还没合入时，会和基线冲突的文件，由 `Supervisor::goal()` 现算 | `git.merge_conflicts` 已有 | 验收以后 | 不写。现在只在轨迹里有一句 | 7 |
| B38 | 磁盘还剩多少 `StorageInventory.free`；引擎的版本 `EngineDescriptor.version` | `desk.rs`；`crates/tower-core/src/ops.rs` | 运维、首次运行 | 不写。剩余空间今天算了，没有带出来 | 9 |
| B39 | 顶栏例外位缺的两样。`desk.quiet { until, daily, held, top }`：到几点、是不是每天的时段、压着几件、最急那件的短句；件数和安静时段结束时推送里说的用同一个过滤（`quiet_digest`）。`desk.update { version }`：启动后查一次新版本，之后每天一次，没有公钥的版本不查 | `inner.rs`、`desk.rs`；`src-tauri/src/updater.rs` | 顶栏 | 只写到几点；不提醒有新版本 | 4 |
| B40 | `TraceEntry.words`：占一行的每种事件，动词和对象由 Rust 写好，两种语言。今天只有 8 种有，其余由界面拼 | `crates/tower-core/src/briefing.rs`、`i18n.rs` | 速览的最近动静；轨迹 | 界面自己拼 | 5 |
| B41 | 轨迹按类取：`trace(goal, before, limit, only?)`，`only` 是异常、Tower 交代的、决定与说法、工具、事实之一；每条带上自己属于哪几类 `TraceEntry.kinds`。分类从界面的 `matches` 搬到 `tower-core`，写成没有通配分支的 `match` | `trace.rs`（新）；`tower-store` 的 `events.rs` | 轨迹的“只看一种” | 只筛手里那几页，写明是哪几页 | 6 |

几处要说明的：

- **B24 的 `since`** 要一个新列 `state_since`，在 `tower-store` 记 `state_changed` 的那一处写，**换了组才写**：草稿、就绪是一组；运行、自称完成、验证、退出造成的暂停是一组；已验收、已合入是一组；归档、放弃时也写，历史按它排。每换一次状态都写的话，返工一轮、退出再开，行就掉到组尾。旧数据照同一条规则从 `state_changed` 里找最后一次换组的时间，一次都没换过的用 `created_at`。“需要你”不用它，用最早一件没推迟的事的时间，答完就回到原来的位置。不能用 `updated_at`，那个每次读写文件都变。
- **B26**：`tauri.conf.json` 里的窗口设 `create: false`，在 `setup` 最前面用 `tower_store::ReadPool` 只读地取设置（读不到就用默认值），`WebviewWindowBuilder::from_config(…).initialization_script(…).visible(false).build()`，问 `window.theme()` 系统此刻是深是浅，设好底色再 `show()`，然后才 `Supervisor::start`。初始化脚本在 HTML 解析之前跑，把主题、字号、语言、地址写到 `window.__TOWER__`；主题跟随系统时，`data-theme` 由它用 `matchMedia` 定。
- **B28** 在 macOS 上能收到点击（插件 2.6 起），但只认得这次启动以后自己发的：退出以后再点，系统只把 Tower 打开。已经送达的撤不回来，所以正文只写事实。每条等着被点的通知占一个线程，主线程上还有一个 0.5 秒的定时器：积了十几条时量一次 `webview idle`，超过 1% 就设一个上限。线程发出去就收不回来，所以只能在发之前数：满了的照旧发，只是点了不直达。
- **摘要变大**：`words` 与 `cannot` 让每条约多 1–2 KB。50 个目标的快照约 150 KB，本机传输不是问题；手机页走局域网，也可以接受。

## 5.10 样式

一个入口 `styles/app.css`，第一行固定层的次序。`old` 只在过渡期间有，旧文件删完就去掉：

```css
@layer reset, tokens, base, old, kit, parts, sheets;
```

- 每个文件只写进自己那一层，所以谁覆盖谁由层决定，不靠选择器更长，也就不需要 `!important`。现有的 43 处在旧文件删掉时一起清掉，新文件里不许有。
- 旧文件整体放进 `old`，只有一样例外：`base.css` 里写在元素上的规则（`body`、`h1`、`button`……）搬进 `reset` 与 `base`，全应用只留这一份。写在类上的 22 条和给所有元素停动画的那一块留在文件末尾，包进 `@layer old { … }`，排在 `old` 的最前面；`code, pre, samp, kbd, .mono, .hint` 那样混着写的，按元素和类拆成两条。
- `old` 排在 `base` **后面**：排在前面的话，一条 `button { … }` 就会压过旧页面的每一个类。照这样在临时副本里分过一次（2026-12-25）：71 张截图逐字节相同，样式 gzip 后只多 61 字节。
- `!important` 在层之间是**反过来**的：旧层里的会压过新层。43 处里只有两条规则碰得到新页面：给所有元素停掉动画的减少动效，和 `[hidden] { display: none }`。现有的用例靠着它们，所以留到 11.1 再删：那时动效改成下面的写法，而新页面从不写 `hidden` 属性，要藏的就不画（`<Show>`）。
- 一个类只在一个文件里定义。命名用原型里的词：`strip`、`cell`、`ticks`、`card`、`cmd`、`out`、`lines`、`gate`。状态写成属性（`aria-selected`、`data-state`），不写成 `is-xxx` 类。
- 容器只有三个：`fleet`、`sheet`、`diff`。**不给重复的行或卡片各设一个容器**：OpenClaw 这样做过，打开一个页面要 2,555 ms，去掉以后 963 ms。
- 应用的根元素上不写 `:last-child`、`:nth-*` 这类随兄弟变化的选择器；浮层挂在一个一直都在的空元素里。Amp 在页面源码里写明了原因：浮层加到 `<body>` 末尾会改变根元素的 `:last-child`，WebKit 每次开关浮层都把整个应用的样式重算一遍，要几十毫秒。
- 会频繁变化的元素上不写相邻的 `:has()`：OpenClaw 量过，去掉以后滚动时每帧从 58.5 ms 降到 29 ms。
- 减少动效用 `transition-property: none` 加在六处有动作的零件上，不用通配选择器给所有元素改时长（OpenClaw 换一次页因此从 386 ms 降到 243 ms）。
- 没有 `infinite` 动画、`backdrop-filter`、`will-change`。
- 不用多栏排版（`columns`）：原型的零件表起初这样排，WebKit 把转圈画到了别处，开关和键帽干脆没画。要分栏就用网格，一栏一个元素。
- `overflow-anchor: none` 只写在自己补滚动位置的容器上（§5.8），不写成 `* { … }`：别的地方，新系统自己会补是好事。
- 构建目标仍是 `safari16`：Lightning CSS 会把嵌套展平，把 `light-dark()` 降级；容器查询和 `@layer` 原样输出。

原型的 `tokens.css` 与 `ui.css` 合起来 gzip 后 9,536 字节，覆盖了全部页面；现在的样式是 26,226。

## 5.11 文字

- **关于一个目标的句子在 Rust 里**（`i18n.rs`、`judge/`、`briefing.rs`）：状态、理由、答案、拒绝，卡上的问话和后果，轨迹的每一行。桌面、手机、通知、提交说明因此同一个说法。
- **控件和页面的字在 `locales/`**：标题、按钮、说明、空状态。两种语言的键由类型检查保证一样多；`plugins/localeKeys.ts` 在打包时让两种语言共用一份键的清单，键名不各存一遍，照旧。用不到的键它不管，靠换页时一起删。
- 原型里的每句 `Z("中文", "English")` 就是定稿，搬的时候不改写。
- 语言切换立即生效：后端把所有摘要重发一遍（现在已经这样做），界面不重新加载。
- 界面里不拼句子。要拼的都在 Rust 或在带参数的文案函数里，两种语言各写整句。

## 5.12 预算

### 体积（gzip 后的字节，`tools/bundle-budget.sh`）

| 项 | 现在 | 上限 | 做完以后 |
|---|---|---|---|
| 启动脚本 | 55,829 | 65,536 | 上限不变 |
| 目标页 | 11,522 | 12,288 | 上限不变 |
| 按需加载合计 | 106,946 | 110,592 | 上限不变 |
| 全部脚本 | 162,775 | 163,840 | 旧页面删完后收紧到 153,600 |
| 语法高亮 worker | 198,406 | 262,144 | 不变 |
| 样式 | 26,226 | 没有 | 新设 16,384 |

每一步都是“换掉一页、删掉旧的”，所以合计不会因为两套并存而超。启动只包含桌子、速览、决定卡和命令表。其余分两块按需加载：目标页一块；别的都由 `rest.ts` 转出，合成一块，共用一部 gzip 字典。预算脚本按文件名认目标页那一块，6.6 改名时一起改。

### 快慢

都在打包好的产物上量，不在开发服务器上量。`webview` 是真窗口的量具 `tools/webview/run.sh`（1.6），引号里是它打印的名字。它先量照计划写法做的样例页；换掉哪一页，就在那个 PR 里接上真的页面：列表 4.7，轨迹 6.4，改动 7.1。

| 场面 | 上限 | 谁量 |
|---|---|---|
| 50 个目标，打开到能用 | 比种子数据的 4 个目标多 750 ms | `e2e/perf.spec.ts`，现有的 |
| 列表首屏；开、关、换一张纸 | 150 ms | `webview list`：`firstPaint`、`openSheet.max`、`closeSheet.max` |
| 一个目标更新 | 别的行 0 处 DOM 变化（用 `MutationObserver` 数） | `webview list`：`update.otherRows` |
| 按下任何东西到画面有变化 | 100 ms；超过 200 ms 算缺陷 | `webview list`，4.7 起 |
| 6,000 行的改动 | 首屏 150 ms；挂着的行 ≤ 1,500；从头滚到尾没有一帧空白，超过 50 ms 的帧不到 1% | `webview diff`：`firstPaint`、`mountedMax`、`blankFrames`、`frames.over50 / frames.n` |
| 量过高度后的补偿 | 眼前的行位移 < 1 px | `webview diff`、`webview trace`：`movedPx` |
| 每秒 30 条轨迹 | 主线程占用 < 20% | `webview trace`：`pageCpuPercent`，整个页面进程的，主线程只会更少 |
| 没有事发生、窗口在前台 | 每秒不超过一次重画，且只有写着“多久”的格。从外面量不到重画，用 CPU 代替：页面进程和画图进程各不超过 1% | `webview idle`：`pageCpuPercent`、`gpuCpuPercent` |
| 窗口在后台 | 0 | `clock.ts` 的单元测试：藏起来以后时钟不走（3.1） |
| 单行的中文 | 没有一个被截断，写明用省略号的和渐隐的标题除外；400、500、600 三种字重同宽 | `webview text`；同宽那一项 2.3 加 |

## 5.13 测试

| 层 | 测什么 | 用什么 |
|---|---|---|
| 判断 | §5.6 的七条定律，全部组合 | `cargo test`，`tower-core` |
| 拒绝与执行一致 | 对每个状态：`refuse` 说能做的，命令真的做成；说不能的，命令以同一句话拒绝 | `tower-supervisor` 的集成测试 |
| 数据 | 漏号、重号、快照与更新抢先后、取失败、换键时的旧结果 | `vitest`，假的 `invoke` 与 `listen` |
| 规则 | `order`、`hold`、`verdict`、`fold`、决定卡的状态机 | `vitest`，真值表 |
| 页面 | [`4-pages.md`](4-pages.md) 每页的验收条目，一条一个用例，标题以它的名字开头（`fleet-2: …`） | Playwright 的 WebKit |
| 零件的样子 | 零件页与二十三种卡，中英 × 深浅 | 同上，截图，阈值 0.02。基准图只在 CI 上生成：本机不比（`ignoreSnapshots`），第一次从 CI 的产物里取出来提交 |
| 真窗口 | 中文标签宽度、长改动的滚动、内存、闲置的 CPU | 1.6 的量具，一个小 Swift 程序开真的 WKWebView；每个阶段结束时跑 |
| 输入法 | 拼音、日文假名在每个输入框里组字、确认、取消 | 人在真的应用里试一遍；自动化模拟不出系统输入法 |

写法：

- **用角色和名字找元素**，不用类名。现在有 859 处用类名，占 `.locator()` 的 86%，重做会让它们全部作废。
- 定位写在一处：每张纸一个模块（`e2e/pages/goal.ts`），用例里只有动作和断言。以后再改结构，只改这个模块。
- 假后端要严：没有实现的命令报错，正在跑的用例随之失败，界面把错误吞掉也一样；同一个事件能有多个监听者；每次返回新的对象（1.1）；流带编号，和真的一样（3.1）。
- 断言**后端收到了什么**，不只断言画面。
- 不用固定的等待。`e2e/tauri.ts` 的 `settled()` 等到没有请求在路上、worker 没有欠着的答案、图片都已解码、动画都已放完。
- 页面抛了错、控制台有警告或错误，用例算失败（1.1 起）。现在跑一遍整套，控制台一条也没有；抛错的只有两种：离开一页时还没下载完的模块，和一条故意弄坏 worker 的用例。
- 一个哨兵用例证明“后端更新 → 画面变化”这条路是通的，免得其余用例一起空转。

## 5.14 手机页

- 仍是一个由 Rust 编译进去的 HTML 文件，不引外部资源，策略头不变。Rust 的包必须在没有 Node 的机器上编译，所以**不走 Vite**：

```rust
const PAGE: &str = concat!(
    include_str!("remote/head.html"), "<style>",
    include_str!("../../../apps/desktop/src/styles/tokens.css"), include_str!("remote/page.css"),
    "</style><script>const GLYPHS=", include_str!("../../../apps/desktop/src/kit/glyphs.json"), ";",
    include_str!("remote/page.js"), "</script>", include_str!("remote/tail.html"));
```

- 令牌和字形因此只有一份源文件，不再靠测试比对三份副本。`glyphs.json` 是一个对象：名字 → 边长（生命周期字形画在 10×10 里，其余 16×16）和里面那段 SVG；桌面的 `Glyph.tsx` 和手机的脚本都只在外面套一个 `<svg>`。
- `tokens.css` 用 `[data-theme]` 选择主题，所以 `head.html` 里有一小段脚本，放在 `<style>` 前面，在画第一帧之前写上它：先按手机自己的深浅写，收到状态后按里面的 `theme` 改；`theme` 是“跟随系统”时，跟的是手机的系统。
- `#` 后面有两种东西：整整 64 位十六进制的是配对的令牌，存下来再从地址里去掉；`#/` 开头的是页面（`#/G-0047`）。今天的页面把 `#` 后面的任何字都当令牌存，照旧写的话，打开一个目标就会把配对冲掉。
- 数据是 `Snapshot` 的一个子集，走现有的 SSE，带同样的 `rev`。句子、选项、标记、不能做的理由都已经在里面，页面只画。每次收到的是整份状态，编号会跳，所以只认“比手里的大”，不查漏号。状态里带着最近几分钟处理掉的事：锁屏、断网以后再连上，“已在电脑上回答”才写得出来。
- 能做什么由 `remote.rs` 的白名单决定：`answerable(choice) -> bool`，写成没有通配分支的 `match`，新加的 `Choice` 不想清楚就编译不过。桌面和手机调用同一个 `refuse`，手机再多过一道白名单。没带选项、只有字的回答，除了提问、扩展的输入框和“可能卡住”的那句话，一律不收：今天在暂停的卡上只写字，会绕过选项直接继续。
- 页面脚本保持手写的普通 JavaScript，不超过 700 行。

## 5.15 旧文件去哪

“删”都是在新的那一份上线的同一个 PR 里删；还有别的旧页面在借用的几个晚一点，日期在 [`6-plan.md`](6-plan.md) §6.17 的表里。没有 `v2`、`_new`、开关。

### 组件与页面

| 旧 | 去向 |
|---|---|
| `main.tsx` | 留下。`lib/` 搬家时改引用；监视全页输入框的那一段在 4.2 删掉 |
| `App.tsx`、`components/Chrome.tsx` | `shell/App.tsx`、`shell/TopBar.tsx` |
| `views/Overview.tsx`、`views/Inbox.tsx`、`components/Sidebar.tsx`、`components/GoalRow.tsx`、`components/TelemetryStrip.tsx` | `shell/Fleet.tsx`、`FleetRow.tsx`；旧的全删 |
| `components/PeekDrawer.tsx` | 速览就是 `sheets/goal/` 的窄态；删 |
| `components/DecisionCard.tsx` | `parts/Decision/` |
| `views/GoalPage.tsx`、`views/goal/GoalBlocks.tsx`、`views/goal/GoalActions.tsx`、`views/goal/ContractRail.tsx`、`views/goal/ext.ts` | `sheets/goal/` |
| `views/goal/CriterionRow.tsx`、`components/Honesty.tsx`、`components/HonestyCore.tsx`、`components/ProvenanceFrame.tsx` | `parts/Evidence.tsx`、`kit/Matrix.tsx`、`kit/Ticks.tsx`、`kit/Output.tsx` |
| `components/Trace.tsx`、`components/Live.tsx` | `parts/Trace/`；活动行并进 `kit/Words.tsx` |
| `views/goal/SteerBox.tsx` | `parts/Say.tsx`；收图的三个函数进 `parts/Attach.tsx`，合同页也用 |
| `components/Look.tsx`、`components/LookSteps.tsx`、`lib/lookSteps.ts` | `parts/Look.tsx`；步骤编辑归 `sheets/contract/` |
| `views/Review.tsx`、`views/review/panels.tsx`、`views/review/sidebar.tsx`、`views/review/Timeline.tsx`、`views/review/notes.tsx`、`views/review/types.ts` | `sheets/review/` |
| `views/review/FileDiff.tsx`、`views/review/VirtualBody.tsx`、`views/review/diffSelect.ts`、`views/review/fitStats.ts` | `parts/Diff/` |
| `views/ContractEditor.tsx`、`components/ContractSkeleton.tsx`、`views/goal/HoldoutDrafts.tsx` | `sheets/contract/` |
| `views/Learning.tsx`、`views/Operations.tsx`、`views/Settings.tsx`、`views/SettingsIndex.tsx`、`views/Welcome.tsx`、`components/Demo.tsx`、`components/TestCheck.tsx` | `sheets/` 下同名的目录 |
| `components/GitIdentity.tsx` | `parts/Identity.tsx`：评审、设置、首次运行都用 |
| `components/Palette.tsx`、`components/ShortcutSheet.tsx`、`components/Activity.tsx` | `floats/` |
| `components/Pr.tsx` | 并进 `sheets/goal/` 的答案 |
| `components/Glyph.tsx` | `kit/Glyph.tsx`，路径数据搬到 `glyphs.json` |
| `components/ui.tsx`、`components/Console.tsx` | 拆进 `kit/`；`ui.tsx` 里只有旧页面用的 `Overlay`、`trapTab`、`Section`、`ClauseHead` 先搬进 `components/old.tsx`，9.4 删；`Console.tsx` 里的表格与分区抬头等学习、运维两页换完再删 |

### 工具模块

每个模块的单元测试在同一个 PR 里跟着搬、跟着删。`gen/`、`virtual.d.ts` 不动；`test/setup.ts` 只改引用（3.7）。

| 旧 | 去向 | 在哪个 PR |
|---|---|---|
| `lib/store.ts` | 拆成 `data/store.ts`、`clock.ts`、`solid.ts`；`cell.ts`、`send.ts` 随后加 | 3.1、3.3 |
| `lib/api.ts` | `data/api.ts` | 3.1 |
| `lib/labels.ts`、`lib/discounted.ts`、`lib/format.ts` | 拆开，见下面一张表 | 3.7 |
| `lib/i18n.ts`、`lib/locales/*` | `locales/`；键随页面一起换 | 3.7 |
| `lib/keys.ts`、`lib/menu.ts`、`lib/layers.ts` | `commands/` | 4.1 |
| `lib/autogrow.ts` | 并进 `kit/Field.tsx`，由输入框自己用，不再由 `main.tsx` 监视全页 | 4.2 |
| `lib/native.ts` | 系统菜单并进 `kit/Menu.tsx`，确认并进 `floats/Confirm.tsx` | 4.3 |
| `lib/fuzzy.ts`、`lib/pinyin.ts` | `rules/search.ts`、`rules/pinyin.ts` | 4.3 |
| `lib/recent.ts` | 并进 `data/prefs.ts` | 4.3 |
| `lib/theme.ts`、`public/theme-boot.js` | 设置【B26】；删 | 4.4 |
| `lib/nav.ts`、`lib/reviewQueue.ts`、`lib/prewarm.ts` | `data/route.ts`、`lazy.ts` | 4.5 |
| `lib/flip.ts`、`lib/linger.ts` | 删：对应的画法没有了 | 4.7、5.3 |
| `lib/refit.ts` | 删：放不下的由容器查询收起，不再量宽 | 6.4，最后一个用它的是活动行 |
| `lib/diffview.ts`、`lib/worddiff.ts` | `parts/Diff/blocks.ts` | 7.1 |
| `lib/highlight.ts`、`lib/highlight.worker.ts` | `parts/Diff/` | 7.1 |
| `lib/virtualDiff.ts`、`lib/motion.ts` | 删：位置交给浏览器（§5.8）；动作都是 CSS | 7.1 |
| `lib/filetree.ts` | 删 | 7.3 |
| `lib/reviewState.ts` | `data/drafts.ts`、`rules/seen.ts` | 7.5 |
| `lib/suggest.ts` | 删 | 7.7 |
| `lib/lookSteps.ts` | `sheets/contract/` | 8.2 |
| `lib/cron.ts` | `sheets/operations/` | 9.3 |

3.7 拆开的三个文件，逐个导出的去处：

| 导出 | 去处 |
|---|---|
| `engineLabel`、`engineTrustTier`、`effectiveEngine`、`modelsFor`、`hasIssue`、`envIssueLabel`、`envGauges`、`installHint` | `parts/engines.ts`，在 3.7 建 |
| `isBlocking` | `rules/things.ts` |
| `ranMs`、`ago`、`duration`、`clock`、`dayClock`、`sameMinute` | `rules/time.ts` |
| `spent`、`usd`、`usdLimit`、`bytes`、`count`、`short` | `rules/number.ts` |
| `optionTone`、`approves` | 并进唯一用它们的 `DecisionCard.tsx` |
| `stateLabel`、`pauseLabel`、`runPurposeLabel`、`runOutcomeLabel` | `locales/`：旧的轨迹和目标页还要用 |
| 其余的，和整个 `discounted.ts` | 不搬，改读 `turn`、`marks`、`words`、`silent_since` |

### 样式

现在的 16 个文件按层并成 `tokens`、`base`、`kit`、`parts` 与每张纸一个，入口仍是 `styles/app.css`。第 2 阶段先把旧文件放进 `old` 层、把元素规则搬出来（§5.10），再只换令牌的值；之后每换一页，删掉它用的那几段：`controls` 随 4.2，`layers` 随 4.3，`board`、`shell`、`overview` 随 4.7，`decisions` 随 5.3，`goal`、`grammar` 里目标页自己的随 6.6，评审借着的随 7.8，合同借着的随 8.2，`review`、`review-panes` 随 7.8，`editor` 里合同的随 8.2，设置和首次运行的随 9.4、9.5，`console`、`workbenches` 随第 9 阶段最后换的那一页。最后一张旧页面删掉时，`styles/app/`、`console.css`、`workbenches.css` 应该已经是空的。

一份里常有几段是别的旧页面在用：`Settings.tsx` 用着 `shell` 里的 `gauge`，`Console.tsx` 用着 `board` 里的 `overview-filter`。删之前先把这几段搬进 `workbenches.css`，它最后才删。
