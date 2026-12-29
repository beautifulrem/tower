import { fireEvent, render, screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { InboxItem } from "../../gen/InboxItem";
import { invoked } from "../../test/setup";

vi.mock("../../data/store", async () => {
  const { createStore, reconcile } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en", muted_goals: [] as string[], quiet_until: null },
    goals: {} as Record<string, unknown>,
    inbox: [] as InboxItem[],
    // The supervisor's list of put-aside items, as the inbox update carries it.
    snoozed: [
      {
        id: "I-7",
        goal_id: "G-0004",
        goal_title: "Find out why checkout is slow",
        kind: "paused",
        title: "Paused: stopped",
        subject: "The agent stopped without submitting",
        body: "",
        options: ["Continue"],
        tones: ["primary"],
        allow_text: false,
        created_at: 0,
        urgency: 1,
        snoozed_until: new Date(2026, 9, 27, 4, 2).getTime(),
      },
    ],
  });
  return {
    state,
    drafts: {} as Record<string, string>,
    toast: vi.fn(),
    goalList: () => [],
    act: async <T,>(fn: () => Promise<T>) => fn(),
    /** Test-only: the supervisor's next inbox update, which drops a brought-back item from the list. */
    __supervisorDrops: (id: string) => setState("snoozed", (s) => s.filter((x) => x.id !== id)),
    /** Test-only: replaces the active inbox list. */
    __setInbox: (items: InboxItem[]) => setState("inbox", reconcile(items, { key: "id" })),
  };
});

const { Inbox } = await import("../Inbox");
const nav = await import("../../lib/nav");
const { __supervisorDrops, __setInbox } = (await import("../../data/store")) as unknown as {
  __supervisorDrops: (id: string) => void;
  __setInbox: (items: InboxItem[]) => void;
};

const card = (id: string, goal_id: string, over: Partial<InboxItem> = {}): InboxItem => ({
  id,
  goal_id,
  goal_title: `Goal ${goal_id}`,
  kind: "paused",
  title: `Paused ${id}`,
  subject: `Question ${id}`,
  body: "",
  options: ["Resume"],
  tones: ["primary"],
  allow_text: false,
  created_at: 0,
  urgency: 1,
  snoozed_until: null,
  ...over,
});

describe("Inbox", () => {
  beforeEach(() => {
    invoked.splice(0);
    __setInbox([]);
    nav.rememberInboxItem(null);
    nav.go({ name: "inbox" });
  });

  it("says where a put-aside card went, and brings it back on request", async () => {
    render(() => <Inbox />);
    // The list is empty, yet the card is not lost: the footer counts it with its return time.
    expect(screen.getByText("Nothing needs you")).toBeTruthy();
    const head = screen.getByText("1 put aside (04:02)");
    fireEvent.click(head);
    expect(screen.getByText("The agent stopped without submitting")).toBeTruthy();
    fireEvent.click(screen.getByText("Show now"));
    await Promise.resolve();
    await Promise.resolve();
    expect(invoked.map((i) => i.cmd)).toEqual(["snooze"]);
    expect(invoked[0].args).toEqual({ inboxId: "I-7", until: null });
    // The list is the supervisor's: its next update, not the click, removes the entry.
    __supervisorDrops("I-7");
    await new Promise((r) => setTimeout(r));
    expect(document.querySelector(".snoozed")).toBeNull();
  });

  it("restores the exact focused InboxItem.id and scrolls it into view when two cards share a goal_id", () => {
    const items = [
      card("I-1", "G-0001"),
      card("I-2", "G-0004"),
      card("I-4", "G-0004", { kind: "review_ready", options: [], tones: [] }),
    ];
    __setInbox(items);
    const firstMount = render(() => <Inbox />);
    // Move to I-4 (index 2) and open its review.
    fireEvent.keyDown(document.body, { key: "j" });
    fireEvent.keyDown(document.body, { key: "j" });
    fireEvent.keyDown(document.body, { key: "r" });
    expect(nav.lastInboxItemId).toBe("I-4");
    expect(nav.route()).toEqual({ name: "review", id: "G-0004" });
    firstMount.unmount();

    // Return to Inbox and remount: I-4 must be focused and scrolled into view immediately (no SWAP_MS guard).
    nav.exitReviewQueue();
    const scrollSpy = vi.spyOn(Element.prototype, "scrollIntoView");
    try {
      render(() => <Inbox />);
      expect(document.querySelector('[data-decision="I-4"] .decision')?.classList.contains("focused")).toBe(true);
      expect(document.querySelector('[data-decision="I-2"] .decision')?.classList.contains("focused")).toBe(false);
      expect(scrollSpy).toHaveBeenCalledWith({ block: "nearest" });
      // Pressing r immediately works (not blocked by 600ms SWAP_MS).
      fireEvent.keyDown(document.body, { key: "r" });
      expect(nav.route()).toEqual({ name: "review", id: "G-0004" });
    } finally {
      scrollSpy.mockRestore();
    }
  });

  it("falls back to another card for lastGoal when the remembered card was resolved, then to index 0", () => {
    // Remember I-4 for G-0004 via navigating to G-0004.
    nav.rememberInboxItem("I-4");
    nav.go({ name: "review", id: "G-0004" });
    nav.exitReviewQueue();

    // I-4 is gone, but I-2 still belongs to G-0004 -> falls back to I-2.
    __setInbox([card("I-1", "G-0001"), card("I-2", "G-0004")]);
    const fallbackGoal = render(() => <Inbox />);
    expect(document.querySelector('[data-decision="I-2"] .decision')?.classList.contains("focused")).toBe(true);
    fallbackGoal.unmount();

    // Neither I-4 nor G-0004 is present -> falls back to index 0 (I-1).
    __setInbox([card("I-1", "G-0001"), card("I-3", "G-0003")]);
    render(() => <Inbox />);
    expect(document.querySelector('[data-decision="I-1"] .decision')?.classList.contains("focused")).toBe(true);
  });
});
