// A long change: 40 files, 6,000 lines.
//   A file's lines come in blocks of at most 100: a column of line numbers and one of code, static HTML, no component, no listener.
//   A block that is not mounted is an empty box of the right height, so the browser places every line, never we.
//   The blocks near the view are mounted before it gets there, the others when idle: 1,500 lines at most, the farthest go first.
//   A comment cuts its block in two and sits between them. The lines you look at stay where they are.
import { frames, native, painted, stat, took, tell, wait, yieldNow } from "./measure";

const ROW = 20, HUNK = 26, SIZE = 100, CAP = 1500, NEAR = 1600;
const FILES = 40, ROWS = 150;

const isHunk = (i: number) => i % 50 === 0, isDel = (i: number) => i % 7 === 2, isAdd = (i: number) => i % 7 === 3;
const code = (f: number, i: number) => {
  const note = i % 41 === 0 ? "很长的一行，".repeat(20) : "ok";
  const retry = isAdd(i) ? "<mark>retry</mark>" : "retry";
  return `  <b class="k">const</b> value${i} = <b class="k">await</b> store.<b class="f">get</b>(<b class="s">"key-${f}-${i}"</b>, { ${retry}: <b class="n">${i % 9}</b>, note: <b class="s">"${note}"</b> });`;
};
const gutter = (i: number) => (isHunk(i) ? `<div style="height:${HUNK}px"></div>` : `<div style="height:${ROW}px">${isDel(i) ? "−" : `${i}${isAdd(i) ? " +" : "  "}`}</div>`);
const line = (f: number, i: number) => (isHunk(i) ? `<div class="hunk">第 ${i + 1}–${i + 49} 行</div>` : `<div class="row ${isAdd(i) ? "add" : isDel(i) ? "del" : ""}" data-r="${f}-${i}">${code(f, i)}</div>`);

interface Block { el: HTMLElement; file: number; from: number; to: number; on: boolean; top: number; height: number }
const list: Block[] = [];
let mounted = 0, sc!: HTMLElement;

function block(file: number, from: number, to: number): Block {
  const el = document.createElement("div");
  let height = 0;
  for (let i = from; i < to; i++) height += isHunk(i) ? HUNK : ROW;
  el.className = "block";
  el.style.height = `${height}px`;
  return { el, file, from, to, on: false, top: 0, height };
}
const each = (b: Block, fn: (i: number) => string) => { let s = ""; for (let i = b.from; i < b.to; i++) s += fn(i); return s; };
function mount(b: Block) {
  if (b.on) return;
  b.el.innerHTML = `<div class="gut">${each(b, gutter)}</div><div>${each(b, (i) => line(b.file, i))}</div>`;
  b.on = true;
  mounted += b.to - b.from;
}
function drop(b: Block) {
  if (!b.on) return;
  b.el.replaceChildren();
  b.on = false;
  mounted -= b.to - b.from;
}
/** Positions are read once, after something changed its height. */
function measure() {
  const zero = sc.getBoundingClientRect().top - sc.scrollTop;
  for (const b of list) b.top = b.el.getBoundingClientRect().top - zero;
}
const mountCost: number[] = [];
function near(margin: number) {
  const y = sc.scrollTop, end = y + sc.clientHeight, t = performance.now(), before = mounted;
  for (const b of list) if (!b.on && b.top + b.height > y - margin && b.top < end + margin) mount(b);
  if (mounted === before) return;
  const middle = (y + end) / 2, far = (b: Block) => Math.abs(b.top + b.height / 2 - middle);
  if (mounted > CAP) for (const b of list.filter((x) => x.on).sort((a, b) => far(b) - far(a))) { if (mounted <= CAP) break; drop(b); }
  void sc.offsetHeight;
  mountCost.push(performance.now() - t);
}
async function idle() {
  for (const b of list) { if (b.on) continue; if (mounted + b.to - b.from > CAP) break; mount(b); await yieldNow(); }
}
/** Puts `box` under line `row`. Above what you look at, the scroll position makes up for it. */
function insert(b: Block, row: number, box: HTMLElement) {
  const a = block(b.file, b.from, row + 1), c = block(b.file, row + 1, b.to), above = b.top + a.height < sc.scrollTop, was = sc.scrollHeight;
  drop(b);
  b.el.replaceWith(a.el, box, c.el);
  list.splice(list.indexOf(b), 1, a, c);
  mount(a); mount(c);
  if (above) sc.scrollTop += sc.scrollHeight - was;
  measure();
}

