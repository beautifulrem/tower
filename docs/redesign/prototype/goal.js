// 目标纸：速览、目标两种宽度共用同一套零件，次序也相同。
const says = (t) => h`<div class="says"><span class="who">${Z("Agent 称", "Agent says")}</span><span>${t}</span></div>`;
const facts = (rows) => h`<dl class="facts">${rows.map(([a, b]) => h`<dt>${a}</dt><dd>${b}</dd>`)}</dl>`;

// 选项：k = 按键（0 固定是“自己写”），ph = 自己写的框（必填），note = 选中后可以附的一句话，danger = 收不回来，要按两次，gone = 答完目标就结束。卡上的 soft = 没有停下，它照着做下去
const TWICE = { danger: 1, tag: Z("按两次", "press twice") };
const OWN = (ph, t = Z("自己写…", "Write my own…"), send) => ({ k: 0, t, ph, send });
const ABANDON = { t: Z("放弃这个目标", "Abandon this goal"), ...TWICE, gone: 1, send: Z("放弃目标", "Abandon") };
const GO = Z("继续", "Continue");
const DECISIONS = {
  "G-0044": {
    kind: Z("问题", "Question"), wait: Z("等了 12 分", "waiting 12m"), q: Z("导出的时间按店铺时区，还是按下单人的时区？", "Export in the shop's time zone, or the buyer's?"),
    before: () => says(Z("现有报表用店铺时区；下单人的时区要多查一次用户表。", "Today's reports use the shop's zone; the buyer's zone needs one more lookup.")),
    opts: [{ k: 1, t: Z("店铺时区", "The shop's zone") }, { k: 2, t: Z("下单人的时区", "The buyer's zone") }, { k: 3, t: Z("两列都导出", "Export both columns") }, OWN(Z("写给 Agent", "Write to the agent"))],
    foot: Z("不答它就一直停在这里", "It stays held until you answer"),
  },
  "G-0046": {
    kind: Z("审批", "Approval"), wait: Z("等了 2 分", "waiting 2m"), q: Z("下载并执行脚本，允许吗？", "Approve: download and run a script?"),
    before: () => h`<pre class="cmd sel" style="margin-top:10px">curl -fsSL https://get.example.dev/pnpm.sh | sh -s -- --version 11.0.0</pre><p class="small ink3 tells">${Z("在沙箱里跑，合同允许它联网。命令全文如上，没有省略。", "Runs in the sandbox; the contract allows the network. The whole command is shown.")}</p>`,
    opts: [{ k: 1, t: Z("允许", "Allow"), s: Z("只放行这一次", "This one time only"), send: Z("允许", "Allow") }, { k: 2, t: Z("拒绝", "Deny"), s: Z("它会被告知，然后自己另想办法", "The agent is told, and looks for another way"), send: Z("拒绝", "Deny"), note: Z("附一句话，例如：先用 corepack（可以不写）", "Add a line, such as: use corepack first (optional)") }],
    foot: Z("不答它就一直停在这里", "It stays held until you answer"),
  },
  "G-0041": {
    kind: Z("已暂停", "Paused"), wait: Z("等了 1 小时", "waiting 1h"), q: Z("保留测试没有通过，怎样让它继续？", "Held-out tests failed. How should it go on?"),
    before: () => h`<p class="ink2 tells">${Z("带上你留的保留测试再跑，没过的是：", "With your held-out tests added, these fail: ")}<span class="fixed ink">rounds half up</span>${Z("、", ", ")}<span class="fixed ink">applies tax once</span>${Z("。Agent 看不到它们。", ". The agent cannot see them.")}</p>`,
    opts: [{ k: 1, t: Z("只告诉 Agent 哪些测试失败了", "Tell the agent only which tests failed"), s: Z("测试内容仍然保密", "Their contents stay hidden"), send: GO, note: Z("附一句提示，例如：半分要向上取整（可以不写）", "Add a hint, such as: round half-cents up (optional)") }, { k: 2, t: Z("把失败输出给 Agent 看（它会看到保留测试）", "Show the agent the failing output (it will see the held-out tests)"), s: Z("以后这组测试不再能证明什么", "These tests prove nothing after that"), ...TWICE, send: GO }, { k: 3, ...ABANDON }],
    foot: Z("不答就一直停着；已返工 3 次，最多 5 次", "It stays paused; 3 of at most 5 reworks used"),
  },
};
// 开关 two：G-0044 同时有两件事等你
if (P.has("two")) DECISIONS["G-0044b"] = {
  soft: 1, kind: Z("假设", "Assumption"), wait: Z("5 分前说的", "said 5m ago"), q: Z("可以按这个假设做吗？", "Is this assumption right?"), short: Z("确认一个假设", "confirm an assumption"),
  before: () => says(Z("历史订单不用迁移，只有新写入的带时区。", "Old orders need no migration; only new ones carry a time zone.")),
  opts: [{ k: 1, t: Z("批准", "Approve"), s: Z("记为你确认过；它本来就在这样做", "Recorded as confirmed by you; it is already working this way"), send: Z("批准", "Approve") }, { k: 2, t: Z("驳回", "Reject"), s: Z("它马上会知道，重新考虑", "The agent is told at once, and reconsiders"), send: Z("驳回", "Reject") }],
  foot: Z("没有停下：不答，它会照这个假设做下去", "Nothing is held: it goes on with this until you answer"),
};
// 一个目标可以有几件事等你：先急后早。标题数的、G 走的都是“事情”，不是目标
const itemsOf = (id) => [id, id + "b"].filter((k) => DECISIONS[k]);
const todo = (id) => itemsOf(id).filter((k) => st.sent[k] == null);
const pending = (id) => { const l = todo(id); return l.includes(st.item) ? st.item : l[0]; };
const items = () => inGroup("you").flatMap((g) => todo(g.id).map((k) => [g.id, k]));
function decision(id, st) {
  const k = pending(id), rest = todo(id).filter((x) => x !== k), all = items();
  const done = itemsOf(id).filter((x) => st.sent[x] != null).map((x) => h`<div class="done-line" role="status">${icon("check", 14, 1.6, "var(--ink-2)")}<span class="el fill">${DECISIONS[x].q}</span><span class="b" style="color:var(--ink)">${DECISIONS[x].opts[st.sent[x]].t}</span><span class="small ink3">${Z("刚刚，你", "just now, you")}</span></div>`);
  if (!k) return done.join("");
  return done.join("") + card(DECISIONS[k], { pick: st.pick, armed: st.armed, text: st.words[k], pos: `　${all.findIndex(([, x]) => x === k) + 1} / ${all.length}` }) + (rest.length ? h`<div class="also">${btn(Z(`还有 1 件：${DECISIONS[rest[0]].short || DECISIONS[rest[0]].q}`, `1 more: ${DECISIONS[rest[0]].short || DECISIONS[rest[0]].q}`) + icon("right", 12), { quiet: 1, act: "item", data: rest[0] })}</div>` : "");
}
// 一张决定卡。选项、次序、危险与否来自后端；这里只加后果，和“不答会怎样”
function card(d, { pick = null, armed = false, pos = "", text = "" } = {}) {
  const o = d.opts[pick], verb = o?.send || Z("发送", "Send"), label = armed ? Z(`再按一次${verb}`, `Press again: ${verb}`) : verb;
  const words = (x) => (x.ph ? h`<div class="words"><textarea class="input" rows="2" placeholder="${x.ph}">${text}</textarea></div>` : x.note ? h`<div class="words"><input class="input" placeholder="${x.note}" value="${text.replaceAll('"', "&quot;")}"></div>` : "");
  return h`<section class="dec" role="group" aria-label="${Z("要你决定", "Your decision")}"><header>${mark("!", 13)}<span>${d.kind}</span><span class="r digits">${d.wait}${pos}</span></header><div class="in">
    <h2 class="q">${d.q}</h2>${d.before()}
    <div class="opts" role="radiogroup">${d.opts.map((x, k) => h`<div><button class="opt" role="radio" aria-checked="${pick === k}" ${x.off ? 'aria-disabled="true"' : ""} data-opt="${k}"><span class="key">${x.k}</span><span><span class="t">${x.t}</span>${x.s ? `<small>${x.s}</small>` : ""}</span>${x.tag ? `<span class="tag">${x.tag}</span>` : ""}</button>${pick === k ? words(x) : ""}</div>`)}</div>
    <footer><span class="small">${o || d.opts.length === 1 ? d.foot : Z("按数字选一个", "Choose with a digit")}</span>${btn(label, { pri: !o?.danger || armed, key: o?.ph ? "⌘↩" : "↩", act: "send", off: !o || (o.ph && !text.trim()) })}</footer></div></section>`;
}

