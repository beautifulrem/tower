import { fireEvent, render, screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoked } from "../../test/setup";

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en", muted_goals: [] as string[], quiet_until: null },
    goals: {} as Record<string, unknown>,
    inbox: [] as unknown[],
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
    /** Test-only: replace the inbox list for focus restoration tests. */
    __setInbox: (items: unknown[]) => setState("inbox", items),
  };
});

const { Inbox } = await import("../Inbox");
const { go, route } = await import("../../lib/nav");
const { __supervisorDrops, __setInbox } = (await import("../../data/store")) as unknown as {
  __supervisorDrops: (id: string) => void;
  __setInbox: (items: unknown[]) => void;
};

const card = (id: string, goal_id: string) => ({
  id,
  goal_id,
  goal_title: `Goal ${goal_id}`,
  kind: "review_ready",
  title: `Ready ${goal_id}`,
  subject: `Subject ${goal_id}`,
  body: "",
  options: [],
  tones: [],
  allow_text: false,
  created_at: 0,
  urgency: 2,
  snoozed_until: null,
});

describe("Inbox", () => {
  beforeEach(() => {
    invoked.splice(0);
    __setInbox([]);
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

  it("keeps keyboard focus in a modal over Inbox until the modal closes", async () => {
    const { useKeys } = await import("../../lib/keys");
    const modal = render(() => {
      useKeys([], () => "Palette", { modal: true });
      return <input aria-label="Commands" />;
    });
    const input = screen.getByLabelText("Commands");
    input.focus();
    __setInbox([card("I-1", "G-0001")]);
    render(() => <Inbox />);
    expect(document.activeElement).toBe(input);
    modal.unmount();
    expect(document.activeElement).toBe(document.querySelector('[data-decision="I-1"] .decision'));
  });

  it("restores focus and scrolls to the card matching lastGoal on mount", () => {
    __setInbox([card("I-1", "G-0001"), card("I-2", "G-0002"), card("I-3", "G-0003"), card("I-4", "G-0004")]);
    go({ name: "review", id: "G-0004" }, { animate: false });
    go({ name: "inbox" }, { animate: false });

    const scrollSpy = vi.spyOn(Element.prototype, "scrollIntoView");
    try {
      render(() => <Inbox />);
      expect(document.querySelector('[data-decision="I-4"] .decision')?.classList.contains("focused")).toBe(true);
      expect(document.querySelector('[data-decision="I-1"] .decision')?.classList.contains("focused")).toBe(false);
      expect(scrollSpy).toHaveBeenCalledWith({ block: "nearest" });
      expect(scrollSpy.mock.instances[0]).toBe(document.querySelector('[data-decision="I-4"] .decision'));
    } finally {
      scrollSpy.mockRestore();
    }
  });

  it("falls back cleanly to the first card when lastGoal is absent from inbox without locking keys", () => {
    __setInbox([card("I-1", "G-0001"), card("I-2", "G-0002")]);
    go({ name: "review", id: "G-0004" }, { animate: false });
    go({ name: "inbox" }, { animate: false });

    const scrollSpy = vi.spyOn(Element.prototype, "scrollIntoView");
    try {
      render(() => <Inbox />);
      expect(document.querySelector('[data-decision="I-1"] .decision')?.classList.contains("focused")).toBe(true);
      expect(document.activeElement).toBe(document.querySelector('[data-decision="I-1"] .decision'));
      expect(scrollSpy).not.toHaveBeenCalled();
      // No 600ms swap-key lock on initial mount: Enter opens I-1's goal immediately.
      fireEvent.keyDown(document.body, { key: "Enter" });
      expect(route()).toEqual({ name: "goal", id: "G-0001" });
    } finally {
      scrollSpy.mockRestore();
    }
  });

  it("returns DOM focus to the clicked card when two cards share a goal and the click did not focus the button", () => {
    __setInbox([card("I-11", "G-0011"), card("I-12", "G-0011")]);
    go({ name: "inbox" }, { animate: false });
    const first = render(() => <Inbox />);
    fireEvent.click(document.querySelector('[data-decision="I-12"] .decision-head button')!);
    expect(route()).toEqual({ name: "goal", id: "G-0011" });
    first.unmount();
    go({ name: "inbox" }, { animate: false });
    render(() => <Inbox />);
    const restored = document.querySelector('[data-decision="I-12"] .decision');
    expect(restored?.classList.contains("focused")).toBe(true);
    expect(document.activeElement).toBe(restored);
  });
});
