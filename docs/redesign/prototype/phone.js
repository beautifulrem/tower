// 手机页：只答“有没有事要我决定”，别的给一眼。放宽范围的决定只能在 Mac 上做。
// 开关 elsewhere：眼前这件刚在电脑上被答掉
const DONE = P.has("elsewhere") ? "G-0044" : "";
if (DONE) Object.assign(goal(DONE), { turn: "going", now: Z("接着做", "Carrying on") });
const S = { open: DONE || P.get("open") || goals().find((g) => g.turn === "you")?.id, pick: P.has("pick") ? +P.get("pick") : null };
// 会放宽权限、或泄露保留测试的选项不在手机上给；写明去哪里做
const DESK = { "G-0046": [1, Z("“允许”要在 Mac 上按", "“Allow” is pressed on the Mac")], "G-0041": [2, Z("“把失败输出给 Agent 看”要在 Mac 上选", "Showing the agent the output is chosen on the Mac")] };
const off = () => OFFLINE;
const row = (g) => h`<li><button class="prow" data-go="${g.id}"><span class="slot">${off() ? '<span class="ink3">–</span>' : goalGlyph(g, 15)}</span><span class="fill"><span class="pt el">${g.t}</span><span class="ps el">${g.prj}　${off() ? Z("14:31 时：", "At 14:31: ") : ""}${g.now}${g.tg ? " " + g.tg : ""}</span></span>${off() ? "" : ticks(g.tk)}</button></li>`;
function card(id) {
  const d = DECISIONS[id], g = goal(id);
  const opts = d.opts.filter((o) => o.k !== DESK[id]?.[0]);
  return h`<section class="dec"><header>${mark("!", 14)}<span>${d.kind}</span><span class="r digits">${d.wait}</span></header><div class="in"><p class="from el">${g.prj}　${g.t}</p><h2 class="q">${d.q}</h2>${d.before()}
    <div class="opts" role="radiogroup">${opts.map((x) => { const k = d.opts.indexOf(x); return h`<button class="opt" role="radio" aria-checked="${S.pick === k}" data-opt="${k}"><span class="dot"></span><span><span class="t">${x.t}</span>${x.s ? `<small>${x.s}</small>` : ""}</span>${x.tag ? `<span class="tag">${x.tag}</span>` : ""}</button>${S.pick !== k ? "" : x.ph ? `<textarea class="input" rows="3" placeholder="${x.ph}"></textarea>` : x.note ? `<textarea class="input" rows="2" placeholder="${x.note}"></textarea>` : ""}`; })}</div>
    ${DESK[id] ? h`<p class="desk">${icon("mac", 15, 1.2, "var(--ink-3)")}<span>${DESK[id][1]}</span></p>` : ""}</div></section>`;
}
function home() {
  const by = (t) => goals().filter((g) => g.turn === t), you = by("you"), rest = you.filter((g) => g.id !== S.open), o = DECISIONS[S.open]?.opts[S.pick];
  const sec = (name, list, note = "") => (list.length ? h`<section class="pg"><h3>${name}<span class="digits">${list.length}</span>${note ? `<span class="r">${note}</span>` : ""}</h3><ul>${list.map(row)}</ul></section>` : "");
  return h`<header class="top"><h1>${off() ? Z("连不上你的 Mac", "Cannot reach your Mac") : you.length ? Z(`${you.length} 件事需要你`, `${you.length} thing${you.length > 1 ? "s need" : " needs"} you`) : Z("没有事需要你", "Nothing needs you")}</h1><p>${off() ? Z("下面是 14:31 的情况。目标可能还在 Mac 上跑，这里只是看不到。", "This is how things stood at 14:31. Goals may still be running on the Mac; this page just cannot see them.") : Z(`刚刚更新，${by("going").length} 个在进行`, `Just updated, ${by("going").length} in progress`)}</p>${off() ? h`<div style="margin-top:12px">${btn(Z("现在重试", "Retry now"), { pri: 1 })}</div>` : ""}</header>
  ${DONE ? h`<div class="done-line" role="status"><span class="fill"><span class="b" style="color:var(--ink)">${Z("已在电脑上回答：店铺时区", "Answered on the Mac: the shop's zone")}</span><span class="ps">${Z("14:32　你在这里写的话还留着", "14:32; what you typed here is kept")}</span></span></div>` : off() || !you.length ? "" : card(S.open)}
  ${off() ? sec(Z("上次看到的", "Last seen"), goals().filter((g) => g.turn !== "done")) : h`${rest.length ? sec(Z("接着", "Next"), rest) : ""}${LATER.n ? h`<p class="put">${icon("clock", 15)}${Z(`推迟到 ${LATER.at}`, `Put off until ${LATER.at}`)}<span class="digits">${LATER.n}</span></p>` : ""}${sec(Z("待评审", "To review"), by("review"), Z("在 Mac 上评审", "Review on the Mac"))}${sec(Z("进行中", "In progress"), by("going"))}${sec(Z("未开始", "Not started"), by("later"))}${sec(Z("已暂停", "Paused"), by("held"))}`}
  ${o ? h`<footer class="act"><span class="el fill">${o.t}</span>${btn((o.danger ? Z("按两次：", "Twice: ") : "") + (o.send || Z("发送", "Send")), { pri: !o.danger, act: "send", off: o.ph })}</footer>` : ""}`;
}
function one(id) {
  const g = goal(id), [a, p] = answer(id), rows = CRITERIA[id] || [];
  // 只有一列，所以结果的字说清是谁跑的
  const SAID = { ...SAY, pass: Z("已验证通过", "verified"), seen: Z("Agent 那里过了，还没验证", "passed for the agent, not verified"), noseen: Z("Agent 那里没过", "failed for the agent") };
  return h`<header class="pbar"><button class="ico" data-go="">${icon("left", 18)}</button><span class="el fill b">${g.t}</span></header><div class="ppad"><h1 class="ph1">${a}</h1><p class="ink2">${p}</p></div>
  <section class="pg"><h3>${Z("标准", "Criteria")}<span class="r">${proof(g.tk)}</span></h3><ul class="pc">${rows.map(([c, t, , , o, v, tm]) => h`<li>${v ? M[v]() : o ? M[o]() : icon("ring", 14, 1.1, "var(--ink-3)")}<span class="fill">${t}</span><span class="small ink3">${v ? SAID[v] : o ? SAID[o] : Z("还没跑", "not run")}</span></li>`)}</ul></section>
  ${g.st === "running" ? h`<footer class="act"><span class="small ink3 fill">${Z("带句话要在 Mac 上写", "To tell it something, use the Mac")}</span>${btn(Z("暂停", "Pause"))}</footer>` : g.turn === "held" ? h`<footer class="act"><span class="fill"></span>${btn(Z("继续", "Resume"), { pri: 1 })}</footer>` : ""}`;
}
// #/G-0047 是页面；# 后面正好 64 位十六进制的才是配对的令牌（真的页面收下后立刻从地址里去掉）
function draw() { const id = /^#\/(G-\d+)$/.exec(location.hash)?.[1]; document.querySelector("#app").innerHTML = goal(id) ? one(id) : home(); }
document.addEventListener("click", (e) => {
  const t = e.target.closest("[data-opt],[data-go]"); if (!t) return;
  if (t.dataset.opt) { S.pick = +t.dataset.opt; return draw(); }
  const id = t.dataset.go; if (id && DECISIONS[id]) { S.open = id; S.pick = null; location.hash = "/"; draw(); scrollTo(0, 0); } else location.hash = "/" + id;
});
addEventListener("hashchange", () => { draw(); scrollTo(0, 0); });
draw();