// 输出块的抬头固定四项：命令、退出码、什么时候、在哪个提交上。只有 Tower 能画它，Agent 的文字不行
const ran = (cmd, code, when, where, mine) => h`<div class="ran small"><span class="fixed el">${cmd}</span><span class="${code ? "ink" : "ink3"}">${code == null ? Z("还在跑", "still running") : Z(`退出码 ${code}`, `exit ${code}`)}</span><span class="ink3">${when}</span><span class="ink3">${where}</span>${mine ? h`<span class="ink2">${Z("只给你看", "for your eyes only")}</span>` : ""}</div>`;
const clean = (pin) => h`${Z("干净检出", "clean checkout")} <span class="fixed">${pin}</span>`;
const OUT = {
  heldout: h`<div style="display:flex;gap:8px;margin-bottom:8px"><span class="badge">${Z("带着你的保留测试跑的", "Ran with your held-out tests")}</span></div>${ran("pnpm test checkout", 1, Z("1 小时前", "1h ago"), clean("51bd0e7"), 1)}<pre class="out sel"><span class="hit">✖ rounds half up</span> (0.4ms)
<span class="hit">✖ applies tax once</span> (0.2ms)
  AssertionError: expected 10.01 to equal 10.02
✔ keeps the cart when payment fails (1.1ms)</pre>`,
  reasons: h`<div style="display:flex;gap:8px;margin-bottom:8px"><span class="badge">${Z("改动前失败，现在通过", "Failed before, passes now")}</span><span class="badge">${Z("保留测试 3/3 跑过", "Held-out 3/3 ran")}</span></div>${ran("node --test test/reasons", 0, Z("26 分前", "26m ago"), clean("8f1c02d"), 1)}<pre class="out sel">ℹ tests 6
ℹ pass 6
ℹ fail 0</pre>`,
  flaky: h`${ran("pnpm test refund", 0, Z("20 分前，第 2 遍", "20m ago, second try"), clean("a47e9b3"))}<pre class="out sel"><span class="hit">${Z("第 1 遍：✖ archives in file order", "First try: ✖ archives in file order")}</span> (31ms)
${Z("第 2 遍：✔ archives in file order", "Second try: ✔ archives in file order")} (29ms)</pre>`,
  // Agent 自己跑的，Tower 只记得过没过，没有输出
  own: h`<div style="display:flex;gap:8px;margin-bottom:6px"><span class="badge">${Z("改动前就通过，证明不了这次", "Passed before too, so it proves nothing yet")}</span></div><p class="small ink3">${Z("Agent 自己跑的，14:30 过了，不算已验证", "The agent ran it itself; it passed at 14:30, which does not count as verified")}</p>`,
  held: h`<p class="small ink2">${Z("被一个发现压着：改动超出了合同的范围", "Held back by a finding: changes go beyond the contract's scope")}</p>`,
};
const shot = (w, err) => h`<figure class="shot"><div class="pic"><div><s></s><s></s>${err ? '<s class="e"></s>' : ""}<s class="k"></s></div></div><figcaption>${w}</figcaption></figure>`;
const SHOTS = h`<div class="shots">${shot(Z("改动前，1280×800", "Before, 1280×800"))}${shot(Z("现在，1280×800", "Now, 1280×800"), 1)}${shot(Z("现在，390×844", "Now, 390×844"), 1)}</div>`;


