// 目标列表：窗口宽时它就是看板，纸盖上来后它就是侧栏。永远不卸载、不重排。
// 组内先来的在上，新来的接在末尾；轮到你的两行高，其余一行高，开合纸时高度不变。
const calm = (g) => (g.quiet ? Z("沉默 6 分", "Silent 6m") : g.usd[0] / g.usd[1] >= 0.8 ? Z("快到上限", "Near the cap") : "");
const strip = (g, sel) => {
  const mine = g.turn === "you" || g.turn === "review", odd = calm(g);
  return h`<li class="strip ${g.unread ? "unread" : ""}" role="option" ${g.unread ? `aria-description="${Z("有你没看过的变化", "Changed since you looked")}"` : ""} data-goal="${g.id}" aria-selected="${g.id === sel}" tabindex="${g.id === sel ? 0 : -1}">
  <span class="c-goal"><span class="slot">${goalGlyph(g)}</span><span class="line"><span class="title fade">${g.t}</span>${mine ? "" : h`<span class="tail slim">${odd || ticks(g.tk)}</span><span class="tail wide">${g.prj}<span class="fixed gap">${g.id}</span></span>`}</span>${mine ? h`<span class="under"><span class="el fill slim">${g.slim}</span><span class="el fill wide"><span class="fixed">${g.id}</span><span class="gap">${g.prj}</span><span class="gap">${g.eng}</span></span>${g.turn === "you" ? h`<span class="slim digits">${g.wait}</span>` : h`<span class="slim">${ticks(g.tk)}</span>`}</span>` : ""}</span>
  <span class="c-now"><span class="fit"><span>${g.now}${g.tg ? ` <span class="fixed ink2">${g.tg}</span>` : ""}${g.tail ? `<span class="ink2">　${g.tail}</span>` : ""}</span>${mine || !g.sub ? "" : `<span class="ink3">${g.sub}</span>`}</span>${mine ? `<span class="el sub" style="display:block">${g.sub}</span>` : ""}</span>
  <span class="c-ev">${mine ? h`${ticks(g.tk)}<span class="sub" style="display:block">${proof(g.tk)}</span>` : h`<span class="one">${ticks(g.tk)}<span class="sub">${proof(g.tk, 1)}</span></span>`}</span>
  <span class="c-chg">${delta(g.chg)}</span>
  <span class="c-usd digits ${g.usd[0] / g.usd[1] >= 0.8 ? "near" : ""}">${g.usd[0] ? h`${money(g.usd[0])}${g.usd[0] / g.usd[1] >= 0.8 ? `<span class="ink3"> / $${g.usd[1]}</span>` : ""}` : ""}</span>
  <span class="c-age digits">${g.age}</span></li>`;
};

function brief() {
  if (EMPTY) return [Z("还没有目标", "No goals yet"), Z("按 N，用一句话写下你要的结果。", "Press N and say the result you want in one sentence.")];
  const n = items().length;
  if (!n) return [Z("没有事需要你", "Nothing needs you"), Z("4 个在进行，最近一次动静 8 秒前；2 个等你评审。", "4 in progress, last move 8s ago; 2 ready to review.")];
  const { wait } = goal(items()[0][0]), rush = items().findIndex(([, k]) => k === "G-0046") > 0 ? `<button data-act="rush">${Z("批准一条命令", "approve a command")}</button>` : "";
  return [Z(`${n} 件事需要你`, `${n} thing${n > 1 ? "s" : ""} need${n > 1 ? "" : "s"} you`), Z(`最久的等了 ${wait}${rush && "，最急的是" + rush}。你离开的 24 分里，<b>2 个停下来问你</b>，<b>1 个验证通过</b>。`, `The oldest has waited ${wait}${rush && "; most urgent: " + rush}. While you were away for 24m, <b>2 stopped to ask</b> and <b>1 passed verification</b>.`)];
}
// 组里的次序：先来的在上；“需要你”里只剩假设要确认的，它没有停下，排在后面
const only = (g) => { const l = g.turn === "you" ? todo(g.id) : []; return l.length > 0 && l.every((k) => DECISIONS[k].soft); };
const inGroup = (k) => goals().filter((g) => g.turn === k).toSorted((a, b) => only(a) - only(b));

