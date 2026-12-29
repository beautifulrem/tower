import { describe, expect, it, vi } from "vitest";

vi.mock("../../data/store", () => ({ state: { settings: { language: "en" } } }));

const { back, exitReviewQueue, go, guardLeave, onExitReviewQueue, route, transitionKind } = await import("../nav");

describe("view transitions", () => {
  it("name their kind: a page turn between two reviews, a change of space into or out of one, a plain view change elsewhere", () => {
    expect(transitionKind({ name: "overview" }, { name: "inbox" })).toBe("view");
    expect(transitionKind({ name: "inbox" }, { name: "review", id: "G-0001" })).toBe("space");
    expect(transitionKind({ name: "review", id: "G-0001" }, { name: "review", id: "G-0002" })).toBe("page");
    expect(transitionKind({ name: "review", id: "G-0002" }, { name: "goal", id: "G-0002" })).toBe("space");
  });

  it("are told to the document as each route changes, back included", () => {
    const kinds: string[] = [];
    const dvt = document as unknown as { startViewTransition?: (cb: () => void) => { ready: Promise<void>; finished: Promise<void> } };
    dvt.startViewTransition = (cb) => {
      kinds.push(document.documentElement.dataset.transition!);
      cb();
      return { ready: Promise.resolve(), finished: Promise.resolve() };
    };
    try {
      go({ name: "inbox" });
      go({ name: "review", id: "G-0001" });
      go({ name: "review", id: "G-0002" });
      expect(route()).toEqual({ name: "review", id: "G-0002" });
      back();
      back();
      expect(route()).toEqual({ name: "inbox" });
      expect(kinds).toEqual(["view", "space", "page", "page", "space"]);
    } finally {
      delete dvt.startViewTransition;
      go({ name: "overview" });
    }
  });

  it("cut short by the next one leave no rejection unhandled (vitest fails on one), and the next keeps its own kind", async () => {
    const finish: (() => void)[] = [];
    const dvt = document as unknown as { startViewTransition?: (cb: () => void) => { ready: Promise<void>; finished: Promise<void> } };
    dvt.startViewTransition = (cb) => {
      cb();
      return { ready: Promise.reject(new DOMException("aborted by a new one", "AbortError")), finished: new Promise((done) => finish.push(done)) };
    };
    try {
      go({ name: "inbox" });
      go({ name: "review", id: "G-0001" });
      finish[0]();
      await new Promise((r) => setTimeout(r));
      expect(document.documentElement.dataset.transition).toBe("space");
      finish[1]();
      await new Promise((r) => setTimeout(r));
      expect(document.documentElement.dataset.transition).toBeUndefined();
    } finally {
      delete dvt.startViewTransition;
      go({ name: "overview" });
    }
  });
});

describe("exitReviewQueue", () => {
  it("pops contiguous review entries in one space transition and invokes the clear hook", () => {
    const kinds: string[] = [];
    const cleared = vi.fn();
    onExitReviewQueue(cleared);
    const dvt = document as unknown as { startViewTransition?: (cb: () => void) => { ready: Promise<void>; finished: Promise<void> } };
    dvt.startViewTransition = (cb) => {
      kinds.push(document.documentElement.dataset.transition!);
      cb();
      return { ready: Promise.resolve(), finished: Promise.resolve() };
    };
    try {
      go({ name: "inbox" });
      go({ name: "review", id: "G-0001" });
      go({ name: "review", id: "G-0002" });
      go({ name: "review", id: "G-0003" });
      kinds.length = 0;

      exitReviewQueue();

      expect(route()).toEqual({ name: "inbox" });
      expect(kinds).toEqual(["space"]);
      expect(cleared).toHaveBeenCalledTimes(1);
    } finally {
      delete dvt.startViewTransition;
      onExitReviewQueue(null);
      go({ name: "overview" });
    }
  });

  it("honors guardLeave when unsaved work blocks exiting", async () => {
    const cleared = vi.fn();
    onExitReviewQueue(cleared);
    let release!: (ok: boolean) => void;
    let unguard: (() => void) | null = null;
    try {
      go({ name: "inbox" });
      go({ name: "review", id: "G-0001" });
      go({ name: "review", id: "G-0002" });

      unguard = guardLeave(() => false);
      exitReviewQueue();
      expect(route()).toEqual({ name: "review", id: "G-0002" });
      expect(cleared).not.toHaveBeenCalled();
      unguard();

      unguard = guardLeave(() => new Promise<boolean>((r) => (release = r)));
      exitReviewQueue();
      expect(route()).toEqual({ name: "review", id: "G-0002" });
      expect(cleared).not.toHaveBeenCalled();

      release(true);
      await Promise.resolve();
      await Promise.resolve();
      expect(route()).toEqual({ name: "inbox" });
      expect(cleared).toHaveBeenCalledTimes(1);
    } finally {
      unguard?.();
      onExitReviewQueue(null);
      go({ name: "overview" });
    }
  });

  it("falls back to overview when the stack contains only review entries", () => {
    const kinds: string[] = [];
    const cleared = vi.fn();
    onExitReviewQueue(cleared);
    const dvt = document as unknown as { startViewTransition?: (cb: () => void) => { ready: Promise<void>; finished: Promise<void> } };
    dvt.startViewTransition = (cb) => {
      kinds.push(document.documentElement.dataset.transition!);
      cb();
      return { ready: Promise.resolve(), finished: Promise.resolve() };
    };
    try {
      go({ name: "inbox" });
      for (let i = 1; i <= 12; i++) go({ name: "review", id: `G-${String(i).padStart(4, "0")}` });
      kinds.length = 0;

      exitReviewQueue();

      expect(route()).toEqual({ name: "overview" });
      expect(kinds).toEqual(["space"]);
      expect(cleared).toHaveBeenCalledTimes(1);
    } finally {
      delete dvt.startViewTransition;
      onExitReviewQueue(null);
      go({ name: "overview" });
    }
  });
});