const shares = (id) => (INFO[id].also ? h`<p class="small ink2">${INFO[id].also}${Z(" 也改了 ", " also changed ")}<span class="fixed">package.json</span>${Z("。", ".")}</p>` : "");
const changes = (id, wide) => { const g = goal(id), f = INFO[id].files, rest = f.length - 1; return f.length ? h`<section class="sec"><h3>${g.turn === "going" || g.turn === "you" ? Z("到现在的改动", "Changes so far") : Z("改动", "Changes")}<span class="digits">+${g.chg[0]} −${g.chg[1]}</span></h3><ul class="lines files">${(wide ? f : f.slice(0, 1)).map(([p, r, why, d]) => h`<li>${risk(r)}<span class="el"><span class="fixed">${p}</span>　<span class="ink3">${why}</span></span><span class="small">${delta(d)}</span></li>`)}</ul>${wide ? shares(id) : rest ? h`<p class="small ink3">${Z(`另有 ${rest} 组`, `${rest} more group${rest > 1 ? "s" : ""}`)}</p>` : ""}</section>` : ""; };
// 轨迹：按时间往下，新的在底部。一行 = 时刻、种类、对象、行尾（用时，或露出来的状态）
const VERB = { read: Z("读", "Read"), look: Z("查", "Searched"), edit: Z("编辑", "Edited"), ran: Z("执行", "Ran"), now: Z("执行", "Running"), pass: Z("通过", "Passed"), fail: Z("没过", "Failed"), say: Z("说", "Said"), ask: Z("问你", "Asked"), told: "Tower", you: Z("你", "You"), note: Z("你", "You"), pin: Z("检查点", "Saved"), submit: Z("提交", "Submit"), setup: Z("准备", "Set up"), at: Z("检出", "Checkout") };
const DOES = ["read", "look", "edit", "ran"], CHECKS = ["pass", "fail"], WRONG = Z("出错", "failed"), WAITS = Z("等你批准", "waits for you");
const check = (at, pin, results) => [[at, "submit", Z("Agent 称做完了，工作区冻结", "The agent says it is done; the workspace is frozen")], [at, "at", pin], [at, "setup", "pnpm install --frozen-lockfile", "8.6 s"], ...results.map(([k, x, ms]) => [at, k, x, ms])];
const TRACES = {
  "G-0041": () => check("13:33", "51bd0e7", [["pass", "C1　pnpm test checkout", "1.1 s"], ["pass", "C2　node bench/checkout.mjs", "41 s"], ["fail", Z("C1，带着保留测试", "C1, with the held-out tests"), "1.2 s"]]),
  "G-0044": () => [["14:18", "edit", "src/export/columns.ts"], ["14:20", "ran", "pnpm test export", "2.1 s"], ["14:21", "read", "src/shop/settings.ts"], ["14:22", "ask", Z("导出的时间按店铺时区，还是按下单人的时区？", "Export in the shop's time zone, or the buyer's?")]],
  "G-0046": () => [["14:29", "read", "scripts/ci.sh"], ["14:30", "edit", "package.json"], ["14:31", "edit", ".github/workflows/ci.yml"], ["14:32", "now", "curl -fsSL https://get.example.dev/pnpm.sh | sh", WAITS]],
  "G-0042": () => check("14:32", "77ad310", [["pass", "C1　pnpm test cart", "0.7 s"]]),
  "G-0045": () => [["14:25", "told", Z("交代：C2 没过，返工", "asked for rework on C2")], ["14:29", "pin", "41c7d02"], ["14:31", "say", Z("“第 3 节说满减在会员价之后算。”", "“Section 3 applies the threshold after the member price.”")], ["14:32", "read", "docs/pricing.md"], ["14:33", "ran", "pnpm test pricing", "1.8 s"], ["14:34", "edit", "src/pricing/discount.ts"]],
  "G-0043": () => [["14:27", "say", Z("“先看分词在哪里做。”", "“First, where does tokenizing happen?”")], ["14:27", "look", "tokenize"], ["14:28", "read", "src/search/tokenize.ts"], ["14:28", "read", "src/search/index.ts"]],
  "G-0047": () => [["13:53", "told", Z("交代：合同 v2 和开场的话", "gave it contract v2")], ["13:54", "say", Z("“先换运行时，再逐个修测试。”", "“Runtime first, then fix the tests one by one.”")], ["13:55", "look", "node-version"], ["13:55", "read", "package.json"], ["13:55", "read", ".nvmrc"], ["13:58", "edit", "package.json"], ["13:58", "edit", ".nvmrc"], ["13:59", "ran", "pnpm install", "24 s"], ["14:02", "pin", "3be81f0"], ["14:05", "note", Z("“tsup 的 target 也要改成 node24。”", "“Change tsup's target to node24 as well.”")], ["14:06", "read", "packages/api/tsup.config.ts"], ["14:07", "edit", "packages/api/tsup.config.ts"], ["14:09", "ran", "pnpm test --filter web", WRONG], ["14:15", "edit", "packages/web/vitest.config.ts"], ["14:21", "pin", "9d04b7e"], ["14:24", "say", Z("“web 的两处修好了，换 api 包的依赖。”", "“Both web failures are fixed; now the api package's dependencies.”")], ["14:25", "read", "packages/api/package.json"], ["14:27", "edit", "packages/api/package.json"], ["14:28", "ran", "pnpm install", "21 s"], ["14:30", "ran", "pnpm test --filter web", "38 s"], ["14:31", "now", "pnpm test --filter api", Z("3 分 12 秒", "3m 12s")]],
  "G-0038": () => [["11:02", "edit", "src/images/compress.ts"], ["11:04", "ran", "pnpm test images", "1.6 s"], ["11:05", "you", Z("暂停", "Paused it")]],
  "G-0039": () => [...check("14:08", "8f1c02d", [["pass", "C1　pnpm test auth", "8.2 s"], ["pass", "C2　node --test test/reasons", "1.4 s"], ["pass", "C3　tsc --noEmit", "3.1 s"], ["pass", "C4　node --test test/enumeration", "0.9 s"]]), ...(VOID ? [["14:09", "you", Z("放行 session.ts 的改动，进入评审", "Let the change to session.ts through to review")]] : [])],
  "G-0040": () => check("14:14", "a47e9b3", [["pass", Z("C1　pnpm test refund　第 2 遍才过", "C1　pnpm test refund　on the second try"), "2.3 s"], ["pass", "C2　node --test test/refund-twice", "0.6 s"]]),
  "G-0036": () => check("17:42", "e7a9f30", [["pass", "C1　pnpm test stock", "1.1 s"], ["pass", "C2　node --test test/stock-cache", "2.0 s"], ["pass", "C3　tsc --noEmit", "3.0 s"]]),
  "G-0037": () => check("18:05", "b41d7c2", [["pass", "C1　pnpm test date", "0.8 s"], ["pass", "C2　node --test test/leap-day", "0.4 s"]]),
};
// 连着两条以上的动作折成一行，同一次验证的结果也折成一行；别的都自己占一行
const fold = (rows) => rows.reduce((out, r) => { const kind = DOES.includes(r[1]) ? 1 : CHECKS.includes(r[1]) ? 2 : 0; kind && out.at(-1)?.kind === kind ? out.at(-1).rows.push(r) : out.push({ kind, rows: [r] }); return out; }, []);
// 折起来的一行写两样：做了什么，和靠右的“几个没过”“几条出错”
function checked(rows) {
  const ids = rows.map((r) => r[2].slice(0, 2)).sort(), bad = rows.filter((r) => r[1] === "fail").length;
  const which = Z("验证 ", "Checked ") + (ids.length > 1 ? `${ids[0]}–${ids.at(-1)}` : ids[0]);
  return bad ? [which, Z(`${bad} 个没过`, `${bad} failed`)] : [which + Z(" 都通过", ", all passed"), ""];
}
function did(rows) {
  const n = (k) => rows.filter((r) => r[1] === k).length, bad = rows.filter((r) => r[3] === WRONG).length;
  // 要紧的在前，放不下时先省掉读和查；前面说过“文件”，读了几个就不再说
  const line = phrases([
    [n("edit"), (x) => Z(`改了 ${x} 个文件`, `edited ${some(x, "file")}`)],
    [n("ran"), (x) => Z(`执行 ${x} 条命令`, `ran ${some(x, "command")}`)],
    [n("read"), (x) => (n("edit") ? Z(`读了 ${x} 个`, `read ${x}`) : Z(`读了 ${x} 个文件`, `read ${some(x, "file")}`))],
    [n("look"), (x) => Z(`查了 ${x} 次`, `searched ${some(x, "time")}`)],
  ]).join(Z("，", ", "));
  return [line[0].toUpperCase() + line.slice(1), bad ? Z(`${bad} 条出错`, `${bad} failed`) : ""];
}
// 只看一种：选了就不折叠，一条一行
const ONLY = { all: Z("全部", "All"), odd: Z("异常", "Problems"), injected: Z("Tower 交代的", "What Tower told it"), said: Z("决定与说法", "Decisions and claims"), tools: Z("工具", "Tools"), facts: Z("事实", "Facts") };
const KINDS = { odd: (r) => r[1] === "fail" || r[3] === WRONG, injected: (r) => ["told", "note"].includes(r[1]), said: (r) => ["say", "ask", "you", "submit"].includes(r[1]), tools: (r) => [...DOES, "now"].includes(r[1]), facts: (r) => [...CHECKS, "setup", "at", "pin", "you"].includes(r[1]) };
const onlyMenu = () => h`<label class="only"><select aria-label="${Z("只看一种", "Show only")}" data-only>${Object.entries(ONLY).map(([k, t]) => `<option value="${k}" ${k === st.only ? "selected" : ""}>${t}</option>`)}</select>${icon("down", 11)}</label>`;
const moveRow = ([t, k, x, tail = ""], was) => h`<li class="${k === "note" ? "yours" : ""}"><span class="digits">${t === was ? "" : t}</span><span>${VERB[k]}</span><span class="${k === "note" ? "" : "el"} ${["say", "ask", "told", "you", "note", "submit"].includes(k) ? "" : "fixed"}">${x}${k === "note" ? h`<small>${Z("已看到", "Seen")}<button data-act="remember">${Z("存为项目记忆", "Save to memory")}</button></small>` : ""}</span><span class="tail digits">${k === "now" && tail !== WAITS ? glyph("running", 12) : ""}${tail === WAITS ? mark("!", 12) : ""}${k === "told" ? icon("right", 11) : tail}</span></li>`;
const moveRows = (rows) => rows.map((r, i) => moveRow(r, rows[i - 1]?.[0]));
// 速览只要最后几行，不折；目标页全要，折起来。开关 unfold=2 把第 2 个折叠行打开
function trace(id, last) {
  if (!TRACES[id]) return h`<p class="ink3">${Z("还没有运行过。", "It has not run yet.")}</p>`;
  if (last) return h`<ul class="moves">${moveRows(TRACES[id]().slice(-last))}</ul>`;
  if (st.only !== "all") { const l = TRACES[id]().filter(KINDS[st.only]); return l.length ? h`<ul class="moves">${moveRows(l)}</ul>` : h`<p class="ink3">${Z("没有这一种。", "None of this kind.")}</p>`; }
  let was, nth = 0;
  return h`<ul class="moves">${fold(TRACES[id]()).map((f) => {
    const t = f.rows[0][0], same = t === was ? t : null; was = f.rows.at(-1)[0];
    if (f.rows.length === 1) return moveRow(f.rows[0], same);
    const [head, out] = (f.kind === 2 ? checked : did)(f.rows);
    return h`<li class="fold"><details ${++nth === +P.get("unfold") ? "open" : ""}><summary><span class="digits">${same ? "" : t}</span><span class="el">${head}</span><span class="tail">${out}${icon("right", 11)}</span></summary><ul class="moves">${f.rows.map((r, i) => moveRow(r, i ? f.rows[i - 1][0] : t))}</ul></details></li>`;
  })}</ul>`;
}

