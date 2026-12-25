// 原型数据。字段含义与 src/gen 的类型对应：tk = 每条标准的证据（CriterionView），turn = 轮到谁。
const P = new URLSearchParams(location.search);
const LANG = P.get("lang") || "zh-CN";
const Z = (zh, en) => (LANG === "en" ? en : zh);
document.documentElement.lang = LANG;
document.documentElement.dataset.theme = P.get("theme") || (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");

const GROUPS = [
  ["you", Z("需要你", "Needs you")],
  ["review", Z("待评审", "To review")],
  ["going", Z("进行中", "In progress")],
  ["later", Z("未开始", "Not started")],
  ["held", Z("已暂停", "Paused")],
  ["done", Z("已验收", "Accepted")],
];
const GOALS = [
  { id: "G-0041", turn: "you", st: "paused", t: Z("结算页偶发变慢，查清原因", "Find out why checkout is slow"), slim: Z("处理：保留测试没过", "Resolve: held-out tests"), wait: Z("1 小时", "1h"), now: Z("处理：保留测试没有通过，Agent 看不到它们", "Resolve: held-out tests failed; the agent cannot see them"), sub: Z("没过：rounds half up、applies tax once", "Failing: rounds half up, applies tax once"), tk: "xvh", chg: [48, 12], usd: [1.84, 5], age: Z("等了 1 小时", "1h waiting"), prj: "shop", eng: "Pi" },
  { id: "G-0044", turn: "you", st: "running", unread: 1, t: Z("给订单导出加上时区选择", "Add a time zone to order export"), slim: Z("回答：按谁的时区导出？", "Answer: whose time zone?"), wait: Z("12 分", "12m"), now: Z("回答：导出的时间按店铺时区，还是按下单人的时区？", "Answer: export in the shop's time zone, or the buyer's?"), sub: Z("店铺时区 / 下单人的时区 / 两列都导出", "Shop's zone / buyer's zone / both columns"), tk: "oo.h", chg: [31, 4], usd: [0.62, 5], age: Z("等了 12 分", "12m waiting"), prj: "shop", eng: "Claude Code" },
  { id: "G-0046", turn: "you", st: "running", unread: 1, t: Z("把构建换成 pnpm 11", "Move the build to pnpm 11"), slim: Z("批准：", "Approve: ") + "curl … | sh", wait: Z("2 分", "2m"), now: Z("批准：下载并执行脚本", "Approve: download and run a script"), tg: "curl … | sh", sub: Z("在沙箱里跑；合同允许联网", "Runs in the sandbox; the contract allows the network"), tk: "o..", chg: [18, 9], usd: [0.21, 5], age: Z("等了 2 分", "2m waiting"), prj: "api", eng: "Codex" },
  { id: "G-0039", turn: "review", st: "verified", t: Z("登录失败时说明原因", "Say why a sign-in failed"), slim: Z("已验证，26 分", "Verified, 26m"), now: Z("先看", "Look first at"), tg: "session.ts", tail: Z("涉及认证、支付或权限", "touches auth, payments or permissions"), sub: Z("9 个文件，3 组改动", "9 files in 3 groups"), tk: "vvvvh", chg: [212, 64], usd: [1.52, 5], age: Z("26 分前", "26m ago"), prj: "api", eng: "Pi" },
  { id: "G-0040", turn: "review", st: "qualified", unread: 1, t: Z("退款流水按月归档", "Archive refunds by month"), slim: Z("已验证（有保留），20 分", "Verified with caveats, 20m"), now: Z("有保留：C1 重跑后才通过", "Caveat: C1 passed only on a rerun"), sub: Z("3 个文件，2 组改动", "3 files in 2 groups"), tk: "qv", chg: [88, 21], usd: [0.73, 5], age: Z("20 分前", "20m ago"), prj: "shop", eng: "Pi" },
  { id: "G-0045", turn: "going", st: "running", t: Z("把折扣规则对齐到产品文档", "Align discount rules with the product doc"), slim: Z("编辑 discount.ts", "Editing discount.ts"), now: Z("编辑", "Editing"), tg: "src/pricing/discount.ts", sub: Z("第 2 次运行", "run 2"), tk: "oo.", chg: [126, 30], usd: [0.97, 5], age: Z("8 秒前", "8s ago"), prj: "shop", eng: "Claude Code" },
  { id: "G-0047", turn: "going", st: "running", t: Z("升级到 Node 24", "Upgrade to Node 24"), slim: Z("执行 pnpm test", "Running pnpm test"), now: Z("执行", "Running"), tg: "pnpm test --filter api", sub: Z("已跑 3 分 12 秒", "for 3m 12s"), tk: ".o..h", chg: [402, 377], usd: [4.62, 5], age: Z("3 分前", "3m ago"), prj: "api", eng: "Pi" },
  { id: "G-0043", turn: "going", st: "running", quiet: 1, t: Z("搜索结果支持拼音", "Search results by pinyin"), slim: Z("沉默 6 分", "Silent for 6m"), now: Z("沉默 6 分", "Silent for 6m"), sub: Z("最后读了 search/index.ts", "last read search/index.ts"), tk: "..h", chg: [0, 0], usd: [0.18, 5], age: Z("6 分前", "6m ago"), prj: "shop", eng: "Pi" },
  { id: "G-0042", turn: "going", st: "verifying", t: Z("修正购物车总价", "Fix the cart total"), slim: Z("验证中 2/3", "Verifying 2/3"), now: Z("在干净检出里跑 C2", "Running C2 in a clean checkout"), sub: Z("第 2 / 3 条", "2 of 3"), tk: "voo", chg: [9, 3], usd: [0.44, 5], age: Z("38 秒前", "38s ago"), prj: "shop", eng: "Pi" },
  { id: "G-0048", turn: "later", st: "ready", t: Z("重写邮件模板", "Rewrite the email templates"), slim: Z("等 G-0045 验收", "Waits for G-0045"), now: Z("等 G-0045 验收后开始", "Starts once G-0045 is accepted"), sub: "", tk: "...h", chg: [0, 0], usd: [0, 5], age: Z("3 小时前", "3h ago"), prj: "shop", eng: "Pi" },
  { id: "G-0049", turn: "later", st: "draft", t: Z("发票支持红冲", "Support credit notes on invoices"), slim: Z("草稿", "Draft"), now: Z("草稿，还没开始", "Draft, not started"), sub: "", tk: "h", chg: [0, 0], usd: [0, 5], age: Z("1 小时前", "1h ago"), prj: "shop", eng: "Pi" },
  { id: "G-0038", turn: "held", st: "paused", t: Z("图片改成构建时压缩", "Compress images at build time"), slim: Z("你在 11:05 暂停", "You paused it at 11:05"), now: Z("你在 11:05 暂停", "You paused it at 11:05"), sub: Z("停在第 1 次运行", "during run 1"), tk: "o..", chg: [37, 2], usd: [0.35, 5], age: Z("3 小时前", "3h ago"), prj: "shop", eng: "Pi" },
  { id: "G-0036", turn: "done", st: "accepted", t: Z("给库存接口加缓存", "Cache the stock endpoint"), slim: Z("和 main 有冲突", "Conflicts with main"), now: Z("和 main 有冲突", "Conflicts with main"), sub: "tower/G-0036", tk: "vvv", chg: [74, 8], usd: [0.58, 5], age: Z("昨天 17:42", "yesterday 17:42"), prj: "shop", eng: "Pi" },
  { id: "G-0037", turn: "done", st: "accepted", t: Z("修正日期选择器", "Fix the date picker"), slim: Z("合并队列第 2 个", "2nd in the merge queue"), now: Z("合并队列第 2 个", "2nd in the merge queue"), sub: "tower/G-0037", tk: "vv", chg: [22, 9], usd: [0.31, 5], age: Z("昨天 18:05", "yesterday 18:05"), prj: "shop", eng: "Pi" },
];
// 你推迟的事：不在“需要你”里计数，只在这一组末尾留一行
const LATER = { n: 1, at: "15:00" };
const QUIET = P.has("quiet"), EMPTY = P.has("empty"), OFFLINE = P.has("offline");
const goals = () => (EMPTY ? [] : QUIET ? GOALS.filter((g) => g.turn !== "you") : GOALS);
const goal = (id) => GOALS.find((g) => g.id === id);

// 一行 = 编号、标准、命令、改动前、观测、已验证、用时。结果的取值见 kit.js 的 M
const CRITERIA = {
  "G-0039": [
    ["C1", Z("登录测试通过", "Sign-in tests pass"), "pnpm test auth", "ok", "seen", "pass", "8.2 s"],
    ["C2", Z("失败原因逐一覆盖", "Every failure reason covered"), "node --test test/reasons", "no", "seen", "pass", "1.4 s"],
    ["C3", Z("类型检查", "Type check"), "tsc --noEmit", "ok", "seen", "pass", "3.1 s"],
    ["C4", Z("不泄露账号是否存在", "Never reveals whether an account exists"), "node --test test/enumeration", "no", "", "pass", "0.9 s"],
    ["C5", Z("登录页的错误文案看起来对", "The sign-in error reads right"), "/login", "", "", "you", Z("等你看", "for you")],
  ],
  "G-0040": [
    ["C1", Z("归档测试通过", "Archive tests pass"), "pnpm test refund", "ok", "seen", "qual", "2.3 s"],
    ["C2", Z("同一个月重跑不会重复", "Running a month twice adds nothing"), "node --test test/refund-twice", "no", "seen", "pass", "0.6 s"],
  ],
  "G-0041": [
    ["C1", Z("结算接口测试通过", "Checkout API tests pass"), "pnpm test checkout", "ok", "seen", "fail", "1.2 s"],
    ["C2", Z("P95 低于 300 毫秒", "P95 under 300 ms"), "node bench/checkout.mjs", "no", "seen", "pass", "41 s"],
    ["C3", Z("手动下一单核对", "Place one order by hand"), "", "", "", "you", Z("等你勾选", "for you")],
  ],
  "G-0042": [
    ["C1", Z("合计的测试通过", "Total tests pass"), "pnpm test cart", "no", "seen", "pass", "0.7 s"],
    ["C2", Z("折扣叠加的顺序正确", "Discounts stack in the right order"), "node --test test/stacking", "no", "seen", "now", "38 s"],
    ["C3", Z("类型检查", "Type check"), "tsc --noEmit", "ok", "seen", "", ""],
  ],
  "G-0043": [
    ["C1", Z("搜索测试通过", "Search tests pass"), "pnpm test search", "ok", "", "", ""],
    ["C2", Z("30 个拼音样例都命中", "All 30 pinyin samples match"), "node --test test/pinyin", "no", "", "", ""],
    ["C3", Z("边打字边出结果，看起来顺", "Results feel smooth while typing"), "/search", "", "", "you", ""],
  ],
  "G-0044": [
    ["C1", Z("导出测试通过", "Export tests pass"), "pnpm test export", "ok", "seen", "", ""],
    ["C2", Z("时区换算正确", "Zones convert correctly"), "node --test test/zones", "no", "seen", "", ""],
    ["C3", Z("旧文件格式不变", "Old file format unchanged"), "node scripts/diff-export.mjs", "ok", "", "", ""],
    ["C4", Z("表头文案看起来对", "The header reads right"), "", "", "", "you", ""],
  ],
  "G-0045": [
    ["C1", Z("定价测试通过", "Pricing tests pass"), "pnpm test pricing", "ok", "seen", "", ""],
    ["C2", Z("文档里的 12 个例子都对得上", "All 12 examples in the doc match"), "node --test test/doc-examples", "no", "seen", "", ""],
    ["C3", Z("类型检查", "Type check"), "tsc --noEmit", "ok", "", "", ""],
  ],
  "G-0046": [
    ["C1", Z("安装与构建通过", "Install and build pass"), "pnpm install && pnpm build", "ok", "seen", "", ""],
    ["C2", Z("锁文件没有漂移", "Lockfile does not drift"), "pnpm install --frozen-lockfile", "no", "", "", ""],
    ["C3", Z("CI 脚本不再用 npm", "CI scripts stop using npm"), "node scripts/no-npm.mjs", "no", "", "", ""],
  ],
  "G-0047": [
    ["C1", Z("api 包测试通过", "The api package tests pass"), "pnpm test --filter api", "ok", "", "", ""],
    ["C2", Z("web 包测试通过", "The web package tests pass"), "pnpm test --filter web", "ok", "seen", "", ""],
    ["C3", Z("engines 字段全部更新", "Every engines field updated"), "node scripts/engines.mjs", "no", "", "", ""],
    ["C4", Z("CI 用 Node 24", "CI runs on Node 24"), "rg 'node-version: 24' .github", "no", "", "", ""],
    ["C5", Z("本地开发服务器能启动", "The dev server starts"), "", "", "", "you", ""],
  ],
  "G-0048": [
    ["C1", Z("邮件快照测试通过", "Email snapshot tests pass"), "pnpm test mail", "", "", "", ""],
    ["C2", Z("四封邮件的文案一字未改", "The words of all four are unchanged"), "node scripts/mail-text.mjs", "", "", "", ""],
    ["C3", Z("在三种邮件客户端里不变形", "Holds up in three mail clients"), "node scripts/mail-render.mjs", "", "", "", ""],
    ["C4", Z("新版式看起来对", "The new layout looks right"), "", "", "", "you", ""],
  ],
  "G-0049": [["C1", Z("红冲后的发票看起来对", "A credited invoice looks right"), "", "", "", "you", ""]],
  "G-0038": [
    ["C1", Z("图片测试通过", "Image tests pass"), "pnpm test images", "ok", "seen", "", ""],
    ["C2", Z("构建产物里没有原图", "No original images in the build"), "node scripts/no-originals.mjs", "no", "", "", ""],
    ["C3", Z("首页图片总量低于 400 KB", "Home page images stay under 400 KB"), "node scripts/image-budget.mjs", "no", "", "", ""],
  ],
  "G-0036": [
    ["C1", Z("库存测试通过", "Stock tests pass"), "pnpm test stock", "ok", "seen", "pass", "1.1 s"],
    ["C2", Z("1 秒内重复请求只查一次库", "Repeats within 1 s hit the database once"), "node --test test/stock-cache", "no", "seen", "pass", "2.0 s"],
    ["C3", Z("类型检查", "Type check"), "tsc --noEmit", "ok", "seen", "pass", "3.0 s"],
  ],
  "G-0037": [
    ["C1", Z("日期测试通过", "Date tests pass"), "pnpm test date", "ok", "seen", "pass", "0.8 s"],
    ["C2", Z("闰年的 2 月 29 日能选中", "29 February can be picked in a leap year"), "node --test test/leap-day", "no", "seen", "pass", "0.4 s"],
  ],
};

// 合同与改动。files 的一行 = 路径、风险 0–3、为什么、行数。also = 哪个目标也改了 package.json。min = 已用和最多几分钟，held = 几个保留测试
const INFO = {
  "G-0036": { min: [26, 90], aim: Z("库存接口 1 秒内的重复请求只查一次库。", "Repeated stock requests within one second hit the database once."), can: "src/stock/**, test/stock/**", pin: "e7a9f30", files: [["src/stock/", 0, Z("2 个文件", "2 files"), [74, 8]]] },
  "G-0037": { min: [17, 90], aim: Z("闰年的 2 月 29 日能选；换月份不丢已选的日期。", "29 February can be picked in a leap year, and changing the month keeps the chosen date."), can: "src/ui/date/**, test/ui/date/**", pin: "b41d7c2", files: [["src/ui/date/", 0, Z("2 个文件", "2 files"), [22, 9]]] },
  "G-0038": { min: [14, 90], aim: Z("图片在构建时压缩好，页面上看不出差别。", "Images are compressed at build time, with no visible difference on the page."), can: "src/images/**, scripts/**", files: [["src/images/", 0, Z("2 个文件", "2 files"), [37, 2]]] },
  "G-0039": { min: [66, 90], held: 3, aim: Z("登录失败时告诉用户为什么。不能让人据此猜出账号存不存在。", "When sign-in fails, tell people why. Never let that reveal whether an account exists."), can: "src/**, test/**", pin: "8f1c02d", files: [["src/auth/session.ts", 2, Z("涉及认证、支付或权限", "Touches auth, payments or permissions"), [41, 18]], ["src/server/routes/", 0, Z("4 个文件", "4 files"), [96, 31]], ["src/ui/login/", 0, Z("4 个文件", "4 files"), [75, 15]]] },
  "G-0040": { min: [31, 90], aim: Z("每月 1 号把上个月的退款流水归档成一个文件，原表只留 13 个月。", "On the 1st, archive last month's refunds into one file and keep 13 months in the table."), can: "src/refund/**, test/refund/**", ro: "src/db/schema.ts", pin: "a47e9b3", files: [["test/refund/", 2, Z("改了已有的测试", "Edits an existing test"), [27, 7]], ["src/refund/", 0, Z("2 个文件", "2 files"), [61, 14]]] },
  "G-0041": { min: [98, 120], held: 2, aim: Z("找出结算页偶发变慢的原因并修好，不改变价格计算。", "Find out why checkout is sometimes slow and fix it without changing how prices are computed."), can: "src/checkout/**, test/**", ro: "src/pricing/**", pin: "51bd0e7", files: [["src/checkout/", 0, Z("1 个文件", "1 file"), [31, 9]], ["test/checkout/", 0, Z("2 个文件", "2 files"), [17, 3]]] },
  "G-0042": { min: [19, 90], aim: Z("购物车合计和结算页一致，折扣按文档里的顺序叠加。", "The cart total matches checkout, and discounts stack in the documented order."), can: "src/cart/**, test/cart/**", pin: "77ad310", files: [["src/cart/", 0, Z("1 个文件", "1 file"), [9, 3]]] },
  "G-0043": { min: [8, 90], v: 1, aim: Z("输入拼音或首字母，也能搜到中文商品。", "Typing pinyin or initials also finds products with Chinese names."), can: "src/search/**, test/search/**", files: [] },
  "G-0044": { min: [25, 90], aim: Z("导出订单时能选时区；不选就和现在一样。", "Let people pick a time zone when exporting orders; without a choice nothing changes."), can: "src/export/**, src/ui/export/**", ro: "src/db/**", files: [["src/export/", 0, Z("3 个文件", "3 files"), [31, 4]]] },
  "G-0045": { min: [30, 90], aim: Z("结算时的折扣和产品文档第 3 节完全一致。", "Discounts at checkout match section 3 of the product doc exactly."), can: "src/pricing/**, test/pricing/**", ro: "docs/**", files: [["src/pricing/", 0, Z("3 个文件", "3 files"), [98, 30]], ["test/pricing/", 0, Z("1 个新文件", "1 new file"), [28, 0]]] },
  "G-0046": { min: [12, 90], aim: Z("本地和 CI 都用 pnpm 11 安装与构建，依赖版本不变。", "Install and build with pnpm 11 both locally and in CI, with every dependency version unchanged."), can: "package.json, .github/**, scripts/**", ro: "src/**", net: 1, also: "G-0047", files: [["package.json", 2, Z("改了依赖清单", "Changed the dependency manifest"), [6, 6]], [".github/workflows/", 2, Z("改了 CI 配置", "Changed CI configuration"), [12, 3]]] },
  "G-0047": { min: [41, 90], aim: Z("整个仓库换到 Node 24，本地和 CI 都不再需要 Node 22。", "Move the whole repo to Node 24; neither local work nor CI needs Node 22 any more."), can: Z("整个仓库", "the whole repository"), net: 1, also: "G-0046", files: [["packages/api/", 2, Z("11 个文件，改了依赖清单", "11 files; changed the dependency manifest"), [204, 183]], ["./", 2, Z("2 个文件，改了依赖清单", "2 files; changed the dependency manifest"), [4, 4]], ["packages/web/", 2, Z("1 个文件，测试框架的配置", "1 file; the test runner's configuration"), [2, 1]], ["pnpm-lock.yaml", 1, Z("改了锁文件", "Changed a lockfile"), [192, 189]]] },
  "G-0048": { min: [0, 90], v: 1, aim: Z("四封通知邮件换成新版式，文案一字不改。", "Give the four notification emails the new layout without touching their words."), can: "src/mail/**", files: [] },
  "G-0049": { min: [0, 90], v: 1, aim: Z("已开的发票可以红冲，红冲后原发票不能再改。", "An issued invoice can be credited, and cannot be edited after that."), can: "src/invoice/**", files: [] },
};
// 开关 void：同一个目标，但第一处改动碰了合同设为只读的路径，是你放行的。放行只改变去向，这些通过仍然不作数
const VOID = P.has("void");
if (VOID) {
  Object.assign(goal("G-0039"), { st: "void", tk: "nnnnh", slim: Z("不作数，26 分", "Void, 26m"), now: Z("不作数：改动超出了合同的范围", "Void: changes go beyond the contract's scope"), tg: "", tail: "" });
  for (const c of CRITERIA["G-0039"]) if (c[5] === "pass") c[5] = "void";
  INFO["G-0039"].ro = "src/auth/session.ts";
  INFO["G-0039"].files[0] = ["src/auth/session.ts", 3, Z("合同设为只读的路径", "A path the contract makes read-only"), [41, 18]];
}
