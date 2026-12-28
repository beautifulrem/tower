import { onCleanup } from "solid-js";

const callbacks = new WeakMap<Element, () => void>();
const dirty = new Set<() => void>();
const laterDirty = new Set<() => void>();
let ro: ResizeObserver | undefined;
let microScheduled = false;
let rafScheduled = false;

const flushMicro = () => {
  microScheduled = false;
  for (const fn of dirty) {
    dirty.delete(fn);
    fn();
  }
};

const flushRaf = () => {
  rafScheduled = false;
  for (const fn of laterDirty) {
    laterDirty.delete(fn);
    fn();
  }
};

const schedule = (fn: () => void) => {
  laterDirty.delete(fn);
  dirty.add(fn);
  if (!microScheduled) {
    microScheduled = true;
    queueMicrotask(flushMicro);
  }
};

const scheduleLater = (fn: () => void) => {
  laterDirty.add(fn);
  if (!rafScheduled) {
    rafScheduled = true;
    requestAnimationFrame(flushRaf);
  }
};

/**
 * Runs a measured give-way again whenever what it measures may have moved: the element's box (the window, its column),
 * its text and children (a language, a reading that comes or goes), and once the fonts are in. Call it from a `ref`.
 * `later`: the give-way moves the element's own size (an approval's command, whose rows a word's give-way changes), so a
 * change of its box is answered in the next frame: answered in the same one, the observer finds the box it has just
 * reported changed again and reports a loop (review 13's rule; review 24). Its text and fonts are still answered at once,
 * so its first frame is already fitted.
 */
export function refit(el: HTMLElement, fit: () => void, later?: boolean): void {
  ro ??= new ResizeObserver((entries) => {
    for (const e of entries) callbacks.get(e.target)?.();
  });
  const onMutate = () => schedule(fit);
  callbacks.set(el, later ? () => scheduleLater(fit) : onMutate);
  const mo = new MutationObserver(onMutate);
  ro.observe(el);
  mo.observe(el, { subtree: true, characterData: true, childList: true });
  if (document.fonts && document.fonts.status !== "loaded") {
    void document.fonts.ready.then(() => {
      if (callbacks.has(el)) schedule(fit);
    });
  }
  onCleanup(() => {
    callbacks.delete(el);
    ro?.unobserve(el);
    mo.disconnect();
    dirty.delete(fit);
    laterDirty.delete(fit);
  });
}