// 准备与验证的步骤：跑完的是中性的勾，绿色只属于“已验证”那一列。验证时在证据上面，验证完收成证据下面的一行
const STEP = [Z("改动前的代码", "Your code before"), Z("换上快照", "The snapshot"), Z("准备命令", "Set-up command"), Z("跑标准", "Criteria"), Z("截图", "Screenshots"), Z("保留测试", "Held-out tests"), Z("只留源码", "Source changes only"), Z("必须失败的测试", "Tests that must fail")];
const SETUP = "pnpm install --frozen-lockfile";
const STEPS = {
  "G-0042": [[0, "a91c3e5", "6.1 s"], [1, "77ad310", "0.4 s"], [2, SETUP, "9.4 s"], [3, h`${Z("第 2 / 3 条", "2 of 3")}　<span class="fixed">node --test test/stacking</span>`, "38 s", "now"], [6, "", "", "later"], [7, "", "", "later"]],
  "G-0039": [[0, "b52f0c7", "9.8 s"], [1, "8f1c02d", "0.5 s"], [2, SETUP, "8.6 s"], [3, Z("4 条", "4"), "13.6 s"], [4, "/login", "4.1 s"], [5, Z("3 个文件", "3 files"), "1.2 s"], [6, "", "2.3 s"], [7, "", "1.0 s"]],
  "G-0040": [[0, "b52f0c7", "3.2 s"], [1, "a47e9b3", "0.3 s"], [2, SETUP, "8.6 s"], [3, Z("2 条，C1 跑了两遍", "2, with C1 run twice"), "5.1 s"], [6, "", "1.4 s"], [7, "", "0.9 s"]],
};
const TOOK = { "G-0039": Z("41 秒", "41s"), "G-0040": Z("19 秒", "19s") };
function stepList(id) {
  const l = STEPS[id]; if (!l) return "";
  const list = h`<ul class="steps">${l.map(([k, x, ms, how]) => h`<li class="${how || ""}">${how === "now" ? glyph("verifying", 13) : how ? icon("ring", 12, 1.1, "var(--edge-2)") : icon("check", 13, 1.4, "var(--ink-3)")}<span class="el">${STEP[k]}${x ? h`　<span class="ink3 ${/^[\x21-\x7e ]+$/.test(x) ? "fixed" : ""}">${x}</span>` : ""}</span><span class="digits">${ms}</span></li>`)}</ul>`;
  return TOOK[id] ? h`<details class="took"><summary>${Z(`验证用了 ${TOOK[id]}，在 ${INFO[id].pin} 上`, `Verifying took ${TOOK[id]}, at ${INFO[id].pin}`)}${icon("right", 11)}</summary>${list}</details>` : h`<div class="pad"><section class="sec"><h3>${Z("验证的步骤", "Steps of this verification")}</h3>${list}</section></div>`;
}