export async function blocks(root: HTMLElement) {
  const t0 = performance.now();
  root.innerHTML = `<div class="win"><section class="sheet" style="width:1440px"><header class="bar"></header><div class="body" id="sc" style="padding:0 20px"></div></section></div>`;
  sc = document.getElementById("sc")!;
  const all = document.createDocumentFragment();
  for (let f = 0; f < FILES; f++) {
    const file = document.createElement("section");
    file.className = "file";
    file.innerHTML = `<div class="fhead"><span class="mono el">src/module${f}/service.ts</span></div><div class="diff"><div class="wide"></div></div>`;
    for (let i = 0; i < ROWS; i += SIZE) { const b = block(f, i, Math.min(ROWS, i + SIZE)); list.push(b); file.querySelector(".wide")!.append(b.el); }
    all.append(file);
  }
  sc.append(all);
  measure(); near(200); await painted();
  const firstPaint = Math.round(performance.now() - t0);
  near(NEAR); await idle(); await painted();
  const rest = Math.round(performance.now() - t0 - firstPaint);
  tell("diff", { rows: FILES * ROWS, firstPaint, rest, mounted, nodes: document.querySelectorAll("*").length });

  const html = document.documentElement, sheet = document.querySelector<HTMLElement>(".sheet")!;
  const theme = await took(() => (html.dataset.theme = "light")); await took(() => (html.dataset.theme = "dark"));
  const width = await took(() => (sheet.style.width = "1112px")); await took(() => (sheet.style.width = "1440px"));
  sc.scrollTop = 2600; near(NEAR); await painted();
  const seen = [...sc.querySelectorAll<HTMLElement>(".row")].find((e) => e.getBoundingClientRect().top > 300)!, id = seen.dataset.r, y = seen.getBoundingClientRect().top;
  const box = Object.assign(document.createElement("div"), { className: "note", textContent: "这里为什么要先写再删？" });
  const comment = await took(() => insert(list[0], 10, box));
  const moved = Math.round((sc.querySelector<HTMLElement>(`[data-r="${id}"]`)!.getBoundingClientRect().top - y) * 100) / 100;
  sc.querySelector(".diff")!.scrollLeft = 200;
  const pinned = Math.round(sc.querySelector(".gut")!.getBoundingClientRect().left - sc.querySelector(".diff")!.getBoundingClientRect().left);
  tell("diff", { theme, width, comment, movedPx: moved, gutterOffsetAfterScrollLeft: pinned });

  sc.scrollTop = 0; near(NEAR); await painted(); await wait(100); mountCost.length = 0;
  let most = 0, blank = 0, lastY = 0, lastT = 0;
  const speed: number[] = [];
  sc.addEventListener("scroll", () => near(NEAR), { passive: true });
  const stop = frames(() => {
    const top = sc.scrollTop, end = top + sc.clientHeight, t = performance.now();
    if (lastT && top !== lastY) speed.push(Math.abs(top - lastY) / (t - lastT) * 1000);
    lastY = top; lastT = t; most = Math.max(most, mounted);
    if (list.some((b) => !b.on && b.top + b.height > top + 1 && b.top < end - 1)) blank++;
  });
  await native("wheel");
  if (sc.scrollTop + sc.clientHeight < sc.scrollHeight - 60) throw new Error("the wheel did not reach the end");
  tell("diff", { frames: stop(), pxPerSecond: Math.round(stat(speed).p50), mountedMax: most, mountCost: stat(mountCost), blankFrames: blank });
}
