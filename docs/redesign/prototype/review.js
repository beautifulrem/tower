// 评审：左边是目录，中间把整份改动一路排到底，右边说能不能收。
// 看过的一组收成一行，下一组没看的自动顶上来。
ICON.up = '<path d="M4 10l4-4 4 4"/>';
ICON.eye = '<path d="M1.75 8S4 3.75 8 3.75 14.25 8 14.25 8 12 12.25 8 12.25 1.75 8 1.75 8z"/><circle cx="8" cy="8" r="1.9"/>';
ICON.ret = '<path d="M3 4.5h10v6H7.5L4.5 13v-2.5H3z"/>';
const K = (t) => `<b class="k">${t}</b>`, F = (t) => `<b class="f">${t}</b>`, S = (t) => `<b class="s">${t}</b>`, N = (t) => `<b class="n">${t}</b>`;
// 只有一列行号，写新文件里的行号；删掉的行没有新行号，留空，原来的行号放在悬停说明里
const ln = (a, b, k, code) => h`<div class="codeline ${k === "+" ? "add" : k === "-" ? "del" : ""}"><span${k === "-" ? ` title="${Z(`改动前第 ${a} 行`, `Line ${a} before`)}"` : ""}>${b}</span><span>${k === "-" ? "−" : k}</span><span>${code || " "}</span></div>`;
const hunk = (a, b, fn) => h`<div class="hunk"><span>${Z(`第 ${a}–${b} 行`, `Lines ${a}–${b}`)}</span><span>${fn}</span></div>`;
const file = (path, d, body, note) => h`<div class="fhead"><span class="fixed el">${path}</span>${note ? `<span class="small ink3">${note}</span>` : ""}<span class="fill"></span><span class="small">${delta(d)}</span>${ico("dots", Z("这个文件", "This file"), "more")}</div>${body ? `<div class="patch sel">${body}</div>` : ""}`;
const note = (text) => h`<div class="note"><span class="who">${Z("你，还没退回", "You, not sent back yet")}</span><br>${text}</div>`;