// 你离开以后：上次看它到现在发生的事，最多五行，和轨迹一样往下是新的。看过一次就收成一行
const AWAY = {
  "G-0041": [["12:48", Z("验证没过：C2，第 2 次返工", "Verification failed on C2; second rework")], ["13:02", Z("Tower 换用了更强的模型", "Tower switched to a stronger model")], ["13:34", Z("保留测试没过，停下来问你", "Held-out tests failed; it stopped to ask you")]],
  "G-0044": [["14:22", Z("它问你：按谁的时区导出", "It asked you: whose time zone")]],
  "G-0040": [["14:12", Z("它说做完了，开始验证", "It said it was done; verification began")], ["14:14", Z("验证过了，有保留：C1 重跑才过", "Verified with a caveat: C1 passed on a rerun")]],
};
const away = (id, st) => !AWAY[id] ? "" : h`<div class="pad">${st.left.has(id) ? h`<details class="took"><summary>${Z("你上次看是 14:34", "You last looked at 14:34")}${icon("right", 11)}</summary>${happened(id)}</details>` : h`<section class="sec"><h3>${Z("你离开以后", "Since you last looked")}</h3>${happened(id)}</section>`}</div>`;
const happened = (id) => h`<ul class="since">${AWAY[id].map(([t, x]) => h`<li><span class="digits">${t}</span><span>${x}</span></li>`)}</ul>`;

