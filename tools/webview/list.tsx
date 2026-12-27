// The list: 50 goals, with the data kept as the plan has it (a store by id, `reconcile`, `For`).
import { For, Show, createMemo, createSignal } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { render } from "solid-js/web";
import tokens from "../../apps/desktop/src/styles/tokens.css?raw";
import { frames, native, painted, stat, tell, wait } from "./measure";

const GROUPS = { you: "需要你", review: "待评审", going: "进行中", later: "未开始", held: "已暂停", done: "已验收" };
type Turn = keyof typeof GROUPS;
interface Goal { id: string; title: string; project: string; turn: Turn; since: number; verb: string; code: string; sub: string; marks: string; add: number; del: number; usd: number; ago: number }
const pick = <T,>(xs: readonly T[], i: number) => xs[i % xs.length];
const TITLES = ["登录失败时说清楚原因", "退款按月归档成 CSV", "把折扣规则搬到定价模块", "修好夏令时那天的报表", "搜索支持拼音首字母", "订单列表加分页", "Upgrade the parser to the new grammar"];
const FILES = ["src/pricing/discount.ts", "test/refund/archive.test.ts", "src/server/session.ts", "src/ui/login/LoginForm.tsx"];
const idOf = (i: number) => `G-${String(i + 1).padStart(4, "0")}`;
const turnOf = (i: number): Turn => (i < 4 ? "you" : i < 9 ? "review" : i < 28 ? "going" : i < 38 ? "later" : i < 44 ? "held" : "done");
const make = (i: number, k = 0): Goal => ({
  id: idOf(i), title: pick(TITLES, i), project: pick(["shop", "billing", "tower"], i), turn: turnOf(i), since: i,
  verb: k % 2 ? "编辑" : "运行", code: pick(FILES, i + k), sub: `第 ${1 + (k % 3)} 次运行`, marks: pick(["vvvv", "vv..", "vvxh", "....h", "ooo."], i + k),
  add: 12 + ((i * 37 + k * 5) % 300), del: (i * 13 + k) % 90, usd: 0.4 + ((i * 7 + k) % 40) / 10, ago: (k * 7) % 60,
});

const [goals, setGoals] = createStore<Record<string, Goal>>({});
const [open, setOpen] = createSignal<string | null>(null);
const [clock, setClock] = createSignal(0);
const MARK: Record<string, string> = { v: "pass", x: "fail", o: "seen", h: "you", ".": "none" };
const Ticks = (p: { m: string }) => <span class="ticks"><For each={[...p.m]}>{(c) => <i class={MARK[c]} />}</For></span>;

function Row(p: { g: Goal }) {
  const mine = () => p.g.turn === "you" || p.g.turn === "review";
  return (
    <li>
      <button class="strip" data-goal={p.g.id} aria-current={open() === p.g.id ? "true" : undefined}>
        <span class="c-goal">
          <span class="glyph"><svg width="16" height="16" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.5" /></svg></span>
          <span class="line">
            <span class="title fade">{p.g.title}</span>
            <Show when={!mine()}><span class="tail slim"><Ticks m={p.g.marks} /></span><span class="tail wide">{p.g.project}<span class="mono gap">{p.g.id}</span></span></Show>
          </span>
          <Show when={mine()}><span class="under"><span class="el grow slim">{p.g.verb} {p.g.code}</span><span class="el grow wide"><span class="mono">{p.g.id}</span><span class="gap">{p.g.project}</span></span></span></Show>
        </span>
        <span class="c-now"><span class="fit"><span>{p.g.verb} <span class="mono ink2">{p.g.code}</span></span><Show when={!mine()}><span class="ink3">{p.g.sub}</span></Show></span></span>
        <span class="c-ev"><span class="one"><Ticks m={p.g.marks} /><span class="sub">已验证 {[...p.g.marks].filter((c) => c === "v").length}/{p.g.marks.length}</span></span></span>
        <span class="c-chg">+{p.g.add} −{p.g.del}</span>
        <span class="c-usd num">${p.g.usd.toFixed(2)}</span>
        <span class="c-age num">{p.g.ago + clock()} 秒</span>
      </button>
    </li>
  );
}

function Fleet() {
  const groups = createMemo(() => {
    const m: Partial<Record<Turn, string[]>> = {};
    for (const g of Object.values(goals).sort((a, b) => a.since - b.since)) (m[g.turn] ??= []).push(g.id);
    return m;
  });
  return (
    <div class="fleet">
      <div class="bar" />
      <div class="zone"><nav class="nav"><button>新目标<kbd>N</kbd></button><button>全部项目</button></nav><div class="brief"><h1>4 件事需要你</h1><p class="el">最久的等了 1 小时。</p></div></div>
      <div class="list">
        <For each={Object.keys(GROUPS) as Turn[]}>
          {(t) => (
            <Show when={groups()[t]}>
              {(ids) => <section class={`group ${t}`}><header><h2><span>{GROUPS[t]}</span><span class="num">{ids().length}</span></h2></header><ul class="rows"><For each={ids()}>{(id) => <Row g={goals[id]} />}</For></ul></section>}
            </Show>
          )}
        </For>
      </div>
      <footer class="foot" />
    </div>
  );
}

