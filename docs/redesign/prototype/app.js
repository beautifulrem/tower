// 状态与按键。地址写在 # 后面，和 2-structure.md §2.3 的表相同：
// /  /g/ID?peek&item=…  /g/ID?pane=trace  /g/ID/review?scope=sent  /g/ID/contract  /new …
const st = { sheet: "none", id: null, left: new Set(), page: null, sel: goals()[0]?.id, item: null, walk: false, pick: null, armed: false, words: {}, only: P.get("trace") ?? "all", sent: {}, rv: {}, learned: {}, fold: new Set(P.get("fold")?.split(",")), queue: P.has("queue"), steer: P.has("steer"), gate: P.has("gate"), pane: "main", float: null, said: null };
const win = document.querySelector(".win"), $fleet = document.querySelector(".fleet"), $sheet = document.querySelector(".sheet"), $float = document.querySelector("#float");
// 现在在哪：list、peek、goal、review，或者盖着的那一页（new、learning、contract……）
const place = () => st.page ?? (st.sheet === "none" ? "list" : st.sheet);
const unpick = () => Object.assign(st, { pick: null, armed: false });
function read() {
  const [path, q] = (location.hash.slice(1) || "/").split("?"), [, a, id, sub] = path.split("/");
  const was = st.sheet + st.id + st.page;
  st.page = null;
  if (a === "g" && goal(id)) show(id, sub, new URLSearchParams(q));
  else if (PAGES[a]) Object.assign(st, { page: a, sheet: "goal", pane: "main" });
  else { st.sheet = "none"; unpick(); }
  render(was !== st.sheet + st.id + st.page && (was.startsWith("none") || st.sheet !== "peek"));
}
// 换了目标，上一个的标签、只看一种、带句话都不跟过来；换了一件事或收起了纸，选中的就不算了，写的字还在
function show(id, sub, query) {
  const item = query.get("item");
  if (st.id && st.id !== id) { st.left.add(st.id); Object.assign(st, { pane: "main", steer: false, only: "all" }); }
  if (st.id !== id || item !== st.item) unpick();
  Object.assign(st, { id, sel: id, item, pane: query.get("pane") ?? st.pane, sheet: sub === "review" ? "review" : query.has("peek") ? "peek" : "goal" });
  if (sub === "contract") st.page = "contract";
  if (query.has("scope")) rv(id).since = query.get("scope") === "sent";
  goal(id).unread = 0;
}
function render(enter, jump) {
  win.dataset.sheet = st.page === "welcome" ? "whole" : st.sheet;
  drawList();
  drawSheet(jump);
  if (enter) { $sheet.classList.remove("enter"); void $sheet.offsetWidth; $sheet.classList.add("enter"); }
  $float.innerHTML = (st.float ? `<div class="scrim">${FLOATS[st.float]()}</div>` : "") + (st.said ? receipt(st.said) : "");
  $float.querySelector("input")?.focus();
}
// 滚到哪、焦点在不在里面，都留着；换了一行，新的那行一定看得见
function drawList() {
  const old = $fleet.querySelector(".list"), top = old?.scrollTop ?? 0, inside = old?.contains(document.activeElement);
  $fleet.innerHTML = fleet({ sel: st.page && st.page !== "contract" ? null : st.sel, page: st.page, fold: st.fold });
  const list = $fleet.querySelector(".list"), row = list.querySelector("[aria-selected=true]");
  list.scrollTop = top; list.onscroll = () => signpost(list);
  if (row && st.sel !== st.shown) { st.shown = st.sel; row.scrollIntoView({ block: "nearest" }); }
  signpost(list);
  if (inside) row?.focus({ preventScroll: true });
}
// 停在原来滚到的地方；jump 是跳到目录里的当前组
function drawSheet(jump) {
  const at = $sheet.querySelector(".flow")?.scrollTop ?? 0, here = place();
  $sheet.hidden = here === "list";
  $sheet.innerHTML = here === "list" ? "" : st.page ? pageSheet(st.page, st) : here === "review" ? reviewSheet(st.id) : goalSheet(st.id, st, here === "goal");
  const flow = $sheet.querySelector(".flow"); if (!flow) return;
  flow.scrollTop = at;
  // 自己跳的滚动不算你在滚：两帧之内不改当前组
  if (jump) { const u = rv(st.id).entry; flow.scrollTop = u === unitsOf(st.id)[0][1] ? 0 : flow.querySelector(`#u${u}`).offsetTop; st.hop = performance.now(); }
  flow.onscroll = () => performance.now() - (st.hop ?? 0) > 80 && follow(flow);
}
// 等你的行全滚出上沿时，路标说还有几件、最急的是哪件（审批先于问题，先于停下）
function signpost(list) {
  const g = list.querySelector("[data-turn=you]"), n = items().length;
  const away = g && n && list.scrollTop > g.offsetTop + g.querySelector(".rows").offsetHeight - list.offsetTop;
  list.toggleAttribute("data-away", !!away);
  if (away) list.querySelector(".signpost .el").textContent = Z(`还有 ${n} 件等你，最急的是批准一条命令`, `${n} still wait for you; most urgent: approve a command`);
}
// 目录跟着滚动走：视野上沿所在的那一组就是当前组
function follow(flow) {
  const all = [...flow.querySelectorAll(".ru")], at = +all[Math.max(0, all.findLastIndex((e) => e.offsetTop <= flow.scrollTop + 48))].id.slice(1), s = rv(st.id);
  if (at === s.entry) return;
  s.entry = at;
  $sheet.querySelectorAll(".entry").forEach((e) => (+e.dataset.entry === at ? e.setAttribute("aria-current", "true") : e.removeAttribute("aria-current")));
}
const go = (h) => { location.hash = h; };
function seal(id) {
  const how = { qualified: "Q", void: "U", unproven: "U" }[goal(id).st];
  Object.assign(goal(id), { st: "accepted", how, turn: "done", unread: 0, tk: goal(id).tk.replace("h", "H"), now: Z("已写进本地分支，还没合入", "On a local branch, not merged yet"), tg: "", tail: "", sub: "tower/" + id, slim: Z("还没合入", "Not merged yet"), age: Z("刚刚", "just now") });
  for (const c of CRITERIA[id]) if (c[5] === "you") [c[5], c[6]] = ["looked", Z("你看过", "you looked")];
  rv(id).seen = new Set(RV[id].units.keys());
}
// Esc 撤销上一次打开：每次打开压一层，Esc 弹一层；直接被通知打开的，弹空了就回看板
const trail = [];
const open = (h) => { trail.push(st.sheet === "none" ? "/" : location.hash.slice(1)); go(h); };
const back = () => go(trail.pop() ?? "/");
const home = () => { trail.length = 0; st.walk = false; go("/"); };
const order = () => GROUPS.filter(([k]) => !st.fold.has(k)).flatMap(([k]) => inGroup(k)).map((g) => g.id);
function step(d) { if (st.sheet !== "review") return; const s = rv(st.id), u = unitsOf(st.id).map(([, i]) => i), i = u.indexOf(s.entry); s.entry = u[Math.max(0, Math.min(u.length - 1, i + d))]; render(false, true); }
// 下一处、上一处改动：改动块的抬头停在文件头下面，左缘画出当前块；目录由滚动自己跟上
function hop(d) {
  const flow = $sheet.querySelector(".flow"), s = rv(st.id), all = [...flow.querySelectorAll(".hunk")], top = flow.getBoundingClientRect().top - flow.scrollTop + 37;
  const y = all.map((e) => e.getBoundingClientRect().top - top), still = s.hunk != null && Math.abs(flow.scrollTop - s.y) < 2;
  const i = still ? s.hunk + d : d > 0 ? y.findIndex((v) => v > flow.scrollTop + 4) : y.findLastIndex((v) => v < flow.scrollTop - 4);
  if (!all[i]) return;
  flow.scrollTop = y[i]; Object.assign(s, { hunk: i, y: flow.scrollTop });
  flow.querySelectorAll(".cur").forEach((e) => e.classList.remove("cur"));
  for (let e = all[i]; e && (e === all[i] || !e.matches(".hunk")); e = e.nextElementSibling) e.classList.add("cur");
}
function move(d) {
  const o = order(), i = o.indexOf(st.sel); st.sel = o[Math.max(0, Math.min(o.length - 1, i + d))];
  if (st.sheet === "none") render(); else go(`/g/${st.sel}${st.sheet === "peek" ? "?peek" : ""}`);
}
// G 走的是事情，不是目标；走到底再从头来
function next() {
  const l = items(), at = st.sheet === "none" ? -1 : l.findIndex(([, k]) => k === pending(st.id)), n = l[(at + 1) % l.length];
  if (n) { st.walk = true; (st.sheet === "none" ? open : go)(`/g/${n[0]}?peek&item=${n[1]}`); }
}
// 选一项：点它、按它的数字，走同一条路
function choose(i) { Object.assign(st, { pick: i, armed: false }); render(); $sheet.querySelector(".opts textarea")?.focus(); }
function send() {
  const id = st.id, k = pending(id), o = DECISIONS[k]?.opts[st.pick]; if (!o || (o.ph && !st.words[k]?.trim())) return;
  if (o.danger && !st.armed) { st.armed = true; setTimeout(() => { st.armed = false; render(); }, 2000); return render(); }
  const at = items().findIndex(([, x]) => x === k);
  st.sent[k] = st.pick; unpick(); render();
  // 约 1 秒后收成一行。目标没有别的事就离开“需要你”；从 G 进来的接着给下一件，没有了就把纸收起
  setTimeout(() => {
    if (!todo(id).length) Object.assign(goal(id), o.gone ? { turn: "gone" } : { turn: "going", st: "running", fed: 1, unread: 0, now: Z("接着做", "Carrying on"), tg: "", tail: "", sub: "", slim: "", age: Z("刚刚", "just now") });
    const l = items(), n = l.find(([g]) => g === id) ?? l[at % l.length];
    if (st.id === id && st.sheet === "peek" && (st.walk || o.gone)) n && st.walk ? go(`/g/${n[0]}?peek&item=${n[1]}`) : home(); else render();
  }, 1000);
}
// 回执：8 秒，能撤销
const receipt = ({ title, text, undo }) => h`<div class="receipt" role="status">${icon("clock", 15, 1.2, "var(--ink-3)")}<span class="el"><span class="b">${title}</span><span class="ink2">　${text}</span></span>${undo ? h`<button class="button" data-act="undo">${undo}</button>` : ""}</div>`;
let quiet;
function tell(id, text, undo, was) { clearTimeout(quiet); st.said = { title: goal(id).t, text, undo, back: () => Object.assign(goal(id), was) }; quiet = setTimeout(() => { st.said = null; render(); }, 8000); render(); }
const at = () => st.id && st.sheet !== "none" ? st.id : st.sel;
const learn = (v) => { const i = LESSONS.findIndex((_, x) => !st.learned[x]); if (i >= 0 && !(v === "yes" && i === 2)) { st.learned[i] = v; render(); } };
// 打开浮层的那个键，再按一次就收起它
const float = (k) => () => { st.float = st.float === k ? null : k; render(); };
const setHash = (h) => history.replaceState(null, "", "#" + h);
const ACTS = {
  top: () => $fleet.querySelector(".list").scrollTo({ top: 0 }), palette: float("palette"), keys: float("keys"),
  new: () => open("/new"), learning: () => open("/learning"), operations: () => open("/operations"), settings: () => open("/settings"), contract: () => open(`/g/${st.id}/contract`),
  fold: (t) => { const k = t.dataset.key; st.fold.has(k) ? st.fold.delete(k) : st.fold.add(k); render(); },
  back, home, rush: () => open("/g/G-0046?peek"), open: () => open(`/g/${st.id}`), "to-trace": () => open(`/g/${st.id}?pane=trace`), item: (t) => { st.item = t.dataset.key; unpick(); render(); }, send,
  review: () => RV[at()] && open(`/g/${at()}/review`), "review-all": () => { const g = goals().find((x) => x.turn === "review"); if (g) { st.queue = true; open(`/g/${g.id}/review`); } }, "next-review": () => go(`/g/${nextReview(st.id).id}/review`),
  say: () => { if (st.sheet !== "goal") open(`/g/${at()}`); st.steer = true; setTimeout(() => { render(); $sheet.querySelector(".steer textarea")?.focus(); }); }, steer: () => { st.steer = !st.steer; render(); $sheet.querySelector(".steer textarea")?.focus(); },
  pause: () => { const g = goal(at()), was = { ...g }; if (g.turn === "going" && g.st === "running") { Object.assign(g, { turn: "held", st: "paused", now: Z("你刚刚暂停", "You just paused it"), tg: "", sub: "", slim: Z("你刚刚暂停", "You just paused it") }); tell(g.id, Z("已暂停", "Paused"), Z("继续", "Resume"), was); } else if (g.turn === "held") { Object.assign(g, { turn: "going", st: "running", fed: 1, now: Z("接着做", "Carrying on"), sub: "", slim: "", age: Z("刚刚", "just now") }); render(); } },
  snooze: () => { const g = goal(at()), was = { ...g }; if (g.turn !== "you") return; g.turn = "later-you"; LATER.n++; tell(g.id, Z("15:00 再提醒你", "reminds you at 15:00"), Z("撤销", "Undo"), was); st.said.back = () => { LATER.n--; Object.assign(g, was); }; if (st.sheet === "peek") home(); else render(); },
  undo: () => { const s = st.said; st.said = null; s.back(); render(); },
  pane: (t) => { st.pane = t.dataset.key; if (!st.page) setHash(`/g/${st.id}${st.pane === "main" ? "" : "?pane=" + st.pane}`); render(); },
  gate: () => { st.gate = !st.gate; render(); }, learn: (t) => { const [, v, i] = /^(yes|no)(\d)$/.exec(t.dataset.key); st.learned[i] = v; render(); },
  // 有要你判断的就按两次：第一下说清带着什么，两秒内再按一下才算
  accept: () => { const s = rv(st.id), v = verdict(st.id); if (RV[st.id].live || s.back || goal(st.id).st === "accepted") return; if (v.block.length) return ACTS["first-open"](); if (v.weigh.length && !s.armed) { s.armed = true; setTimeout(() => { s.armed = false; if (st.sheet === "review") render(); }, 2000); return render(); } seal(st.id); trail.length = 0; go(`/g/${st.id}`); },
  "first-open": () => { const s = rv(st.id), u = RV[st.id].units, i = u.findIndex((x, k) => x.look && !s.seen.has(k)), j = i >= 0 ? i : u.findIndex((x, k) => !s.seen.has(k)); if (j >= 0) { s.entry = j; s.since = false; render(false, true); } },
  scope: () => { const s = rv(st.id); s.since = !s.since; s.entry = unitsOf(st.id)[0][1]; setHash(`/g/${st.id}/review?scope=${s.since ? "sent" : "all"}`); render(false, true); },
  "send-open": () => { if (RV[st.id].live) return; rv(st.id).back = true; render(); $sheet.querySelector(".gate textarea")?.focus(); }, "back-out": () => { rv(st.id).back = false; render(); },
  "send-back": () => { Object.assign(goal(st.id), { turn: "going", st: "running", back: 1, unread: 0, now: Z("按你的意见返工", "Reworking from your notes"), tg: "", tail: "", sub: Z("第 4 次运行", "run 4"), slim: "", age: Z("刚刚", "just now"), tk: goal(st.id).tk.replace(/[vqn]/g, ".") }); for (const c of CRITERIA[st.id]) if (c[5] !== "you" && c[5] !== "looked") [c[4], c[5], c[6]] = ["", "", ""]; delete st.rv[st.id]; trail.length = 0; go(`/g/${st.id}`); },
  // 看过一处就到下一处没看的；到底绕回剩下的
  seen: () => { if (st.sheet !== "review") return; const s = rv(st.id); (s.last ??= []).push(s.entry); s.seen.has(s.entry) ? s.seen.delete(s.entry) : s.seen.add(s.entry); const left = unitsOf(st.id).map(([, i]) => i).filter((i) => !s.seen.has(i)); s.entry = left.find((i) => i > s.entry) ?? left[0] ?? s.entry; render(false, true); },
  narrow: (t) => { rv(st.id).narrow = t.dataset.key === "1"; render(); },
  unsee: () => { const s = rv(st.id), i = s.last?.pop(); if (i == null) return; s.seen.delete(i); s.entry = i; render(false, true); },
};
// 点一行：开着的纸换成它，没有开着的就开速览
function turnTo(id) {
  const here = place(); st.walk = false;
  if (here === "goal") go(`/g/${id}`); else (here === "peek" ? go : open)(`/g/${id}?peek`);
}
document.addEventListener("click", (e) => {
  if (e.target.closest(".scrim") && !e.target.closest(".float")) { st.float = null; return render(); }
  const t = e.target.closest("[data-act],[data-goal],[data-opt],[data-entry]"); if (!t || t.getAttribute("aria-disabled") === "true") return;
  if (t.dataset.goal) turnTo(t.dataset.goal);
  else if (t.dataset.opt) choose(+t.dataset.opt);
  else if (t.dataset.entry) { rv(st.id).entry = +t.dataset.entry; render(false, true); }
  else ACTS[t.dataset.act]?.(t);
});
// 写的字留在内存里，换选项、重画都不丢；必写的那一项，没写就不能送
document.addEventListener("input", (e) => {
  if (e.target.matches("[data-only]")) { st.only = e.target.value; return render(); }
  if (!e.target.matches(".opts .input")) return;
  const k = pending(st.id), text = (st.words[k] = e.target.value), b = $sheet.querySelector("[data-act=send]");
  if (DECISIONS[k].opts[st.pick].ph) text.trim() ? b.removeAttribute("aria-disabled") : b.setAttribute("aria-disabled", "true");
});
document.addEventListener("dblclick", (e) => { const t = e.target.closest("[data-goal]"); if (t) go(`/g/${t.dataset.goal}`); });
// 一个键写在它有用的地方，别处按了没有反应
const underFloats = { "⌘k": ACTS.palette, "⌘⌥ArrowDown": next };
const anywhere = {
  ...underFloats, n: ACTS.new, "?": ACTS.keys, g: next, "⇧r": ACTS["review-all"],
  // 只在原型里有：切换深浅
  t: () => { const r = document.documentElement; r.dataset.theme = r.dataset.theme === "dark" ? "light" : "dark"; },
};
const onPage = { ...anywhere, j: () => move(1), k: () => move(-1), ArrowDown: () => move(1), ArrowUp: () => move(-1) };
const onGoals = { ...onPage, p: ACTS.pause, h: ACTS.snooze, r: ACTS.review, s: ACTS.say };
const digit = (d) => { const opts = DECISIONS[pending(st.id)]?.opts ?? [], i = opts.findIndex((o) => o.k === d); if (i >= 0 && !opts[i].off) choose(i); };
const onCard = { ...onGoals, "⌘Enter": send, ...Object.fromEntries([..."0123456789"].map((d) => [d, () => digit(+d)])) };
const openRow = () => open(`/g/${st.sel}`);
// ↩ 只有一个去处：选中的选项 → 依次评审的下一个 → 当前行
const KEYS = {
  float: { ...underFloats, "?": () => st.float === "keys" && ACTS.keys() },
  learning: { ...onPage, a: () => learn("yes"), d: () => learn("no") },
  list: { ...onGoals, " ": () => open(`/g/${st.sel}?peek`), Enter: openRow },
  peek: { ...onCard, " ": back, Enter: () => (st.pick == null ? openRow() : send()) },
  goal: {
    ...onCard, s: ACTS.steer, "⇧e": ACTS.contract,
    // 宽纸上右栏在合同与轨迹之间换；窄纸上依次换三个标签
    w: () => { const l = $sheet.clientWidth < 940 ? ["main", "contract", "trace"] : ["contract", "trace"]; ACTS.pane({ dataset: { key: l[(Math.max(l.indexOf(st.pane), 0) + 1) % l.length] } }); },
    Enter: () => (st.pick != null ? send() : st.queue && goal(st.id).st === "accepted" && nextReview(st.id) && ACTS["next-review"]()),
  },
  review: {
    ...anywhere, j: () => step(1), k: () => step(-1), "[": () => hop(-1), "]": () => hop(1), v: ACTS.seen, "⇧v": ACTS.unsee, c: ACTS["send-open"], e: ACTS.gate,
    "⌘Enter": () => rv(st.id).back && ACTS["send-back"](), "⌘⇧Enter": ACTS.accept,
  },
};
// Esc 收起最上面的一层；正在写字，先离开输入框
function dismiss(typing) {
  if (st.float) { st.float = null; return render(); }
  typing?.blur();
  if (st.steer) return ACTS.steer();
  if (place() === "review" && rv(st.id).back) return ACTS["back-out"]();
  if (!typing || st.page) back();
}
// 一次按键写成表里的名字：⌘⇧Enter、⇧v、?
const nameOf = (e) => (e.metaKey || e.ctrlKey ? "⌘" : "") + (e.altKey ? "⌥" : "") + (e.shiftKey && e.key !== "?" ? "⇧" : "") + (e.key.length === 1 ? e.key.toLowerCase() : e.key);
document.addEventListener("keydown", (e) => {
  const key = nameOf(e), typing = e.target.closest("input,textarea");
  if (key === "Escape") return dismiss(typing);
  // 打字时只剩 ⌘ 组合键；焦点在按钮上时，空格和 ↩ 归它
  if (!key.startsWith("⌘") && (typing || (e.target.matches("button") && [" ", "Enter"].includes(key)))) return;
  const act = (KEYS[st.float ? "float" : place()] ?? onPage)[key];
  if (act) { e.preventDefault(); act(); }
});
// 圆弧走格：真实界面由目标更新事件驱动，这里用计时器代替
const steps = {}, busy = GOALS.filter((g) => g.turn === "going" && !g.quiet);
setInterval(() => { const g = busy[Math.floor(Math.random() * busy.length)]; steps[g.id] = (steps[g.id] || 0) + 1; document.querySelector(`[data-goal="${g.id}"] .turns`)?.style.setProperty("--step", steps[g.id]); }, 700);
addEventListener("hashchange", read);
// 开关：直接停在某个状态，给截图和对照用
if (P.has("pick")) { const p = +P.get("pick"); addEventListener("load", () => { st.pick = p; render(); }); }
if (P.has("float")) addEventListener("load", () => ACTS[P.get("float")]());
if (P.has("seen")) rv("G-0039").seen = new Set([0, 1, 2, 3]);
if (P.has("clean")) rv("G-0039").notes = [];
if (P.has("back")) rv("G-0039").back = true;
if (P.has("armed")) rv("G-0039").armed = true;
if (P.has("accepted")) seal("G-0039");
if (P.has("unit")) { rv("G-0039").entry = +P.get("unit"); addEventListener("load", () => render(false, true)); }
if (P.has("receipt")) { st.sel = "G-0046"; ACTS.snooze(); clearTimeout(quiet); st.sel = "G-0041"; }
read();