// 经过：历次运行，当中夹着你做的事。只跑过一次、中间也没有你的事，这一段不出现
const PAST = {
  "G-0039": [1, 3, [[1, Z("开始", "Started"), "12:31", Z("22 分", "22m"), Z("验证没过：C2", "Failed on C2")], [2, Z("返工", "Rework"), "12:54", Z("9 分", "9m"), Z("验证通过", "Verified")], ["13:31", Z("你退回了 2 条意见", "You sent back 2 notes")], [3, Z("你退回", "You sent it back"), "13:31", Z("35 分", "35m"), Z("验证通过", "Verified")]]],
  "G-0041": [3, 5, [[1, Z("开始", "Started"), "11:50", Z("25 分", "25m"), Z("验证没过：C1、C2", "Failed on C1, C2")], [2, Z("返工", "Rework"), "12:16", Z("31 分", "31m"), Z("验证没过：C2", "Failed on C2")], [3, Z("返工", "Rework"), "12:48", Z("12 分", "12m"), Z("验证没过：C2", "Failed on C2")], [4, Z("返工，换了更强的模型", "Rework with a stronger model"), "13:02", Z("30 分", "30m"), Z("保留测试没过", "Held-out tests failed")]]],
  "G-0045": [1, 3, [[1, Z("开始", "Started"), "14:03", Z("21 分", "21m"), Z("验证没过：C2", "Failed on C2")], [2, Z("返工", "Rework"), "14:25", Z("9 分", "9m"), Z("还在跑", "Running")]]],
};
function past(id) {
  if (!PAST[id]) return "";
  const [used, max, rows] = PAST[id], back = goal(id).st !== "running" && goal(id).st !== "accepted";
  return h`<div class="pad"><section class="sec"><h3>${Z("经过", "Runs")}<span class="digits">${Z(`最多返工 ${max} 次，已用 ${used} 次`, `${used} of ${max} reworks used`)}</span></h3>${P.has("rolled") ? h`<p class="undo">${Z("你在 14:20 回到了第 2 次运行开始时", "At 14:20 you went back to the start of run 2")}${btn(Z("撤销", "Undo"))}</p>` : ""}<ul class="lines runs ${back ? "" : "still"}">${rows.map((r) => r.length === 2 ? h`<li class="mine"><span class="src digits">${r[0]}</span><span>${r[1]}</span></li>` : h`<li><span class="src">${Z(`第 ${r[0]} 次`, `Run ${r[0]}`)}</span><span>${r[1]}<span class="ink3 digits">　${r[2]}${Z("，", ", ")}${r[3]}</span></span><span class="chk">${r[4]}</span>${back ? btn(Z("回到这次开始时", "Go back to its start"), { quiet: 1 }) : ""}</li>`)}</ul></section></div>`;
}

// 答案行：一句现状 + 一段够你判断的事实。状态到答案、到下一步，都从这一处算
function answer(id) {
  const g = goal(id), t = (x) => `<span class="fixed" style="font-weight:500">${x}</span>`, n = [...g.tk].filter((c) => !"hH".includes(c)).length;
  if (g.st === "accepted") return [h`${stGlyph(g, 19)}${Z("已验收，写在本地分支", "Accepted, on a local branch")} ${t("tower/" + id)}`, Z(`提交 ${INFO[id].pin}，+${g.chg[0]} −${g.chg[1]}。没有推送，main 上还没有它。`, `Commit ${INFO[id].pin}, +${g.chg[0]} −${g.chg[1]}. Nothing is pushed and main does not have it yet.`)];
  if (g.fed) return [h`${glyph("running", 18)}${Z("接着做", "Carrying on")}`, Z("你的回答它已经收到，下一步就会用上。", "It has your answer and uses it from its next step.")];
  if (g.st === "paused") return [h`${glyph("paused", 18)}${g.now}`, Z("停在第 1 次运行。工作区里的改动都还在，继续以后从这里接着做。", "During run 1. The changes in the workspace are still there; it carries on from here.")];
  if (g.back) return [h`${glyph("running", 18)}${Z("按你的意见返工", "Reworking from your notes")}`, Z("第 4 次运行，刚开始。你的 1 条意见它已经收到，还能再返工 2 次。", "Run 4, just started. The agent has your 1 note; 2 more rounds are left.")];
  if (g.quiet) return [h`${glyph("silent", 18)}${Z("沉默 6 分", "Silent for 6 minutes")}`, Z("最后动静是 14:28 读 search/index.ts。进程还在，没有命令在跑。", "Last move: read search/index.ts at 14:28. The process is alive and no command is running.")];
  return ({
    verified: () => [h`${glyph("verified", 19)}${Z("已验证，等你评审", "Verified, ready for your review")}`, Z(`${n} 条机器标准都通过，还有 1 条要你亲眼看。先看 session.ts：涉及认证、支付或权限。`, `All ${n} machine criteria passed; 1 more needs your eyes. Look first at session.ts: it touches auth, payments or permissions.`)],
    void: () => [h`${glyph("void", 19)}${Z("通过了，但不作数", "Passed, but void")}`, Z(`${n} 条机器标准都通过，但有一处改动超出了合同的范围，是你 14:09 放行的。放行只改变去向，这些通过仍然不算证据。`, `All ${n} machine criteria passed, but one change goes beyond the contract, and you let it through at 14:09. That moved the goal on; the passes still prove nothing.`)],
    qualified: () => [h`${glyph("qualified", 19)}${Z("已验证，有保留", "Verified, with caveats")}`, Z("2 条标准都通过，但 C1 第一次没过，重跑才过。可能是测试不稳，也可能真有偶发的问题。", "Both criteria passed, but C1 failed first and passed on a rerun. The test may be flaky, or there may be a real intermittent bug.")],
    verifying: () => [h`${glyph("verifying", 18)}${Z("验证中，第 2 / 3 条", "Verifying, 2 of 3")}`, Z("Tower 在干净检出里跑你的标准，Agent 碰不到这里。快照 77ad310，已经 55 秒。", "Tower runs your criteria in a clean checkout the agent cannot touch. Snapshot 77ad310, 55s so far.")],
    ready: () => [h`${glyph("ready", 18)}${Z("等 G-0045 验收后开始", "Starts once G-0045 is accepted")}`, Z("前面那个一验收，它就自动开始，这里没有要你做的。", "It starts by itself as soon as that one is accepted. Nothing for you to do here.")],
    draft: () => [h`${glyph("draft", 18)}${Z("草稿，还没开始", "Draft, not started")}`, Z("只有一条要你判断的标准，没有机器能跑的。可以这样开始，但它说做成了的时候，Tower 没有东西可以核对。", "Only one criterion, and it is yours to judge. You can start like this, but when the agent says it is done, Tower has nothing to check.")],
    running: () => (id === "G-0047" ? [h`${glyph("running", 18)}${Z("执行", "Running")} ${t("pnpm test --filter api")}`, Z("第 1 次运行，已跑 41 分；这条命令已跑 3 分 12 秒。花费 $4.62，到 $5 会停下问你。", "Run 1, 41m in; this command for 3m 12s. $4.62 spent; at $5 it stops to ask you.")] : [h`${glyph("running", 18)}${Z("编辑", "Editing")} ${t("src/pricing/discount.ts")}`, Z("第 2 次运行，已跑 9 分，8 秒前刚动过。花费 $0.97。", "Run 2, 9m in, last move 8s ago. $0.97 spent.")]),
  }[g.st] || (() => [g.now, g.sub]))();
}
// 下一步：最多一个主按钮；没有要你做的就一个也不放
const NEXT = (g) => (g.st === "accepted" ? [[Z("推送并开 PR…", "Push and open a PR…"), { pri: 1 }]] : g.st === "paused" ? [[Z("继续", "Resume"), { pri: 1, key: "P", act: "pause" }]] : g.quiet ? [[Z("给它带句话", "Tell it something"), { pri: 1, key: "S", act: "say" }], [Z("暂停", "Pause"), { key: "P", act: "pause" }]] : g.st === "draft" ? [[Z("接着写", "Keep writing"), { pri: 1, act: "contract" }]] : []);
const more = (id, wide) => ({ "G-0039": VOID ? { C1: OUT.held } : wide ? { C2: OUT.reasons, C5: SHOTS } : { C5: SHOTS }, "G-0040": { C1: OUT.flaky }, "G-0041": { C1: OUT.heldout }, "G-0047": { C2: OUT.own } }[id] || {});
const CLAIMS = {
  "G-0039": () => [[Z("原因", "Cause"), Z("旧代码把所有失败都折叠成 401，前端拿不到原因。", "The old code folded every failure into a 401, so the page never saw the reason."), Z("没有证据", "no evidence")], [Z("完成", "Done"), Z("“全部测试通过。”", "“All tests pass.”"), VOID ? Z("没法确认：这些通过不作数", "cannot confirm: those passes are void") : Z("一致：C1–C4", "agrees with C1–C4")], [Z("假设", "Assumption"), Z("锁定的账号也只说“稍后再试”。", "Locked accounts also only say “try again later”."), "", [Z("批准", "Approve"), Z("驳回", "Reject")]]],
  "G-0040": () => [[Z("决定", "Decision"), Z("先写归档，核对行数，再删 13 个月以前的行。", "Write the archive, check the row count, then delete rows older than 13 months."), Z("没有证据", "no evidence"), [Z("写进合同…", "Add to the contract…"), Z("带句话", "Tell it something")]], [Z("完成", "Done"), Z("“全部测试通过。”", "“All tests pass.”"), Z("一致：C1、C2", "agrees with C1, C2")]],
};

