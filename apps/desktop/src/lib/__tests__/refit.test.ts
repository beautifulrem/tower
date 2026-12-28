import { createRoot } from "solid-js";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";

class FakeResizeObserver {
  static instances: FakeResizeObserver[] = [];
  observed = new Set<Element>();
  callback: ResizeObserverCallback;
  constructor(cb: ResizeObserverCallback) {
    this.callback = cb;
    FakeResizeObserver.instances.push(this);
  }
  observe(el: Element) {
    this.observed.add(el);
  }
  unobserve(el: Element) {
    this.observed.delete(el);
  }
  disconnect() {
    this.observed.clear();
  }
  trigger(els: Element[]) {
    this.callback(
      els.map((target) => ({ target }) as ResizeObserverEntry),
      this as unknown as ResizeObserver,
    );
  }
}

class FakeMutationObserver {
  static instances: FakeMutationObserver[] = [];
  disconnected = false;
  callback: MutationCallback;
  constructor(cb: MutationCallback) {
    this.callback = cb;
    FakeMutationObserver.instances.push(this);
  }
  observe() {}
  disconnect() {
    this.disconnected = true;
  }
  takeRecords() {
    return [];
  }
  trigger() {
    if (!this.disconnected) this.callback([], this as unknown as MutationObserver);
  }
}

const origRO = window.ResizeObserver;
const origMO = window.MutationObserver;
const origRAF = window.requestAnimationFrame;
const origFonts = Object.getOwnPropertyDescriptor(document, "fonts");

(window as unknown as { ResizeObserver: unknown }).ResizeObserver = FakeResizeObserver;
(window as unknown as { MutationObserver: unknown }).MutationObserver = FakeMutationObserver;

const { refit } = await import("../refit");

const flushMicrotasks = () => new Promise<void>((r) => setTimeout(r, 0));

describe("refit", () => {
  let rafQueue: FrameRequestCallback[] = [];

  beforeEach(() => {
    FakeMutationObserver.instances = [];
    rafQueue = [];
    window.requestAnimationFrame = (cb: FrameRequestCallback) => {
      rafQueue.push(cb);
      return rafQueue.length;
    };
  });

  afterEach(() => {
    window.requestAnimationFrame = origRAF;
    if (origFonts) Object.defineProperty(document, "fonts", origFonts);
    else delete (document as unknown as { fonts?: unknown }).fonts;
  });

  afterAll(() => {
    (window as unknown as { ResizeObserver: unknown }).ResizeObserver = origRO;
    (window as unknown as { MutationObserver: unknown }).MutationObserver = origMO;
  });

  it("shares a single ResizeObserver across elements and coalesces triggers in one microtask", async () => {
    let resolveFonts!: () => void;
    const ready = new Promise<void>((r) => {
      resolveFonts = r;
    });
    Object.defineProperty(document, "fonts", { configurable: true, value: { status: "loading", ready } });

    const a = document.createElement("div");
    const b = document.createElement("div");
    const fitA = vi.fn();
    const fitB = vi.fn();

    const dispose = createRoot((d) => {
      refit(a, fitA);
      refit(b, fitB);
      return d;
    });

    expect(FakeResizeObserver.instances).toHaveLength(1);
    const ro = FakeResizeObserver.instances[0];
    expect(ro.observed.has(a)).toBe(true);
    expect(ro.observed.has(b)).toBe(true);

    // Fire RO twice and MO once in the same turn for `a` -> coalesced into one fit call
    ro.trigger([a, b]);
    ro.trigger([a]);
    FakeMutationObserver.instances[0].trigger();

    await flushMicrotasks();
    expect(fitA).toHaveBeenCalledTimes(1);
    expect(fitB).toHaveBeenCalledTimes(1);

    // When fonts finish loading later, both re-run once
    resolveFonts();
    await flushMicrotasks();
    expect(fitA).toHaveBeenCalledTimes(2);
    expect(fitB).toHaveBeenCalledTimes(2);

    dispose();
    expect(ro.observed.size).toBe(0);
    expect(FakeMutationObserver.instances.every((m) => m.disconnected)).toBe(true);
  });

  it("skips chaining document.fonts.ready when fonts are already loaded", () => {
    const thenSpy = vi.fn();
    Object.defineProperty(document, "fonts", {
      configurable: true,
      value: { status: "loaded", ready: { then: thenSpy } },
    });

    const el = document.createElement("div");
    const dispose = createRoot((d) => {
      refit(el, vi.fn());
      return d;
    });

    expect(FakeResizeObserver.instances).toHaveLength(1);
    expect(thenSpy).not.toHaveBeenCalled();
    dispose();
  });

  it("defers ResizeObserver callbacks to requestAnimationFrame when later is true", async () => {
    Object.defineProperty(document, "fonts", { configurable: true, value: { status: "loaded", ready: Promise.resolve() } });

    const el = document.createElement("pre");
    const fit = vi.fn();
    const dispose = createRoot((d) => {
      refit(el, fit, true);
      return d;
    });

    // ResizeObserver triggers next-frame scheduling, coalesced to one rAF run
    FakeResizeObserver.instances[0].trigger([el]);
    FakeResizeObserver.instances[0].trigger([el]);
    await flushMicrotasks();
    expect(fit).not.toHaveBeenCalled();
    expect(rafQueue).toHaveLength(1);

    rafQueue.shift()!(16);
    expect(fit).toHaveBeenCalledTimes(1);

    // MutationObserver still runs in the microtask
    FakeMutationObserver.instances[0].trigger();
    await flushMicrotasks();
    expect(fit).toHaveBeenCalledTimes(2);

    dispose();
  });

  it("cancels pending microtask, rAF, and fonts.ready callbacks on cleanup", async () => {
    let resolveFonts!: () => void;
    const ready = new Promise<void>((r) => {
      resolveFonts = r;
    });
    Object.defineProperty(document, "fonts", { configurable: true, value: { status: "loading", ready } });

    const a = document.createElement("div");
    const b = document.createElement("pre");
    const fitA = vi.fn();
    const fitB = vi.fn();

    const dispose = createRoot((d) => {
      refit(a, fitA);
      refit(b, fitB, true);
      return d;
    });

    FakeResizeObserver.instances[0].trigger([a, b]);
    // Clean up before microtask, rAF, or fonts.ready settle
    dispose();
    resolveFonts();

    await flushMicrotasks();
    while (rafQueue.length) rafQueue.shift()!(16);

    expect(fitA).not.toHaveBeenCalled();
    expect(fitB).not.toHaveBeenCalled();
  });
});
