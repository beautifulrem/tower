import { describe, expect, it, vi } from "vitest";

vi.mock("../../data/store", () => ({ state: { settings: { language: "en" } } }));

const { back, go, guardLeave, onLeaveReview, route, transitionKind } = await import("../nav");
const nav = await import("../nav");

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

  it("replaces the active review route when { replace: true }, keeps page transitions across 15 steps, and returns to inbox in one back()", () => {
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
      for (let i = 2; i <= 15; i++) {
        const id = `G-${String(i).padStart(4, "0")}`;
        go({ name: "review", id }, { replace: true });
        expect(route()).toEqual({ name: "review", id });
        expect(nav.lastGoal).toBe(id);
      }
      // Every step between reviews used the page transition, and one back() returns straight to inbox.
      expect(kinds).toEqual(["view", "space", ...Array(14).fill("page")]);
      back();
      expect(route()).toEqual({ name: "inbox" });
      expect(kinds[kinds.length - 1]).toBe("space");
    } finally {
      delete dvt.startViewTransition;
      go({ name: "overview" });
    }
  });

  it("invokes onLeaveReview only when committed navigation leaves review for a non-review route", () => {
    const left = vi.fn();
    const unsub = onLeaveReview(left);
    try {
      go({ name: "inbox" }, { animate: false });
      go({ name: "review", id: "G-0001" }, { animate: false });
      expect(left).not.toHaveBeenCalled();

      // Review-to-review replace does not trigger onLeaveReview.
      go({ name: "review", id: "G-0002" }, { replace: true, animate: false });
      expect(left).not.toHaveBeenCalled();

      // Guarded/canceled exit does not trigger onLeaveReview.
      const release = guardLeave(() => false);
      back();
      expect(route()).toEqual({ name: "review", id: "G-0002" });
      expect(left).not.toHaveBeenCalled();
      release();

      // Committed back() out of review triggers onLeaveReview once.
      back();
      expect(route()).toEqual({ name: "inbox" });
      expect(left).toHaveBeenCalledTimes(1);

      // Committed top-level go() out of review triggers onLeaveReview once.
      go({ name: "review", id: "G-0003" }, { animate: false });
      go({ name: "overview" }, { animate: false });
      expect(left).toHaveBeenCalledTimes(2);
    } finally {
      unsub();
      go({ name: "overview" }, { animate: false });
    }
  });

  it("pops the live stack when several Back transitions commit in sequence", () => {
    const pending: Array<() => void> = [];
    const dvt = document as unknown as { startViewTransition?: (cb: () => void) => { ready: Promise<void>; finished: Promise<void> } };
    dvt.startViewTransition = (cb) => {
      pending.push(cb);
      return { ready: Promise.resolve(), finished: Promise.resolve() };
    };
    const left = vi.fn();
    const unsub = onLeaveReview(left);
    try {
      go({ name: "inbox" }, { animate: false });
      go({ name: "review", id: "G-0001" }, { animate: false });
      back();
      back();
      back();
      pending.forEach((commit) => commit());
      expect(route()).toEqual({ name: "overview" });
      expect(left).toHaveBeenCalledTimes(1);
    } finally {
      unsub();
      delete dvt.startViewTransition;
      go({ name: "overview" }, { animate: false });
    }
  });
});