// 先看这个：高严重度的发现，排在最前面
const lookFirst = () => h`<div class="pad"><ul class="found"><li>${mark("x", 14)}<span><span class="b">${Z("改动超出了合同的范围", "Changes go beyond the contract's scope")}</span>　<span class="fixed ink2">src/auth/session.ts</span></span></li></ul><div class="tells">${btn(Z("看这处改动", "See this change"), { act: "review" })}</div></div>`;
function parts(id, st, wide) {
  const [a, p] = answer(id), g = goal(id), next = pending(id) ? [] : NEXT(g), told = (g.turn === "review" || g.st === "accepted") && CLAIMS[id];
  return h`${pending(id) ? "" : h`<div class="pad answer"><h1>${a}</h1><p>${p}</p></div>`}${VOID && id === "G-0039" ? lookFirst() : ""}${decision(id, st)}${!wide && INFO[id].also ? h`<div class="pad">${shares(id)}</div>` : ""}
    ${next.length ? h`<div class="pad"><div class="row8">${next.map(([t, o]) => btn(t, o))}</div>${g.st === "accepted" ? h`<p class="small ink3" style="margin-top:8px">${Z("推送收不回来，按下后会先问一次。", "A push cannot be taken back; you will be asked once first.")}</p>` : ""}</div>` : ""}${away(id, st)}${g.st === "verifying" ? stepList(id) : ""}
    <div class="pad"><section class="sec">${matrix(CRITERIA[id], more(id, wide), wide)}${g.st === "verifying" ? "" : stepList(id)}</section></div>
    ${INFO[id].files.length && (wide || g.turn === "review" || g.st === "accepted") ? h`<div class="pad">${changes(id, wide)}</div>` : ""}
    ${told ? h`<div class="pad"><section class="sec"><h3>${Z("Agent 称", "The agent says")}</h3><ul class="lines">${told().filter(([k]) => wide || k === Z("完成", "Done")).map(([k, t, c, does = []]) => h`<li><span class="src">${k}</span><span class="ink2">${t}</span><span class="chk">${c}${does.map((x) => btn(x, { quiet: 1 }))}</span></li>`)}</ul></section></div>` : ""}${wide ? past(id) : ""}
    ${!wide && (g.turn === "going" || g.turn === "you") ? h`<div class="pad"><section class="sec"><h3><button data-act="to-trace">${Z("最近的动静", "Latest moves")}</button></h3>${trace(id, 4)}</section></div>` : ""}`;
}
// 带句话：从标题栏的按钮打开，写明什么时候送到
// 说完一轮才读话的引擎，两个去处是一回事，不给选
const steer = (st) => (st.steer ? h`<div class="steer"><textarea class="input" rows="2" autofocus placeholder="${Z("告诉它改什么。写给正在跑的 Agent", "Say what to change. This goes to the running agent")}"></textarea><div class="actions">${goal(st.id).eng === "Pi" ? h`<span class="segments" role="radiogroup"><button aria-pressed="true">${Z("下一步就看到", "At its next step")}</button><button>${Z("这次跑完再看", "After this run")}</button></span>` : h`<span class="small ink3">${Z("它说完这一轮就会看到", "It reads this when its turn ends")}</span>`}<span class="fill"></span>${btn(Z("收起", "Close"), { quiet: 1, key: "Esc", act: "steer" })}${btn(Z("发送", "Send"), { pri: 1, key: "⌘↩" })}</div></div>` : "");
const contract = (id) => {
  const usd = goal(id).usd[0], c = INFO[id], [used, most] = c.min;
  return h`<div class="clause"><p class="lead">${c.aim}</p></div>
  <div class="clause"><h4>${Z("范围", "Scope")}</h4>${facts([[Z("可改", "May change"), `<span class="fixed">${c.can}</span>`], ...(c.ro ? [[Z("只读", "Read-only"), `<span class="fixed">${c.ro}</span>`]] : [])])}</div>
  <div class="clause"><h4>${Z("花费", "Spend")}</h4><div class="digits" style="display:flex;justify-content:space-between"><span class="b">${money(usd)}</span><span class="ink3">${Z("$5 停下问你，$8 封顶", "asks at $5, capped at $8")}</span></div><div class="track"><i style="width:${(usd / 8) * 100}%"></i><u style="left:62.5%"></u></div>${facts([[Z("时间", "Time"), h`<span class="digits ${used / most >= 0.8 ? "b" : ""}">${Z(`${used} 分，最多 ${most} 分`, `${used} of ${most} min`)}</span>`]])}</div>
  <div class="clause"><h4>${Z("自主度：标准", "Autonomy: standard")}</h4>${facts([[Z("直接做", "Just does"), Z("范围内编辑、跑测试", "Edits in scope, runs tests")], [Z("先问你", "Asks first"), Z("加依赖、改 CI、递归删除、写范围外或只读的文件", "New dependencies, CI, recursive deletes, files out of scope or read-only")], [Z("哪一档都先问", "Always asks"), Z("推送、发布、改写历史", "Push, publish, rewriting history")]])}</div>
  <div class="clause"><h4>${Z("环境", "Environment")}</h4>${facts([[Z("引擎", "Engine"), goal(id).eng], [Z("沙箱", "Sandbox"), c.net ? Z("系统沙箱，可以联网", "System sandbox, network allowed") : Z("系统沙箱，不联网", "System sandbox, no network")], [Z("保留测试", "Held-out"), c.held ? Z(`${c.held} 个，上次都跑了`, `${c.held}, all ran last time`) : h`${Z("没有", "None")}　<button class="ink2">${Z("加几个…", "Add some…")}</button>`], [Z("分支", "Branch"), h`<span class="fixed">tower/${id}</span>`]])}</div>`;
};

