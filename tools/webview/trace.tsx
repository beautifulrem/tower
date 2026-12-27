// The trace: 200 lines mounted, 30 more a second in batches every 100 ms; the sentence being written changes every 150 ms.
import { For, Show, createSignal } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { render } from "solid-js/web";
import { frames, painted, stat, tell, wait } from "./measure";

interface Entry { id: number; at: string; verb: string; code: string; out?: string }
const two = (n: number) => String(n % 60).padStart(2, "0");
const OUT = "✓ 42 passed\n✗ 1 failed: sorts archives by month\n  expected 2026-10.csv, got 2026-11.csv";
const entry = (i: number): Entry => ({ id: i, at: `14:${two(Math.floor(i / 60))}:${two(i)}`, verb: ["读取", "编辑", "运行", "搜索", "思考"][i % 5], code: `src/module${i % 40}/service.ts`, out: i % 9 ? undefined : OUT });

export async function trace(root: HTMLElement) {
  const [list, setList] = createStore<Entry[]>(Array.from({ length: 200 }, (_, i) => entry(i)));
  const [saying, setSaying] = createSignal("");
  render(() => (
    <div class="win"><section class="sheet" style="width:720px"><header class="bar" /><div class="body" id="sc" style="padding:0 20px"><ul class="lines">
      <For each={list}>{(e) => <li><span class="src num">{e.at}</span><span>{e.verb} <code class="mono">{e.code}</code><Show when={e.out}><pre class="mono" style="margin:4px 0;white-space:pre-wrap">{e.out}</pre></Show></span><span class="chk" /></li>}</For>
      <li><span class="src">现在</span><span>{saying()}</span><span /></li>
    </ul></div></section></div>
  ), root);
  const sc = document.getElementById("sc")!;
  let next = 200, follow = true, words = 0;
  const cost: number[] = [];
  const timed = (fn: () => void) => { const t = performance.now(); fn(); if (follow) sc.scrollTop = sc.scrollHeight; void sc.offsetHeight; cost.push(performance.now() - t); };
  const batch = () => setList(produce((l) => { for (let k = 0; k < 3; k++) l.push(entry(next++)); if (follow && l.length > 200) l.splice(0, l.length - 200); }));
  const run = async (ms: number) => {
    const t0 = performance.now(), stop = frames();
    const a = setInterval(() => timed(batch), 100), b = setInterval(() => timed(() => setSaying("我先看一下归档的次序，".repeat((words++ % 12) + 1))), 150);
    await wait(ms); clearInterval(a); clearInterval(b);
    const busy = cost.reduce((x, y) => x + y, 0) / (performance.now() - t0);
    return { frames: stop(), cost: stat(cost.splice(0)), mainThreadPercent: Math.round(busy * 1000) / 10, mounted: list.length };
  };
  sc.scrollTop = sc.scrollHeight; await painted();
  const following = { ...(await run(8000)), atBottom: sc.scrollHeight - sc.scrollTop - sc.clientHeight < 2 };
  follow = false; sc.scrollTop = 1500; await painted();
  const seen = [...sc.querySelectorAll("li")].find((e) => e.getBoundingClientRect().top > 200)!, y = seen.getBoundingClientRect().top;
  const reading = { ...(await run(4000)), movedPx: Math.round((seen.getBoundingClientRect().top - y) * 100) / 100 };
  tell("trace", { following, reading });
}
