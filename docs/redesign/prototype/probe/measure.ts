// 三个场面共用的量法。
const raf = () => new Promise<number>((r) => requestAnimationFrame(r));
/** 让出一次主线程，再继续。 */
export const yieldNow = () => new Promise<void>((r) => { const c = new MessageChannel(); c.port1.onmessage = () => r(); c.port2.postMessage(0); });
export const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
export const painted = async () => { await raf(); await yieldNow(); };
const at = (xs: number[], p: number) => { const s = [...xs].sort((a, b) => a - b); return s.length ? Math.round(s[Math.min(s.length - 1, Math.floor(s.length * p))] * 10) / 10 : 0; };
export const stat = (xs: number[]) => ({ n: xs.length, p50: at(xs, 0.5), p95: at(xs, 0.95), max: at(xs, 1) });

/** 从现在起记每两帧隔多久，直到调用返回的函数。 */
export function frames(each?: () => void) {
  const gaps: number[] = [];
  let last = 0, on = true;
  const tick = (t: number) => { if (!on) return; if (last) gaps.push(t - last); last = t; each?.(); requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  return () => { on = false; return { ...stat(gaps), over25: gaps.filter((g) => g > 25).length, over50: gaps.filter((g) => g > 50).length }; };
}

/** 做一件事要多久：[样式和排版算完, 画出来]，毫秒。 */
export async function took(fn: () => void) {
  const t = performance.now();
  fn();
  void document.body.offsetHeight;
  const laid = performance.now() - t;
  await painted();
  return [Math.round(laid), Math.round(performance.now() - t)];
}

export const tell = (name: string, body: unknown) => {
  const s = JSON.stringify({ name, body });
  const native = (window as any).webkit?.messageHandlers?.probe;
  if (native) native.postMessage(s); else console.log(s);
};
/** 请外面的程序做一件网页自己做不了的事（真的滚轮、量 CPU），做完才返回。 */
export const native = (what: "wheel" | "idle") => new Promise<void>((r) => { (window as any).__native = r; tell("native", what); });