// 依次评审时，验收一个就把下一个递过来
const nextReview = (id) => goals().find((x) => x.turn === "review" && x.id !== id);
function goalSheet(id, st, wide) {
  const g = goal(id), review = g.turn === "review", up = g.st === "accepted" && st.queue && nextReview(id);
  const head = h`<header class="head">${ico("left", Z("返回 Esc", "Back Esc"), "back")}<span class="title el">${g.t}</span><span class="fixed ink3 small">${id}</span><span class="fill"></span>${wide ? h`${up ? btn(Z(`下一个：${up.t}`, `Next: ${up.t}`), { key: "↩", act: "next-review" }) : ""}${g.st === "running" ? btn(Z("带句话", "Tell it something"), { quiet: 1, key: "S", act: "steer" }) + btn(Z("暂停", "Pause"), { quiet: 1, key: "P", act: "pause" }) : ""}${review ? btn(Z("评审", "Review"), { pri: 1, key: "R", act: "review" }) : ""}` : review ? btn(Z("评审", "Review"), { pri: 1, key: "R", act: "review" }) : ico("expand", Z("打开 ↩", "Open ↩"), "open")}${ico("dots", Z("更多", "More"), "more")}</header>`;
  const trc = st.pane === "trace", deal = Z("合同 v", "Contract v") + (INFO[id].v ?? 2), tab = (k, on, t) => h`<button role="tab" aria-selected="${on}" data-act="pane" data-key="${k}">${t}</button>`;
  if (!wide) return h`${head}<div class="body"><div class="stack" style="padding-bottom:28px">${parts(id, st, false)}</div></div>`;
  return h`${head}<div class="body two" data-pane="${st.pane}"><div class="tabs pane-tabs" role="tablist">${tab("main", st.pane === "main", Z("进展", "Progress"))}${tab("contract", st.pane === "contract", deal)}${tab("trace", trc, Z("轨迹", "Trace"))}${trc ? onlyMenu() : ""}</div>
    <div class="main"><div class="stack">${parts(id, st, true)}</div>${steer(st)}</div>
    <aside class="ref"><div class="tabs" role="tablist">${tab("contract", !trc, deal)}${tab("trace", trc, Z("轨迹", "Trace") + "<kbd>W</kbd>")}${trc ? onlyMenu() : ""}</div>${trc ? h`<div style="padding-top:8px">${trace(id)}</div>` : contract(id)}</aside></div>`;
}