const count = (n: number) => Array.from({ length: n }, (_, i) => i);
const Sheet = (p: { g: Goal }) => (
  <section class="sheet" style="width:calc(var(--win, 1440px) - var(--fleet-w) - var(--gap))">
    <header class="bar" />
    <div class="body">
      <h1>{p.g.title}</h1>
      <For each={count(6)}>{(i) => <section><h2>证据 {i + 1}</h2><ul class="lines"><For each={count(8)}>{(j) => <li><span class="src num">C{j + 1}</span><span>第 {j + 1} 条：<code class="mono">pnpm test --filter {pick(FILES, j)}</code></span><span class="chk">14:{10 + j}</span></li>}</For></ul></section>}</For>
    </div>
  </section>
);

async function draw(root: HTMLElement) {
  setGoals(Object.fromEntries(count(50).map((i) => [idOf(i), make(i)])));
  render(() => <div class="win"><Fleet /><Show when={open()}>{(id) => <Sheet g={goals[id()]} />}</Show></div>, root);
  await painted();
}

export async function list(root: HTMLElement) {
  const t0 = performance.now();
  await draw(root);
  const firstPaint = Math.round(performance.now() - t0);
  await wait(300);

  const cost: number[] = [];
  const change = (i: number, k: number, turn?: Turn) => {
    const t = performance.now(), id = idOf(i);
    setGoals(id, reconcile({ ...make(i, k), turn: turn ?? goals[id].turn }));
    void document.body.offsetHeight;
    cost.push(performance.now() - t);
  };
  // One goal is updated every 100 ms: is any other row touched?
  let now = "", otherRows = 0;
  const seen = new MutationObserver((ms) => { for (const m of ms) if ((m.target instanceof Element ? m.target : m.target.parentElement)?.closest("[data-goal]")?.getAttribute("data-goal") !== now) otherRows++; });
  seen.observe(root, { subtree: true, characterData: true, childList: true, attributes: true });
  let stop = frames();
  for (let k = 1; k <= 40; k++) { const i = 9 + (k * 7) % 19; now = idOf(i); change(i, k); await wait(100); }
  const update = { cost: stat(cost.splice(0)), frames: stop(), otherRows };
  seen.disconnect();
  stop = frames();
  for (let k = 1; k <= 8; k++) { change(9 + k, k, k % 2 ? "review" : "you"); await wait(300); }
  const regroup = { cost: stat(cost.splice(0)), frames: stop() };
  const opens: number[] = [], closes: number[] = [];
  const timed = async (into: number[], id: string | null) => { const t = performance.now(); setOpen(id); await painted(); into.push(performance.now() - t); await wait(150); };
  for (let k = 0; k < 10; k++) { await timed(opens, idOf(10 + k)); await timed(closes, null); }
  tell("list", { firstPaint, update, regroup, openSheet: stat(opens), closeSheet: stat(closes) });
}

/** Nothing happens but the clock, once a second. */
export async function idle(root: HTMLElement) {
  await draw(root);
  await wait(1000);
  setInterval(() => setClock((c) => c + 1), 1000);
  await native("cpu");
}

/** How much a line of Chinese changes its width between the weights, in the app's own font: a title you have not seen is bold. */
function weights(root: HTMLElement) {
  const line = root.appendChild(document.createElement("span"));
  line.textContent = "登录失败时说清楚原因，再试一次就能进去";
  line.style.cssText = `position: absolute; white-space: nowrap; font-size: 13px; font-family: ${/--font-ui: ([^;]+);/.exec(tokens)![1]}`;
  const widths = [400, 500, 600].map((weight) => ((line.style.fontWeight = `${weight}`), line.getBoundingClientRect().width));
  line.remove();
  return Math.max(...widths) - Math.min(...widths);
}

/** One-line text wider than its box, at the narrowest window and at the usual one. Text that ends in an ellipsis may be cut, and so may a title, which fades. */
export async function text(root: HTMLElement) {
  await draw(root);
  const cut = new Set<string>();
  let lines = 0;
  for (const width of [1040, 1440])
    for (const id of [null, idOf(0)]) {
      root.style.cssText = `width: ${width}px; --win: ${width}px`;
      setOpen(id);
      await painted();
      for (const el of root.querySelectorAll<HTMLElement>("*")) {
        const style = getComputedStyle(el);
        if (style.whiteSpace !== "nowrap" || !el.clientWidth || !el.textContent!.trim() || style.textOverflow === "ellipsis" || el.matches(".title.fade")) continue;
        lines++;
        if (el.scrollWidth > el.clientWidth) cut.add(`${el.className || el.tagName}: ${el.textContent}`);
      }
    }
  if (!lines) throw new Error("no one-line text to look at");
  tell("text", { lines, cut: cut.size, which: [...cut], weightsPx: weights(root) });
}
