import { fireEvent, render, screen } from "@solidjs/testing-library";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { InboxItem } from "../../gen/InboxItem";
import { invoked } from "../../test/setup";

vi.mock("../../data/store", async () => {
  const { createStore, reconcile } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en", muted_goals: [] as string[], quiet_until: null },
    goals: {} as Record<string, unknown>,
    projects: [{ id: "p1", name: "shop", test_command: "pnpm test" }],
    inbox: [] as InboxItem[],
    snoozed: [] as InboxItem[],
    now: Date.now(),
  });
  return {
    state,
    drafts: {} as Record<string, string>,
    toast: vi.fn(),
    goalList: () => [],
    act: async <T,>(fn: () => Promise<T>) => fn(),
    /** Test-only: the supervisor's next inbox update, merged by id as the store does it. */
    __inbox: (items: InboxItem[]) => setState("inbox", reconcile(items, { key: "id" })),
  };
});

const { Inbox } = await import("../../views/Inbox");
const { Overview } = await import("../../views/Overview");
const { __inbox } = (await import("../../data/store")) as unknown as { __inbox: (items: InboxItem[]) => void };
const nav = await import("../../lib/nav");

const item = (id: string, over: Partial<InboxItem> = {}): InboxItem => ({
  id,
  goal_id: `G-${id}`,
  goal_title: `Goal ${id}`,
  kind: "paused",
  title: `Paused ${id}`,
  subject: `Question ${id}`,
  body: "",
  options: ["Resume", "Abandon"],
  tones: ["primary", "destructive"],
  allow_text: true,
  created_at: 0,
  urgency: 2,
  snoozed_until: null,
  ...over,
});
const assumption = (id: string) =>
  item(id, { kind: "assumption", body: "", options: ["Approve", "Reject"], tones: ["primary", "neutral"], urgency: 3 });

const press = (key: string) => fireEvent.keyDown(document.body, { key });
const answers = () => invoked.filter((i) => i.cmd === "answer" || i.cmd === "answer_assumption" || i.cmd === "snooze");
/** Lets a reply land: the card's own send awaits the command. */
const landed = () => vi.advanceTimersByTimeAsync(0);

describe("keys answer only the card in front of you", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    invoked.splice(0);
    __inbox([]);
    nav.go({ name: "inbox" });
  });
  afterEach(() => vi.useRealTimers());

  it("a more urgent card that arrives does not take its place: 1 answers the one you are on, and ↩ opens its goal", async () => {
    __inbox([item("A")]);
    render(() => <Inbox />);
    __inbox([item("B", { urgency: 1 }), item("A")]);
    press("1");
    await landed();
    expect(answers().map((i) => i.args)).toEqual([{ inboxId: "A", response: "Resume", note: "" }]);
    press("Enter");
    expect(nav.route()).toEqual({ name: "goal", id: "G-A" });
  });

  it("does nothing on a card's keys for 600 ms after the card changes", async () => {
    __inbox([item("A"), item("B")]);
    render(() => <Inbox />);
    // A goes away under your hands (answered on the phone): B takes its place.
    __inbox([item("B")]);
    await vi.advanceTimersByTimeAsync(599);
    for (const key of ["1", "h", "Enter"]) press(key);
    await landed();
    expect(answers()).toEqual([]);
    expect(invoked.filter((i) => i.cmd.startsWith("plugin:menu|")), "no menu of times to put it aside").toEqual([]);
    expect(nav.route()).toEqual({ name: "inbox" });
    await vi.advanceTimersByTimeAsync(1);
    press("1");
    await landed();
    expect(answers().map((i) => i.args)).toEqual([{ inboxId: "B", response: "Resume", note: "" }]);
  });

  it("opens no review with R for 600 ms after the card changes", async () => {
    const ready = item("B", { kind: "review_ready", options: [], tones: [], allow_text: false });
    __inbox([item("A"), ready]);
    render(() => <Inbox />);
    __inbox([ready]);
    await vi.advanceTimersByTimeAsync(599);
    press("r");
    expect(nav.route()).toEqual({ name: "inbox" });
    await vi.advanceTimersByTimeAsync(1);
    press("r");
    expect(nav.route()).toEqual({ name: "review", id: "G-B" });
  });

  it("answers once when a key is pressed twice before the inbox comes back", async () => {
    __inbox([item("A"), item("B")]);
    render(() => <Inbox />);
    press("1");
    await landed();
    press("1");
    await landed();
    expect(answers()).toHaveLength(1);
  });

  it("sends the note you wrote with the option the key chooses", async () => {
    __inbox([assumption("A")]);
    render(() => <Inbox />);
    fireEvent.input(screen.getByRole("textbox"), { target: { value: "only for EUR" } });
    press("1");
    await landed();
    expect(answers().map((i) => i.args)).toEqual([{ inboxId: "A", approved: true, note: "only for EUR" }]);
  });

  it("sends the note from the overview's open card too", async () => {
    __inbox([assumption("A")]);
    render(() => <Overview />);
    fireEvent.click(document.querySelector('[data-line="A"]')!);
    const card = document.querySelector('[data-decision="A"]')!;
    fireEvent.input(card.querySelector("textarea")!, { target: { value: "only for EUR" } });
    press("1");
    await landed();
    expect(answers().map((i) => i.args)).toEqual([{ inboxId: "A", approved: true, note: "only for EUR" }]);
  });
});