const SESSION = (s) => file("src/auth/session.ts", [41, 18], h`${hunk(12, 31, "export async function requireSession")}
${ln(12, 12, "", `${K("export async function")} ${F("requireSession")}(req: Request) {`)}
${ln(13, 13, "", `  ${K("const")} token = ${F("readCookie")}(req, ${S('"sid"')});`)}
${ln(14, "", "-", `  ${K("if")} (!token) ${K("throw new")} ${F("HttpError")}(${N(401)});`)}
${ln("", 14, "+", `  ${K("if")} (!token) ${K("throw new")} ${F("HttpError")}(${N(401)}, <mark>{ reason: ${S('"signed_out"')} }</mark>);`)}
${ln(15, 15, "", `  ${K("const")} session = ${K("await")} store.${F("get")}(token);`)}
${ln(16, "", "-", `  ${K("if")} (!session || session.expiresAt &lt; Date.${F("now")}()) {`)}
${ln(17, "", "-", `    ${K("throw new")} ${F("HttpError")}(${N(401)});`)}
${ln("", 16, "+", `  ${K("if")} (!session) ${K("throw new")} ${F("HttpError")}(${N(401)}, { reason: ${S('"unknown"')} });`)}
${ln("", 17, "+", `  ${K("if")} (session.expiresAt &lt; Date.${F("now")}()) {`)}
${ln("", 18, "+", `    ${K("await")} store.${F("delete")}(token);`)}
${s.notes.map((n) => note(n.text))}
${ln("", 19, "+", `    ${K("throw new")} ${F("HttpError")}(${N(401)}, { reason: ${S('"expired"')} });`)}
${ln(18, 20, "", "  }")}
${ln(19, 21, "", `  ${K("return")} session;`)}
${ln(20, 22, "", "}")}
${hunk(48, 66, "export function toResponse")}
${ln(48, 50, "", `${K("export function")} ${F("toResponse")}(err: HttpError) {`)}
${ln(49, "", "-", `  ${K("return new")} ${F("Response")}(${K("null")}, { status: err.status });`)}
${ln("", 51, "+", `  ${K("const")} reason = <mark>PUBLIC_REASONS.${F("has")}(err.reason) ? err.reason : ${S('"try_later"')}</mark>;`)}
${ln("", 52, "+", `  ${K("return")} Response.${F("json")}({ reason }, { status: err.status });`)}
${ln(50, 53, "", "}")}`);
const AUTH = () => h`${file("src/server/routes/reasons.ts", [38, 0], h`${hunk(1, 38, Z("新文件", "new file"))}
${ln("", 1, "+", `${K("export const")} PUBLIC_REASONS = ${K("new")} ${F("Set")}([${S('"signed_out"')}, ${S('"expired"')}, ${S('"unverified"')}]);`)}
${ln("", 2, "+", "")}
${ln("", 3, "+", `${K("export type")} Reason = ${S('"signed_out"')} | ${S('"expired"')} | ${S('"unknown"')} | ${S('"locked"')};`)}`, Z("新建", "New"))}
${file("src/server/routes/login.ts", [44, 27], h`${hunk(71, 92, "async function verifyPassword")}
${ln(74, 74, "", `  ${K("if")} (!user) {`)}
${ln(75, "", "-", `    ${K("return")} ${F("reply")}(${N(404)}, ${S('"no such account"')});`)}
${ln("", 75, "+", `    ${K("await")} ${F("fakeVerify")}(password);`)}
${ln("", 76, "+", `    ${K("return")} ${F("reply")}(${N(401)}, ${S('"try_later"')});`)}
${ln(76, 77, "", "  }")}`)}
${file("src/server/routes/codes.ts → errors.ts", [0, 0], "", Z("只改了文件名", "Renamed only"))}`;
const LOGIN = () => h`${file("src/ui/login/LoginForm.tsx", [52, 11], h`${hunk(30, 48, "function LoginForm")}
${ln(33, 33, "", `  ${K("return")} (`)}
${ln("", 34, "+", `    &lt;${F("Show")} when={reason()}&gt;`)}
${ln("", 35, "+", `      &lt;p role=${S('"alert"')}&gt;{${F("t")}(${S('"login.reason."')} + ${F("reason")}())}&lt;/p&gt;`)}
${ln("", 36, "+", `    &lt;/${F("Show")}&gt;`)}`)}
${file("src/ui/login/copy.json", [23, 4], "", Z("只有文案", "copy only"))}`;
const LOOK = (s) => h`<div class="lookat"><div class="row8"><span class="segments">${[Z("宽屏", "Desktop"), Z("窄屏", "Phone")].map((t, i) => h`<button data-act="narrow" data-key="${i}" aria-pressed="${!!s.narrow === !!i}">${t}</button>`)}</span></div><div class="pair">${["", 1].map((e) => h`<figure><div class="pic big ${s.narrow ? "tall" : ""}"><div><b>${Z("登录", "Sign in")}</b><s></s><s></s>${e ? `<em>${Z("这个账号暂时登不上，请稍后再试", "This account cannot sign in right now. Try again later")}</em>` : ""}<s class="k"></s></div></div><figcaption>${(e ? Z("现在，", "Now, ") : Z("改动前，", "Before, ")) + (s.narrow ? "390×844" : "1280×800") + (e ? Z("，Tower 在 8f1c02d 上拍的", ", taken by Tower at 8f1c02d") : "")}</figcaption></figure>`)}</div></div>`;
const REFUND_TEST = () => file("test/refund/archive.test.ts", [27, 7], h`${hunk(18, 34, Z("按文件次序归档", "archives in file order"))}
${ln(21, "", "-", `  ${K("const")} files = ${K("await")} ${F("listArchives")}(dir);`)}
${ln("", 21, "+", `  ${K("const")} files = <mark>(</mark>${K("await")} ${F("listArchives")}(dir)<mark>).${F("sort")}()</mark>;`)}
${ln(22, 22, "", `  assert.${F("deepEqual")}(files, [${S('"2026-10.csv"')}, ${S('"2026-11.csv"')}]);`)}
${ln(23, 23, "", "});")}`);
const REFUND = () => h`${file("src/refund/archive.ts", [52, 12], h`${hunk(40, 58, "export async function archiveMonth")}
${ln(41, 41, "", `  ${K("const")} rows = ${K("await")} db.${F("refundsIn")}(month);`)}
${ln("", 42, "+", `  ${K("await")} ${F("writeCsv")}(pathFor(month), rows);`)}
${ln("", 43, "+", `  ${K("if")} ((${K("await")} ${F("countLines")}(pathFor(month))) !== rows.length + ${N(1)}) ${K("throw new")} ${F("Error")}(${S('"row count"')});`)}
${ln("", 44, "+", `  ${K("await")} db.${F("deleteRefundsBefore")}(<mark>${F("monthsAgo")}(${N(13)})</mark>);`)}
${ln(42, 45, "", "}")}`)}
${file("src/refund/schedule.ts", [9, 2], h`${hunk(3, 11, "export const jobs")}
${ln("", 6, "+", `  { cron: ${S('"0 3 1 * *"')}, run: archiveMonth },`)}`)}`;
const PRICING = () => file("src/pricing/discount.ts", [71, 22], h`${hunk(8, 30, "export function applyDiscounts")}
${ln(9, "", "-", `  ${K("return")} threshold(member(cart));`)}
${ln("", 9, "+", `  ${K("const")} afterMember = ${F("member")}(cart);`)}
${ln("", 10, "+", `  ${K("return")} afterMember.total &gt;= rule.min ? ${F("threshold")}(afterMember) : afterMember;`)}
${ln(10, 11, "", "}")}`);
const CASES = [[300, "gold", 270], [340, "gold", 276], [600, "gold", 510], [1000, "gold", 870], [315, "silver", 299.25], [320, "silver", 274], [500, "silver", 445], [299, "none", 299], [300, "none", 270], [450, "none", 420], [333.4, "gold", 270.06], [100, "gold", 90]];
const EXAMPLES = () => { let at = 0; const l = (code) => ln("", ++at, "+", code), q = (t) => S(`"${t}"`); return file("test/pricing/doc-examples.test.ts", [28, 0], h`${hunk(1, 28, Z("新文件", "new file"))}
${[`${K("import")} { test } ${K("from")} ${q("node:test")};`, `${K("import")} assert ${K("from")} ${q("node:assert/strict")};`, `${K("import")} { applyDiscounts } ${K("from")} ${q("../../src/pricing/discount")};`, "", `<span class="ink3">// docs/pricing.md, section 3</span>`, `${K("const")} EXAMPLES = [`, ...CASES.map(([a, b, c]) => `  [${N(a)}, ${q(b)}, ${N(c)}],`), "];", "", `EXAMPLES.${F("forEach")}(([total, level, pays], i) =&gt; {`, `  ${F("test")}(${S("`example ${i + 1}`")}, () =&gt; {`, `    ${K("const")} cart = { total, level };`, `    assert.${F("equal")}(${F("applyDiscounts")}(cart).total, pays);`, "  });", "});", "", `${F("test")}(${q("an empty cart stays empty")}, () =&gt; assert.${F("equal")}(${F("applyDiscounts")}({ total: ${N(0)} }).total, ${N(0)}));`].map(l)}`, Z("新建", "New")); };

// 一组 = 名字、为什么在这个位置、风险 0–3、行数、标题、Agent 的说法、内容。look = 要你亲眼看的那条标准。
// 标题只写 Tower 算得出的：有风险写理由，没有就写目录和文件数。它做了什么是 Agent 的说法
const RV = {
  "G-0039": {
    // 你上次退回的意见，逐条写去向。Tower 只知道那几行变没变，不说改对了
    base: "b52f0c7", back: "c20e61b",
    said: [[Z("锁定的账号也不要说“已锁定”，只说稍后再试", "Do not say “locked” for locked accounts either, just try later"), Z("那几行改了", "those lines changed"), "reasons.ts:3"], [Z("顺便把 404 改掉", "Get rid of the 404 while you are there"), Z("那几行改了", "those lines changed"), "login.ts:75"]],
    claim: Z("401 带上了原因，登录页按原因显示。锁定的账号也只说“稍后再试”。", "The 401 now carries a reason and the page shows it. Locked accounts only say “try again later”.") + (VOID ? Z("会话中间件是只读的，原因只能从那里带出来，所以改了它。", " The session middleware is read-only, but the reason can only come from there, so I changed it.") : ""),
    units: [
      { look: "C5", name: Z("登录页的错误文案", "The sign-in error"), sub: Z("亲眼看，4 张截图", "By eye, 4 shots"), t: Z("登录页的错误文案看起来对", "The sign-in error reads right"), p: Z("机器量不了这一条，要你看。", "No machine can measure this one; it needs you."), body: LOOK },
      { name: "session.ts", d: [41, 18], ...(VOID ? { sub: Z("合同设为只读", "Read-only in the contract"), r: 3, mark: 1, t: Z("session.ts：合同设为只读的路径", "session.ts: a path the contract makes read-only"), p: Z("你说过这里不能改。确认这次例外。", "You said this must not change. Confirm the exception.") } : { sub: Z("认证、支付或权限", "Auth, payments, permissions"), r: 2, t: Z("session.ts：涉及认证、支付或权限", "session.ts: touches auth, payments or permissions"), p: Z("没登录、没权限、金额为零时走哪条路？", "Which path when signed out, not allowed, or the amount is zero?") }), says: Z("把失败原因从会话中间件带到响应里，顺手删掉过期会话。", "Carry the failure reason from the session middleware to the response, and delete expired sessions on the way."), body: SESSION },
      { name: "routes/", sub: Z("4 个文件", "4 files"), r: 0, d: [96, 31], since: 1, t: Z("src/server/routes/，4 个文件", "src/server/routes/, 4 files"), says: Z("查不到账号从 404 改成 401，不让人据此猜出账号存不存在。", "An unknown account now gets 401 instead of 404, so nobody can tell whether it exists."), body: AUTH },
      { name: "login/", sub: Z("4 个文件", "4 files"), r: 0, d: [75, 15], since: 1, t: Z("src/ui/login/，4 个文件", "src/ui/login/, 4 files"), says: Z("登录页按原因显示文案。", "The sign-in page shows the reason."), body: LOGIN },
    ],
    judge: VOID ? [[Z("改动超出了合同的范围", "Changes go beyond the contract's scope"), Z("session.ts；你 14:09 放行，才进入评审。4 条通过都不算证据", "session.ts; you let it through at 14:09. None of the 4 passes count as evidence"), "bad"]] : [],
    tips: [[Z("假设：锁定的账号也只说“稍后再试”", "Assumption: locked accounts also only say “try again later”"), Z("Agent 称，你还没确认", "Agent says; you have not confirmed it")], [Z("main 往前走了 3 个提交", "main moved on by 3 commits"), Z("没有碰到这 9 个文件", "None touch these 9 files")]],
    notes: [{ text: Z("过期时删会话，会不会让另一个标签页也掉线？", "Does deleting on expiry also sign out the other tab?"), at: "session.ts:18" }],
  },
  "G-0040": {
    base: "b52f0c7", claim: Z("先写归档，核对行数，再删 13 个月以前的行。每月 1 号凌晨 3 点跑。", "Write the archive, check the row count, then delete rows older than 13 months. Runs at 03:00 on the 1st."),
    units: [
      { name: "test/refund/", sub: Z("改了已有的测试", "Edits existing tests"), r: 2, d: [27, 7], t: Z("archive.test.ts：改了已有的测试", "archive.test.ts: edits an existing test"), p: Z("是测试写错了，还是在迁就代码？", "Was the test wrong, or is it bending to the code?"), says: Z("文件系统返回的次序不固定，先排序再比较。", "The file system returns no fixed order, so sort before comparing."), body: REFUND_TEST },
      { name: "src/refund/", sub: Z("2 个文件", "2 files"), r: 0, d: [61, 14], t: Z("src/refund/，2 个文件", "src/refund/, 2 files"), says: Z("归档写完、核对过行数，才删 13 个月以前的行。", "Rows older than 13 months are deleted only after the archive is written and counted."), body: REFUND },
    ],
    judge: [[Z("C1 第一次没过，重跑才过", "C1 failed first and passed on a rerun"), Z("已验证，有保留", "Verified, with caveats"), "qual"]],
    tips: [], notes: [],
  },
  "G-0045": {
    base: "b52f0c7", live: "14:34",
    claim: Z("还没有提交说明；它还在改。", "No submit note yet; it is still changing things."),
    units: [
      { name: "src/pricing/", sub: Z("3 个文件", "3 files"), r: 0, d: [98, 30], t: Z("src/pricing/，3 个文件", "src/pricing/, 3 files"), says: Z("满减改到会员价之后算。", "The threshold discount now applies after the member price."), body: PRICING },
      { name: "test/pricing/", sub: Z("1 个新文件", "1 new file"), r: 0, d: [28, 0], t: Z("test/pricing/，1 个新文件", "test/pricing/, 1 new file"), body: EXAMPLES },
    ],
    judge: [], tips: [], notes: [],
  },
};
const rv = (id) => (st.rv[id] ??= { entry: 0, seen: new Set(), notes: [...RV[id].notes], armed: false, back: false, since: false });
const unitsOf = (id) => RV[id].units.map((u, i) => [u, i]).filter(([u]) => !rv(id).since || u.since);

// 三类：block 按不动；weigh 要按两次；tips 只是提一句。没看过的组，风险 2 以上的才要你判断：低的也要按两次，第二下就成了习惯
function verdict(id) {
  const r = RV[id], s = rv(id), open = r.units.filter((u, i) => !s.seen.has(i)), eye = open.find((u) => u.look), risky = open.filter((u) => u.r > 1), low = open.filter((u) => u.r < 2), names = (l) => l.map((u) => u.name).join(Z("、", ", ")), n = s.notes.length;
  const judge = [...r.judge, ...(risky.length ? [[Z(`${names(risky)} 还没看过`, `${names(risky)} not seen yet`), Z("风险高的改动", "a risky change")]] : [])];
  return {
    block: eye ? Z(`${eye.look} 等你看`, `${eye.look} waits for your eyes`) : "",
    judge, weigh: [...judge.map(([t]) => t), ...(n ? [Z(`${n} 条意见没退回`, `${some(n, "note")} not sent back`)] : [])],
    tips: [...(low.length ? [[Z(`还有 ${low.length} 组没看过`, `${some(low.length, "group")} not seen yet`), Z(`${names(low)}，风险都低`, `${names(low)}; low risk`)]] : []), ...r.tips],
  };
}

// 看过的一组只剩标题；没看过的带着说明、Agent 的说法和改动
function unitBlock(id, u, i) {
  const s = rv(id), seen = s.seen.has(i);
  const block = (tick, more, act, body) => h`<section class="ru ${seen ? "seen" : ""}" id="u${i}"><header class="uhead"><div class="fill"><h2>${u.mark ? mark("x", 14) : tick}<span>${u.t}</span></h2>${more}</div>${act}</header>${body}</section>`;
  if (seen) return block(icon("check", 14, 1.5, "var(--ink-3)"), "", btn(Z("看过了", "Seen"), { quiet: 1, act: "seen" }), "");
  const why = h`${u.p && `<p>${u.p}</p>`}${u.says && h`<p><span class="who">${Z("Agent 称", "Agent says")}</span>${u.says}</p>`}`;
  return block("", why, i === s.entry && btn(u.look ? Z("看过，没问题", "Looks right") : Z("看过这组", "Seen"), { key: "V", act: "seen" }), u.body(s));
}

function gateList(id) {
  const r = RV[id], s = rv(id), rows = CRITERIA[id], ok = rows.filter((c) => ["pass", "qual", "void"].includes(c[5])), human = rows.filter((c) => c[5] === "you" || c[5] === "looked"), done = goal(id).st === "accepted";
  const li = (svg, a, sub, right = "") => h`<li>${svg}<span>${a}${sub ? `<small>${sub}</small>` : ""}</span>${right}</li>`, time = (t) => `<span class="small ink3 digits">${t}</span>`;
  const list = (name, items) => (items.length ? h`<section><h3 class="b">${name}</h3><ul style="margin-top:4px">${items}</ul></section>` : "");
  const yours = () => list(Z(`你的意见 ${s.notes.length}`, `Your notes ${s.notes.length}`), s.notes.map((n) => li(icon("ret", 14, 1.2, "var(--ink-3)"), n.text, `<span class="fixed">${n.at}</span>`)));
  if (r.live) return h`${list(Z("标准", "Criteria"), rows.map(([, t, , , o]) => li(o ? M[o]() : icon("ring", 14, 1.1, "var(--ink-3)"), t, "", time(o ? SAY[o] : Z("还没跑", "not run")))))}${yours()}`;
  const { judge, tips } = done ? r : verdict(id), sign = { bad: () => mark("x", 14), qual: M.qual };
  const eyes = done || (human.length && r.units.some((u, i) => u.look && s.seen.has(i)));
  return h`${list(h`${proof(goal(id).tk)} <span class="fixed ink3 small">${INFO[id].pin}</span>`, [...ok.map(([, t, , , , v, tm]) => li(M[v](), t, "", time(tm))), ...human.map(([, t]) => li(eyes ? M.looked() : M.you(), t, "", time(eyes ? SAY.looked : SAY.you)))])}
    ${list(done ? Z("验收时带着", "Accepted with") : Z("验收前要你判断", "Judge before accepting"), judge.map(([a, b, k]) => li((sign[k] ?? NOTICE)(), a, b)))}
    ${list(Z("提一句", "Worth knowing"), tips.map(([a, b]) => li(NOTICE(), a, b)))}
    ${yours()}`;
}

// 关口的底部：上面一句话，中间一两个按钮，下面一行小字写会发生什么
const foot = (top, buttons, where) => h`${top}<div class="acts" ${buttons.length > 1 ? "" : 'style="grid-template-columns:1fr"'}>${buttons}</div>${where && h`<p class="small ink3 where">${where}</p>`}`;
const line = (t) => h`<p class="small ink2">${t}</p>`;
const branch = (id) => `<span class="fixed">tower/${id}</span>`;
const giveBack = (n, more) => btn(n ? Z(`退回 ${n} 条意见`, `Send back ${some(n, "note")}`) : Z("退回", "Send back") + (more.act === "send-open" ? "…" : ""), more);
// 没有“验收”可按的四种：还在跑，有了新版本，正在写退回的说明，已经验收
function gateFoot(id) {
  const r = RV[id], s = rv(id), n = s.notes.length, done = goal(id).st === "accepted";
  if (r.live) return foot(line(Z(`它还在跑，还不能收。这是 ${r.live} 的样子，它再改这里也不会动。`, `Still running, so not to be accepted yet. This is how it stood at ${r.live}; it stays put while the agent goes on.`)), [btn(Z("更新到现在", "Update to now"), {})]);
  if (P.has("newer")) return foot(line(Z("你看的是 8f1c02d，现在是 d94a5b1；标准也重新跑过。", "You are looking at 8f1c02d; the goal is now at d94a5b1, and the criteria ran again.")), [btn(Z("看新版本", "See the new version"), { pri: 1, key: "⌘⇧↩" })], Z("意见和看过的都留着；变了的组重新算没看", "Notes and seen marks stay; groups that changed count as unseen"));
  if (s.back) return foot(h`<textarea class="input" rows="3" placeholder="${n ? Z("还有什么要说的（可以不写）", "Anything else to say (optional)") : Z("写下要改什么", "Say what should change")}"></textarea>`, [btn(Z("先不退回", "Not yet"), { act: "back-out", key: "Esc" }), giveBack(n, { pri: 1, key: "⌘↩", act: "send-back" })], done ? Z("分支留着，重新验收后更新", "The branch stays, and is updated when you accept again") : Z("它会接着改；再没过，还会自己返工 2 次", "It goes on from here; if it fails again, it reworks up to 2 more times on its own"));
  if (done) return foot(line(h`${Z("已写进", "Written to")} ${branch(id)}${Z("，没有推送", ", not pushed")}　<span class="ink3">${Z("提交", "commit")} <span class="fixed">${INFO[id].pin}</span></span>`), [giveBack(n, { key: "C", act: "send-open" })]);
  return decide(id);
}
// 能定的时候：一句结论（什么挡着，或者会带着什么），退回，验收
function decide(id) {
  const s = rv(id), n = s.notes.length, { block, weigh } = verdict(id);
  const [lead, what] = block ? [Z("还不能验收：", "Not yet: "), block] : weigh.length ? [Z("验收会带着：", "Accepting carries: "), weigh.join(Z("；", "; "))] : [Z("都看过了，没有要你判断的。", "Everything is seen and nothing is left to judge.")];
  return foot(h`<button class="need small" data-act="first-open"><span class="ink2">${lead}${what && `<span class="ink">${what}</span>`}</span></button>`,
    [giveBack(n, { key: "C", pri: n && !s.armed, act: "send-open" }), btn(s.armed ? Z("再按一次", "Press again") : Z("验收", "Accept"), { pri: s.armed || !(block || weigh.length), key: "⌘⇧↩", off: block, act: "accept" })],
    Z("只写进本地分支", "Only writes the local branch") + " " + branch(id));
}

function reviewSheet(id) {
  const g = goal(id), r = RV[id], s = rv(id), units = unitsOf(id), open = units.filter(([, i]) => !s.seen.has(i)), eyes = open.filter(([u]) => u.look).length, groups = open.length - eyes, you = items().length;
  const left = [groups && Z(`还剩 ${groups} 组`, `${some(groups, "group")} left`), eyes && Z(`${eyes} 条亲眼看`, `${eyes} by eye`)].filter(Boolean).join(Z("，", ", "));
  const code = (x) => `<span class="fixed">${x}</span>`;
  const sum = (k) => units.reduce((n, [u]) => n + (u.d?.[k] ?? 0), 0);
  const para = (who, t, cls = "") => h`<div><span class="who">${who}</span><p class="${cls}">${t}</p></div>`;
  return h`<header class="head">${ico("left", Z("返回 Esc", "Back Esc"), "back")}${you ? h`<button class="button plain" data-act="home" style="padding:0 8px"><span class="ink2" style="font-weight:400">${Z(`${you} 件事需要你`, `${you} things need you`)}</span></button>` : ""}<span class="fill"></span><span class="title el">${g.t}</span><span class="fixed ink3 small">${id}</span>${r.live ? `<span class="small ink2">${Z("还在跑，没定稿", "Still running, not final")}</span>` : ""}<span class="fill"></span>${r.said ? h`<button class="button plain" style="font-weight:400" data-act="scope">${s.since ? Z("你上次退回以来", "Since you sent it back") : Z("全部改动", "All changes")}${icon("down", 12)}</button>` : ""}${ico("dots", Z("更多", "More"), "more")}</header>
  <div class="body rv"><nav class="units" aria-label="${Z("评审目录", "Review contents")}"><div class="cap"><span>${left || Z("都看过了", "All seen")}</span><span class="digits">+${sum(0)} −${sum(1)}</span></div>${units.map(([u, i]) => h`<button class="entry ${s.seen.has(i) ? "seen" : ""}" data-entry="${i}" ${i === s.entry ? 'aria-current="true"' : ""}>${s.seen.has(i) ? icon("check", 13, 1.5, "var(--ink-3)") : u.look ? icon("eye", 14, 1.2, "var(--ink-2)") : risk(u.r)}<span class="t ${u.look ? "" : "fixed"} fade">${u.name}</span><span class="small">${u.d ? delta(u.d) : ""}</span><span class="s">${u.sub}</span></button>`)}</nav>
  <main class="flow" tabindex="-1"><p class="from small ink3">${s.since ? h`${Z("从你退回时的", "Since")} ${code(r.back)}${Z(" 起", ", which you sent back")}` : h`${Z("全部改动，和", "All changes, against")} ${code("main")}${Z(" 的", " at")} ${code(r.base)}${Z(" 相比", "")}`}</p><section class="aim">${s.since ? h`<div><span class="who">${Z(`你上次的 ${r.said.length} 条意见`, `Your last ${r.said.length} notes`)}</span><ul class="fate">${r.said.map(([t, c, at]) => h`<li><span>${t}</span><span class="small ink3">${c}　<span class="fixed">${at}</span></span></li>`)}</ul></div>` : para(Z("要做的", "The goal"), INFO[id].aim)}${para(Z("Agent 称", "Agent says"), r.claim, "ink2")}</section>
    ${units.map(([u, i]) => unitBlock(id, u, i))}<p class="fin small ink3">${left ? Z("到底了，", "That is all; ") + left : Z("到底了，都看过了", "That is all, and all of it is seen")}</p><div class="tailpad"></div></main>
  <aside class="gate" data-open="${st.gate}" aria-label="${Z("能不能验收", "Can this be accepted")}"><div class="scroll"><div class="stack">${gateList(id)}</div></div>
    <footer><button class="brief-line button plain" data-act="gate">${stGlyph(g, 14)}<span>${proof(g.tk)}</span><kbd>E</kbd></button>${gateFoot(id)}</footer></aside></div>`;
}
