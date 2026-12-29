import { beforeEach, describe, expect, it, vi } from "vitest";

import type { InboxItem } from "../../gen/InboxItem";

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en" },
    inbox: [] as InboxItem[],
  });
  return {
    state,
    __setInbox: (items: InboxItem[]) => setState("inbox", items),
  };
});

const { back, go, guardLeave, route } = await import("../nav");
const { advanceQueue, clearQueue, queuePosition, reviewEach, reviewQueue, startQueue } = await import("../reviewQueue");
const { __setInbox } = (await import("../../data/store")) as unknown as { __setInbox: (items: InboxItem[]) => void };

const reviewItem = (id: string, goal_id: string): InboxItem => ({
  id,
  goal_id,
  goal_title: `Goal ${goal_id}`,
  kind: "review_ready",
  title: "Ready to review",
  subject: `Review ${goal_id}`,
  body: "",
  options: [],
  tones: [],
  allow_text: false,
  created_at: 0,
  urgency: 2,
  snoozed_until: null,
});

describe("review queue", () => {
  beforeEach(() => {
    clearQueue();
    __setInbox([]);
    go({ name: "overview" }, { animate: false });
  });

  it("steps through the goals in order and clears itself at the end", () => {
    expect(startQueue(["G-1", "G-2", "G-3"])).toBe("G-1");
    expect(queuePosition("G-2")).toEqual({ i: 2, n: 3 });
    expect(advanceQueue("G-1")).toBe("G-2");
    expect(queuePosition("G-2")).toEqual({ i: 1, n: 2 });
    expect(advanceQueue("G-2")).toBe("G-3");
    expect(advanceQueue("G-3")).toBeNull();
    expect(reviewQueue()).toEqual([]);
  });

  it("ignores a goal that is not queued", () => {
    startQueue(["G-1"]);
    expect(advanceQueue("G-9")).toBeNull();
    expect(reviewQueue()).toEqual(["G-1"]);
    expect(queuePosition("G-9")).toBeNull();
  });

  it("survives a reload through sessionStorage", () => {
    startQueue(["G-1", "G-2"]);
    expect(JSON.parse(sessionStorage.getItem("tower.reviewQueue")!)).toEqual(["G-1", "G-2"]);
  });

  it("keeps the queue active on reviewEach() and { replace: true } steps, and clears on back()", () => {
    __setInbox([reviewItem("I-1", "G-0001"), reviewItem("I-2", "G-0002"), reviewItem("I-3", "G-0003")]);
    go({ name: "inbox" }, { animate: false });
    reviewEach();
    expect(route()).toEqual({ name: "review", id: "G-0001" });
    expect(reviewQueue()).toEqual(["G-0001", "G-0002", "G-0003"]);

    const next = advanceQueue("G-0001");
    expect(next).toBe("G-0002");
    go({ name: "review", id: next! }, { replace: true, animate: false });
    expect(reviewQueue()).toEqual(["G-0002", "G-0003"]);
    expect(JSON.parse(sessionStorage.getItem("tower.reviewQueue")!)).toEqual(["G-0002", "G-0003"]);

    back();
    expect(route()).toEqual({ name: "inbox" });
    expect(reviewQueue()).toEqual([]);
    expect(JSON.parse(sessionStorage.getItem("tower.reviewQueue")!)).toEqual([]);
  });

  it("clears the queue when leaving review via top-level navigation", () => {
    __setInbox([reviewItem("I-1", "G-0001"), reviewItem("I-2", "G-0002")]);
    go({ name: "inbox" }, { animate: false });
    reviewEach();
    expect(reviewQueue()).toEqual(["G-0001", "G-0002"]);

    go({ name: "overview" }, { animate: false });
    expect(route()).toEqual({ name: "overview" });
    expect(reviewQueue()).toEqual([]);
    expect(JSON.parse(sessionStorage.getItem("tower.reviewQueue")!)).toEqual([]);
  });

  it("preserves the queue when guardLeave cancels a review exit", () => {
    __setInbox([reviewItem("I-1", "G-0001"), reviewItem("I-2", "G-0002")]);
    go({ name: "inbox" }, { animate: false });
    reviewEach();
    const release = guardLeave(() => false);
    try {
      back();
      expect(route()).toEqual({ name: "review", id: "G-0001" });
      expect(reviewQueue()).toEqual(["G-0001", "G-0002"]);
      expect(JSON.parse(sessionStorage.getItem("tower.reviewQueue")!)).toEqual(["G-0001", "G-0002"]);

      go({ name: "overview" }, { animate: false });
      expect(route()).toEqual({ name: "review", id: "G-0001" });
      expect(reviewQueue()).toEqual(["G-0001", "G-0002"]);
    } finally {
      release();
    }
  });

  it("can leave a review and clear the in-memory queue if storage refuses a write", () => {
    go({ name: "inbox" }, { animate: false });
    startQueue(["G-0001"]);
    go({ name: "review", id: "G-0001" }, { animate: false });
    const write = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("Unavailable", "SecurityError");
    });
    try {
      back();
      expect(route()).toEqual({ name: "inbox" });
      expect(reviewQueue()).toEqual([]);
    } finally {
      write.mockRestore();
    }
  });
});
