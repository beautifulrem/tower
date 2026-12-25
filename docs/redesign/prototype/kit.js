// 零件：图标、状态字形、证据刻度、矩阵。形状与 src/components/Glyph.tsx 一致。
const h = (s, ...v) => s.reduce((a, x, i) => a + x + (i < v.length ? (Array.isArray(v[i]) ? v[i].join("") : v[i] === false || v[i] == null ? "" : v[i]) : ""), "");
const ICON = {
  plus: '<path d="M8 3.5v9M3.5 8h9"/>', check: '<path d="M3 8.5l3.25 3.25L13 5"/>', cross: '<path d="M4 4l8 8m0-8-8 8"/>',
  ringcheck: '<circle cx="8" cy="8" r="5.75"/><path d="M5.5 8.25l1.75 1.75 3.25-3.75"/>', notice: '<circle cx="8" cy="8" r="5.75"/><path d="M8 7.6v3.1M8 5.2v.01"/>', ringcross: '<circle cx="8" cy="8" r="5.75"/><path d="M6 6l4 4m0-4-4 4"/>', ring: '<circle cx="8" cy="8" r="4.4"/>',
  search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.25 10.25 13.5 13.5"/>', book: '<path d="M8 4.5C6.75 3.5 5 3 2.5 3v9.5c2.5 0 4.25.5 5.5 1.5 1.25-1 3-1.5 5.5-1.5V3C11 3 9.25 3.5 8 4.5zm0 0V14"/>', clock: '<circle cx="8" cy="8" r="5.75"/><path d="M8 5v3.25l2 1.25"/>',
  sliders: '<path d="M2.5 5h6m4 0h1m-11 6h1m4 0h6"/><circle cx="10.5" cy="5" r="2"/><circle cx="5.5" cy="11" r="2"/>', left: '<path d="M10 3.5 5.5 8l4.5 4.5"/>', right: '<path d="M6 3.5 10.5 8 6 12.5"/>', down: '<path d="M4 6l4 4 4-4"/>', dots: '<path d="M3.5 8h.01M8 8h.01M12.5 8h.01" stroke-width="2.4"/>',
  pause: '<path d="M6 4v8M10 4v8"/>', play: '<path d="M5.25 3.75v8.5L12 8z"/>',
  mac: '<rect x="2.5" y="3" width="11" height="7.5" rx="1.25"/><path d="M1.5 13h13"/>',
  void: '<path d="M3 8.5l3.25 3.25L13 5"/><path d="M2.75 13.25 13.25 2.75"/>', stale: '<path d="M13 8a5 5 0 1 1-1.6-3.7"/><path d="M13 2.75v2.5h-2.5"/>', box: '<path d="M2.75 6.5 8 9l5.25-2.5M8 9v4.75M2.75 6.5v5L8 13.75l5.25-2.25v-5M2.75 6.5 5 3.5M13.25 6.5 11 3.5"/>',
  folder: '<path d="M2.5 4.5a1 1 0 0 1 1-1h3l1.5 1.75h4.5a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1z"/>', expand: '<path d="M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5 9 7M2.5 13.5 7 9"/>', plug: '<path d="M6 2.5v3m4-3v3M4 5.5h8V8a4 4 0 0 1-8 0zM8 12v2"/>', branch: '<circle cx="4.5" cy="3.75" r="1.75"/><circle cx="4.5" cy="12.25" r="1.75"/><circle cx="11.5" cy="5.25" r="1.75"/><path d="M4.5 5.5v5M11.5 7c0 2.5-3 2.5-5.5 3.6"/>', keys: '<rect x="1.75" y="4" width="12.5" height="8" rx="1.5"/><path d="M4.5 7h.01M7 7h.01M9.5 7h.01M12 7h.01M5 9.5h6"/>',
};
const icon = (n, s = 16, w = 1.35, c = "currentColor") => `<svg aria-hidden="true" width="${s}" height="${s}" viewBox="0 0 16 16" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round">${ICON[n]}</svg>`;
const BANG = "M8 1a7 7 0 1 1 0 14a7 7 0 1 1 0 -14zM7.125 4.6a.875 .875 0 0 1 1.75 0v4.1a.875 .875 0 0 1 -1.75 0zM8 10.35a1.05 1.05 0 1 1 0 2.1a1.05 1.05 0 1 1 0 -2.1z";
const DISC_X = "M8 1a7 7 0 1 1 0 14a7 7 0 1 1 0 -14zM8 9.237L9.781 11.019A.875 .875 0 0 0 11.019 9.781L9.237 8L11.019 6.219A.875 .875 0 0 0 9.781 4.981L8 6.763L6.219 4.981A.875 .875 0 0 0 4.981 6.219L6.763 8L4.981 9.781A.875 .875 0 0 0 6.219 11.019z";
const mark = (k, s = 14) => `<svg aria-hidden="true" width="${s}" height="${s}" viewBox="0 0 16 16"><path d="${k === "x" ? DISC_X : BANG}" fill="var(--${k === "x" ? "red" : "amber"})" fill-rule="evenodd"/></svg>`;
function glyph(st, s = 14) {
  const g = (c, body, cls = "") => `<svg aria-hidden="true" class="${cls}" width="${s}" height="${s}" viewBox="0 0 10 10" fill="none" stroke="${c}" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
  // 虚线只有一个意思：有人这么说，还没有证明。缺口：通过了，但先看一眼理由。斜杠：作废
  const dash = '<circle cx="5" cy="5" r="4" stroke-dasharray="1.7 1.45" stroke-linecap="butt"/>';
  const ring = '<circle cx="5" cy="5" r="4"/>', chk = '<path d="M3.1 5.2 4.5 6.6 7 3.7"/>';
  return ({
    running: () => g("var(--blue)", '<circle cx="5" cy="5" r="4" stroke-opacity=".3"/><path d="M5 1a4 4 0 0 1 4 4"/>', "turns"),
    silent: () => g("var(--ink-3)", '<circle cx="5" cy="5" r="4" stroke-opacity=".45"/><path d="M5 1a4 4 0 0 1 4 4"/>'),
    paused: () => g("var(--ink-3)", ring + '<path d="M4 3.6v2.8M6 3.6v2.8"/>'),
    verifying: () => g("var(--blue)", dash.replace("/>", ' stroke-opacity=".55"/>') + '<path d="M5 1a4 4 0 0 1 4 4"/>', "turns"),
    verified: () => g("var(--green)", ring + chk),
    qualified: () => g("var(--green)", '<circle cx="5" cy="5" r="4" stroke-dasharray="21.53 3.6" stroke-dashoffset="-4.94"/>' + chk),
    ready: () => g("var(--ink-3)", ring + '<circle cx="5" cy="5" r="1.2" fill="var(--ink-3)" stroke="none"/>'),
    draft: () => g("var(--ink-3)", ring),
    unproven: () => g("var(--ink-3)", dash + chk),
    void: () => g("var(--ink-2)", dash + chk + '<path d="M1.2 8.8 8.8 1.2" stroke-width="1"/>'),
    claimed: () => g("var(--ink-3)", dash),
    integrated: () => g("var(--green)", '<circle cx="5" cy="5" r="4.2" stroke-width="1"/><circle cx="5" cy="5" r="2.4" fill="var(--green)" stroke="none"/>'),
    integratedQ: () => g("var(--green)", '<circle cx="5" cy="5" r="4.2" stroke-width="1" stroke-dasharray="22.61 3.78" stroke-dashoffset="-5.19"/><circle cx="5" cy="5" r="2.4" fill="var(--green)" stroke="none"/>'),
    integratedU: () => g("var(--ink-3)", '<circle cx="5" cy="5" r="4.2" stroke-width="1"/><path d="M3.3 6.7L6.7 3.3M4.4 7.3L7.3 4.4M2.7 5.6L5.6 2.7" stroke-width=".8"/>'),
    acceptedQ: () => g("var(--green)", '<path d="M9.25 5.15A4.25 4.25 0 1 0 5.15 9.25Z" fill="var(--green)" stroke="none"/><path d="M3.1 5.2 4.5 6.6 7 3.7" stroke="var(--sheet)"/>'),
    acceptedU: () => g("var(--ink-3)", ring + '<path d="M2.4 7.6 7.6 2.4M1.5 5.5 5.5 1.5M4.5 8.5 8.5 4.5" stroke-width=".9"/>'),
    archived: () => g("var(--ink-3)", '<circle cx="5" cy="5" r="1.5" fill="var(--ink-3)" stroke="none"/>'),
    abandoned: () => g("var(--ink-3)", ring + '<path d="M2.4 7.6 7.6 2.4"/>'),
    accepted: () => g("var(--green)", '<circle cx="5" cy="5" r="4.25" fill="var(--green)" stroke="none"/><path d="M3.1 5.2 4.5 6.6 7 3.7" stroke="var(--sheet)"/>'),
  }[st] || (() => ""))();
}
// 前导位只有一个，按急的顺序取：等你 → 沉默 → 生命周期。琥珀的个数就是等你的目标数。how：验收时带着保留（Q），或没有算数的机器证据（U）
const stGlyph = (g, s) => glyph(g.quiet ? "silent" : g.st === "accepted" ? g.st + (g.how || "") : g.st, s);
const goalGlyph = (g, s = 14) => (g.turn === "you" ? mark("!", s) : stGlyph(g, s));

// 一条标准一个字母，和后端的 marks 相同（5-architecture.md §5.6）：v 已验证，q 有保留，x 没过，o 观测到通过，n 不作数，. 没跑或过期，h 等你判断，H 你判断过
const TK = { v: "pass", q: "qual", x: "fail", o: "seen", n: "void", ".": "none", h: "you", H: "you done" };
const ticks = (s) => `<span class="ticks" aria-hidden="true">${[...s].map((c) => `<i class="${TK[c]}"></i>`).join("")}</span>`;
// 有几样写几样：每行是一个数和它的说法，0 不写
const phrases = (rows) => rows.filter(([n]) => n).map(([n, say]) => say(n));
const some = (n, noun) => `${n} ${noun}${n === 1 ? "" : "s"}`;
// 证据那一行：次序固定，分母只数机器标准。全文在提示里
function proof(s, brief) {
  const marks = [...s].filter((c) => !"hH".includes(c)), all = marks.length, n = (kinds) => marks.filter((c) => kinds.includes(c)).length;
  if (!all) return brief ? Z("没有机器标准", "No machine check") : Z("没有机器标准，全靠你看", "No machine criteria; it is all on you");
  const l = phrases([
    [n("x"), (x) => Z(`没过 ${x}`, `${x} failed`)],
    [n("n"), (x) => Z(`不作数 ${x}`, `${x} void`)],
    [n("q"), (x) => Z(`有保留 ${x}`, `${x} with caveats`)],
    [n("vqxn"), () => Z(`已验证 ${n("vq")}/${all}`, `${n("vq")}/${all} verified`)],
    [n("o"), (x) => Z(`观测 ${x}/${all}`, `${x}/${all} observed`)],
  ]);
  if (!l.length) return brief ? "" : Z(`${all} 条，还没跑`, `${all}, none run`);
  return h`<span class="proof" title="${l.join(" · ")}">${l.map((t, i) => `<span>${i ? " · " : ""}${t}</span>`)}</span>`;
}
const NOTICE = () => icon("notice", 14, 1.2, "var(--ink-3)");
const M = {
  ok: () => icon("check", 13, 1.4, "var(--ink-3)"), no: () => icon("cross", 13, 1.4, "var(--ink-3)"),
  seen: () => icon("ringcheck", 14, 1.2, "var(--ink-2)"), now: () => glyph("running", 13),
  noseen: () => icon("ringcross", 14, 1.2, "var(--ink-2)"), pass: () => icon("check", 15, 1.8, "var(--green)"), qual: () => glyph("qualified", 14), void: () => icon("void", 15, 1.3, "var(--ink-2)"), stale: () => icon("stale", 14, 1.3, "var(--ink-3)"), env: () => icon("box", 14, 1.2, "var(--ink-3)"), fail: () => icon("cross", 15, 1.7, "var(--red)"),
  you: () => '<span class="box"></span>', looked: () => icon("check", 14, 1.6, "var(--ink)"), "": () => '<span class="ink3">–</span>',
};
const SAY = { ok: Z("改动前就通过", "passed before"), no: Z("改动前失败", "failed before"), seen: Z("观测到通过", "observed passing"), now: Z("正在跑", "running now"), noseen: Z("观测到没过", "observed failing"), pass: Z("已验证通过", "verified"), qual: Z("已验证，有保留", "verified, with caveats"), void: Z("通过，但不作数", "passed, but void"), stale: Z("快照变了，结果过期", "snapshot changed since"), env: Z("环境问题，没跑成", "could not run here"), fail: Z("没有通过", "failed"), you: Z("等你确认", "waits for you"), looked: Z("你看过", "you looked"), "": Z("没有记录", "no record") };
const cell = (k) => `<td class="m" title="${SAY[k]}">${M[k]()}</td>`;
const matrix = (rows, more = {}, cmd = true, timed = rows.some((r) => r[6])) => h`<table class="mx ${timed ? "" : "untimed"}"><thead><tr><th>${Z("标准", "Criterion")}</th><th class="m">${Z("改动前", "Before")}</th><th class="m">${Z("观测", "Observed")}</th><th class="m">${Z("已验证", "Verified")}</th><th class="t"></th></tr></thead><tbody>${rows.map(([id, t, c, b, o, v, tm]) => h`<tr class="${o === "now" ? "now" : ""}"><td><span class="crit"><span class="fixed ink3">${id}</span><span class="el"><span class="b">${t}</span>${cmd && c ? h`　<span class="fixed ink3">${c}</span>` : ""}</span></span></td>${cell(b)}${cell(o)}${cell(v)}<td class="t">${tm}</td></tr>${more[id] ? `<tr class="more"><td colspan="${timed ? 5 : 4}">${more[id]}</td></tr>` : ""}`)}</tbody></table>`;
const btn = (label, { pri, quiet, key, act, off, data } = {}) => h`<button class="button ${pri ? "pri" : ""} ${quiet ? "plain" : ""}" data-act="${act || ""}" ${data ? `data-key="${data}"` : ""} ${off ? 'aria-disabled="true"' : ""}>${label}${key ? `<kbd>${key}</kbd>` : ""}</button>`;
const ico = (n, label, act) => `<button class="ico" aria-label="${label}" title="${label}" data-act="${act}">${icon(n)}</button>`;
const money = (n) => "$" + n.toFixed(2);
const delta = ([a, d]) => (a + d ? h`<span class="digits"><span class="ink">+${a}</span> <span class="ink3">−${d}</span></span>` : "");
const risk = (n) => `<span class="risk" title="${Z("风险", "Risk")} ${n}/3">${[1, 2, 3].map((i) => `<i class="${i <= n ? "x" : ""}"></i>`).join("")}</span>`;