// 能收起的三组。一行不是按钮，是 listbox 里的一项；组名上的按钮在 listbox 外面
const FOLDS = ["later", "held", "done"];
function fleet({ sel, page, fold = new Set() }) {
  const [title, sub] = brief();
  const groups = GROUPS.map(([k, name]) => [k, name, inGroup(k)]).filter(([k, , l]) => l.length || (k === "you" && LATER.n && !EMPTY));
  return h`<div class="bar">${P.has("hush") ? h`<button class="badge" style="margin-right:4px">${icon("clock", 13)}${Z("免打扰到 08:00，压着 2 件", "Quiet until 08:00, 2 held back")}</button>` : ""}${ico("search", Z("找目标或命令 ⌘K", "Find a goal or command ⌘K"), "palette")}</div>
  <div class="zone"><nav class="nav" aria-label="${Z("主要操作", "Main actions")}"><button class="${page === "new" ? "on" : ""}" data-act="new">${icon("plus")}${Z("新目标", "New goal")}<kbd>N</kbd></button><button>${icon("folder")}${Z("全部项目", "All projects")}<span class="fill"></span>${icon("down", 13)}</button></nav>
  <div class="brief"><h1>${title}</h1><p class="el">${sub}</p></div></div>
  <div class="list"><button class="signpost" data-act="top" tabindex="-1">${icon("up", 13)}<span class="el"></span></button>${groups.map(([k, name, l], i) => h`<section class="group" data-turn="${k}"><header><h2>${FOLDS.includes(k) ? h`<button data-act="fold" data-key="${k}" aria-expanded="${!fold.has(k)}"><span id="t-${k}">${name}</span><span class="digits">${l.length}</span>${fold.has(k) ? icon("right", 11) : ""}</button>` : h`<span id="t-${k}">${name}</span><span class="digits">${l.length || ""}</span>`}${k === "review" && l.length > 1 ? h`<button class="act" data-act="review-all">${Z("依次评审", "Review each")}<kbd>⇧R</kbd></button>` : ""}</h2>${i === 0 ? h`<span class="headcol"></span><span class="headcol">${Z("证据", "Evidence")}</span><span class="headcol r far">${Z("改动", "Change")}</span><span class="headcol r far">${Z("花费", "Spend")}</span><span class="headcol r">${Z("最近", "Latest")}</span>` : ""}</header><ul class="rows" role="listbox" aria-labelledby="t-${k}">${fold.has(k) ? "" : l.map((g) => strip(g, sel))}</ul>${k === "you" && LATER.n ? h`<button class="aside small">${icon("clock", 13)}<span>${Z(`推迟到 ${LATER.at}`, `Put off until ${LATER.at}`)}</span><span class="digits">${LATER.n}</span></button>` : ""}</section>`)}</div>
  <footer class="foot"><button class="${page === "learning" ? "on" : ""}" data-act="learning">${icon("book")}${Z("学习", "Learning")}<span class="digits">${EMPTY ? "" : 3 - Object.keys(st.learned).length || ""}</span></button><button class="${page === "operations" ? "on" : ""}" data-act="operations">${icon("clock")}${Z("运维", "Operations")}<span class="digits">${EMPTY ? "" : 1}</span></button><span class="fill"></span><button class="${page === "settings" ? "on" : ""}" data-act="settings" aria-label="${Z("设置", "Settings")}">${icon("sliders")}</button><button class="aux" data-act="keys" aria-label="${Z("全部按键", "All keys")}">${icon("keys")}</button></footer>`;
}
