// How the scenes measure.
const raf = () => new Promise<number>((r) => requestAnimationFrame(r));
/** Gives the main thread away once. */
export const yieldNow = () => new Promise<void>((r) => { const c = new MessageChannel(); c.port1.onmessage = () => r(); c.port2.postMessage(0); });
export const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
export const painted = async () => { await raf(); await yieldNow(); };
const at = (xs: number[], p: number) => { const s = [...xs].sort((a, b) => a - b); return s.length ? Math.round(s[Math.min(s.length - 1, Math.floor(s.length * p))] * 10) / 10 : 0; };
export const stat = (xs: number[]) => ({ n: xs.length, p50: at(xs, 0.5), p95: at(xs, 0.95), max: at(xs, 1) });

/** Records the time between frames from now on, until the function it returns is called. */
export function frames(each?: () => void) {
  const gaps: number[] = [];
  let last = 0, on = true;
  const tick = (t: number) => { if (!on) return; if (last) gaps.push(t - last); last = t; each?.(); requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  return () => { on = false; return { ...stat(gaps), over50: gaps.filter((g) => g > 50).length }; };
}

/** How long `fn` takes: [until style and layout are done, until it is painted], in ms. */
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
/** Has the program around the page do what a page cannot: turn a real wheel, measure the CPU of 8 seconds. Returns once it is done. */
export const native = (what: "wheel" | "cpu") => new Promise<void>((r) => { (window as any).__native = r; tell("native", what); });
