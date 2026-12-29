// @vitest-environment jsdom
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { GoalSummary } from "../../gen/GoalSummary";
import type { InboxItem } from "../../gen/InboxItem";
import type { ProjectView } from "../../gen/ProjectView";
import type { Snapshot } from "../../gen/Snapshot";
import type { TraceEntry } from "../../gen/TraceEntry";
import type { UiUpdate } from "../../gen/UiUpdate";
import { emptySnapshot } from "../../test/snapshot";
import { api } from "../api";
import { clearActivity, goalList, init, onTrace, patchSettings, resetRemoteToken, saveSettings, setGoalMuted, state } from "../store";

// Every update carries the next number, and a snapshot the number of the latest one it holds. The store follows the
// numbers: one missing means something was lost on the way, and the whole replica is read again.

/** The numbers go on from one test to the next, as they do while the app runs. */
let from = 0;
/** What the backend holds after its `n`th update: goals by title. */
const at = (n: number, goals: Record<string, string>): Snapshot => ({
  ...emptySnapshot(),
  rev: from + n,
  goals: Object.entries(goals).map(([id, title]) => ({ id, title }) as GoalSummary),
});
const goal = (id: string, title: string): UiUpdate => ({ type: "goal", goal: { id, title } as GoalSummary });
const inbox = (subject: string): UiUpdate => ({ type: "inbox", items: [{ id: "I-1", subject } as InboxItem], snoozed: [] });
const projects = (name: string): UiUpdate => ({ type: "projects", projects: [{ id: "P-1", name } as ProjectView] });
const trace = (seq: number): UiUpdate => ({ type: "traces", entries: [{ seq, goal_id: "G-1", event: { kind: "note" } } as unknown as TraceEntry] });
const warning = (text: string): UiUpdate => ({ type: "toast", level: "warning", text, goal_id: null });

let listener: (e: { payload: unknown }) => void;
const deliver = (n: number, update: UiUpdate) => listener({ payload: { rev: from + n, update } });

const snapshot = vi.fn<() => Promise<Snapshot>>();
/** An answer that waits until it is let through. */
function held(s: Snapshot): () => void {
  let release!: () => void;
  snapshot.mockReturnValueOnce(new Promise((r) => (release = () => r(s))));
  return release;
}
const load = (first: Snapshot) => (snapshot.mockResolvedValueOnce(first), init());

const titles = () => Object.fromEntries(Object.values(state.goals).map((g) => [g.id, g.title]));
const warnings = () => state.activity.map((x) => x.text);

beforeEach(() => {
  from += 100;
  snapshot.mockReset();
  clearActivity();
  vi.mocked(listen).mockImplementation(async (name, cb) => {
    if (name === "tower://update") listener = cb as typeof listener;
    return () => {};
  });
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === "snapshot") return snapshot();
    if (cmd === "goal") throw "goal G-1 not found";
    return null;
  });
});
afterEach(() => vi.useRealTimers());

describe("numbered updates", () => {
  it("keeps the latest settings when an earlier save reply arrives last", async () => {
    await load(at(1, {}));
    const first = { ...emptySnapshot().settings, editor: "first" };
    const next = { ...first, editor: "next" };
    let finish!: () => void;
    const held = new Promise<[number, typeof first]>((resolve) => (finish = () => resolve([from + 2, first])));
    const save = vi.spyOn(api, "saveSettings").mockReturnValueOnce(held);
    try {
      const saving = saveSettings(first);
      deliver(2, { type: "settings", settings: first });
      deliver(3, { type: "settings", settings: next });
      finish();
      expect((await saving)?.editor).toBe("first");
      expect(state.settings?.editor).toBe("next");
    } finally {
      save.mockRestore();
    }
  });

  it("uses a completed save for the next patch before its event arrives", async () => {
    await load(at(1, {}));
    const first = { ...emptySnapshot().settings, editor: "first" };
    const changed = { ...first, quiet_until: 15000 };
    const save = vi.spyOn(api, "saveSettings").mockResolvedValueOnce([from + 2, first]).mockResolvedValueOnce([from + 3, changed]);
    try {
      await saveSettings(first);
      await patchSettings({ quiet_until: 15000 });
      expect(save.mock.calls[1][0].editor).toBe("first");
      deliver(2, { type: "settings", settings: first });
      expect(state.settings?.quiet_until).toBe(15000);
      deliver(3, { type: "settings", settings: changed });
      expect(snapshot).toHaveBeenCalledTimes(1);
    } finally {
      save.mockRestore();
    }
  });

  it("composes concurrent patches against the last save, even before its event", async () => {
    await load(at(1, {}));
    const first = { ...emptySnapshot().settings, editor: "zed" };
    const changed = { ...first, user_memory: "note" };
    let finish!: () => void;
    const held = new Promise<[number, typeof first]>((resolve) => (finish = () => resolve([from + 2, first])));
    const save = vi.spyOn(api, "saveSettings").mockReturnValueOnce(held).mockResolvedValueOnce([from + 3, changed]);
    try {
      const a = patchSettings({ editor: "zed" });
      const b = patchSettings({ user_memory: "note" });
      finish();
      expect(await Promise.all([a, b])).toEqual([true, true]);
      expect(save.mock.calls[1][0]).toEqual(changed);
    } finally {
      save.mockRestore();
    }
  });

  it("keeps both goals when muting two in one turn", async () => {
    await load(at(1, {}));
    let rev = from + 1;
    const save = vi.spyOn(api, "saveSettings").mockImplementation(async (settings) => [++rev, settings]);
    try {
      await Promise.all([setGoalMuted("G-1", true), setGoalMuted("G-2", true)]);
      expect(state.settings?.muted_goals).toEqual(["G-1", "G-2"]);
    } finally {
      save.mockRestore();
    }
  });

  it("applies a reset immediately without skipping unrelated updates or reverting on an older snapshot", async () => {
    await load(at(1, {}));
    const current = { ...emptySnapshot().settings, remote_token: "fixture-after-reset" };
    const reset = vi.spyOn(api, "resetRemoteToken").mockResolvedValueOnce([from + 4, current]);
    try {
      const release = held(at(3, { "G-1": "caught up" }));
      deliver(3, warning("still delivered"));
      await resetRemoteToken();
      expect(state.settings?.remote_token).toBe(current.remote_token);
      release();
      await vi.waitFor(() => expect(titles()).toEqual({ "G-1": "caught up" }));
      expect(state.settings?.remote_token).toBe(current.remote_token);
      expect(warnings()).toContain("still delivered");
      deliver(4, { type: "settings", settings: current });
      expect(snapshot).toHaveBeenCalledTimes(2);
    } finally {
      reset.mockRestore();
    }
  });

  it("reads everything again when a number is missing", async () => {
    await load(at(3, { "G-1": "one" }));
    snapshot.mockResolvedValueOnce(at(5, { "G-1": "one", "G-2": "lost on the way", "G-3": "three" }));
    deliver(5, goal("G-3", "three"));
    await vi.waitFor(() => expect(titles()).toEqual({ "G-1": "one", "G-2": "lost on the way", "G-3": "three" }));
    expect(snapshot).toHaveBeenCalledTimes(2);
    deliver(6, goal("G-1", "one, renamed"));
    expect(titles()["G-1"], "and goes on from there").toBe("one, renamed");
  });

  it("ignores a number it has had", async () => {
    await load(at(3, { "G-1": "one" }));
    deliver(4, warning("once"));
    deliver(4, warning("once"));
    deliver(2, goal("G-1", "before"));
    expect(warnings()).toEqual(["once"]);
    expect(titles()).toEqual({ "G-1": "one" });
    expect(snapshot).toHaveBeenCalledTimes(1);
  });

  it("keeps an update that comes before the snapshot until the snapshot is there", async () => {
    const before = titles();
    const release = held(at(0, { "G-1": "read first" }));
    const loading = init();
    await vi.waitFor(() => expect(snapshot).toHaveBeenCalled());
    deliver(1, goal("G-1", "renamed since"));
    deliver(2, goal("G-2", "two"));
    expect(titles()).toEqual(before);
    release();
    await loading;
    expect(state.loaded).toBe(true);
    expect(titles()).toEqual({ "G-1": "renamed since", "G-2": "two" });
  });

  it("does not apply again what the snapshot holds, and still says what no snapshot does", async () => {
    const release = held({ ...at(7, { "G-1": "newest" }), projects: [{ id: "P-1", name: "newest" } as ProjectView] });
    const traced: number[] = [];
    const off = onTrace("G-1", (e) => traced.push(e.seq));
    const loading = init();
    await vi.waitFor(() => expect(snapshot).toHaveBeenCalled());
    deliver(1, goal("G-1", "older"));
    deliver(2, inbox("answered since"));
    deliver(3, projects("older"));
    deliver(4, warning("before the answer"));
    deliver(5, trace(8));
    release();
    await loading;
    // The answer may overtake an update that was sent before it.
    deliver(6, warning("after it"));
    deliver(7, { type: "stream", goal_id: "G-1", text: "Reading the" });
    off();
    expect(titles()).toEqual({ "G-1": "newest" });
    expect(state.inbox).toEqual([]);
    expect(state.projects.map((p) => p.name)).toEqual(["newest"]);
    expect(warnings()).toEqual(["before the answer", "after it"]);
    expect(traced).toEqual([8]);
    expect(state.streams["G-1"]).toBe("Reading the");
  });

  it("keeps the picture, and what still comes, when the snapshot fails; and tries again", async () => {
    await load(at(3, { "G-1": "one" }));
    vi.useFakeTimers();
    snapshot.mockRejectedValueOnce("database is locked");
    snapshot.mockResolvedValueOnce(at(6, { "G-1": "one", "G-2": "lost on the way", "G-3": "three" }));
    const { lost } = state;
    deliver(5, goal("G-3", "three"));
    await vi.advanceTimersByTimeAsync(0);
    expect(snapshot).toHaveBeenCalledTimes(2);
    expect(titles()).toEqual({ "G-1": "one", "G-3": "three" });
    expect(state, "no failed start-up over a working screen").toMatchObject({ loaded: true, loadError: null });
    deliver(6, warning("meanwhile"));
    await vi.waitFor(() => expect(titles()["G-2"]).toBe("lost on the way"), 5000);
    expect(warnings()).toEqual(["meanwhile"]);
    expect(state.lost, "and the views still hear of it").toBe(lost + 1);
  });

  it("asks once for one gap, and loses nothing that comes while it waits for the answer", async () => {
    await load(at(3, {}));
    const release = held(at(6, { "G-2": "two" }));
    deliver(5, warning("the one that told of the gap"));
    deliver(6, goal("G-2", "two"));
    deliver(7, goal("G-2", "two, renamed"));
    release();
    await vi.waitFor(() => expect(titles()).toEqual({ "G-2": "two, renamed" }));
    expect(warnings()).toEqual(["the one that told of the gap"]);
    expect(snapshot).toHaveBeenCalledTimes(2);
  });

  it("reads everything again when the window can be seen again; the views only when something was lost", async () => {
    await load(at(3, { "G-1": "one" }));
    const { lost } = state;
    snapshot.mockResolvedValueOnce(at(3, { "G-1": "one" }));
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.waitFor(() => expect(snapshot).toHaveBeenCalledTimes(2));
    deliver(4, goal("G-1", "one, renamed"));
    await vi.waitFor(() => expect(titles()).toEqual({ "G-1": "one, renamed" }));
    expect(state.lost).toBe(lost);
    snapshot.mockResolvedValueOnce(at(5, { "G-1": "lost on the way" }));
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.waitFor(() => expect(titles()).toEqual({ "G-1": "lost on the way" }));
    expect(state.lost).toBe(lost + 1);
  });

  it("drops a goal the backend no longer has, and asks only while it shows it", async () => {
    await load(at(3, { "G-1": "one" }));
    snapshot.mockResolvedValue(at(3, {}));
    await expect(api.goal("G-1")).rejects.toBe("goal G-1 not found");
    await vi.waitFor(() => expect(titles()).toEqual({}));
    await expect(api.goal("G-1")).rejects.toBe("goal G-1 not found");
    expect(snapshot).toHaveBeenCalledTimes(2);
  });
});

describe("goalList", () => {
  const datedGoal = (id: string, title: string, created_at: number, extra: Partial<GoalSummary> = {}): GoalSummary =>
    ({ id, title, created_at, ...extra }) as GoalSummary;

  const snapWith = (n: number, goals: GoalSummary[]): Snapshot => ({
    ...emptySnapshot(),
    rev: from + n,
    goals,
  });

  it("orders goals by descending created_at and caches the array across in-place field updates", async () => {
    await load(
      snapWith(1, [
        datedGoal("G-1", "oldest", 100, { state: "ready", cost_usd: 0 }),
        datedGoal("G-2", "newest", 300, { state: "running", cost_usd: 0.25 }),
        datedGoal("G-3", "middle", 200, { state: "in_review", cost_usd: 1.5 }),
      ]),
    );

    const first = goalList();
    expect(first.map((g) => g.id)).toEqual(["G-2", "G-3", "G-1"]);

    // In-place field update on an existing goal should not re-sort or allocate a new array.
    deliver(2, { type: "goal", goal: datedGoal("G-2", "newest, updated", 300, { state: "in_review", cost_usd: 0.75 }) });
    const afterUpdate = goalList();
    expect(afterUpdate).toBe(first);
    expect(afterUpdate[0].title).toBe("newest, updated");
    expect(afterUpdate[0].state).toBe("in_review");
    expect(afterUpdate[0].cost_usd).toBe(0.75);
  });

  it("re-sorts when goals are added or removed", async () => {
    await load(
      snapWith(1, [
        datedGoal("G-1", "oldest", 100),
        datedGoal("G-2", "middle", 200),
      ]),
    );

    const initial = goalList();
    expect(initial.map((g) => g.id)).toEqual(["G-2", "G-1"]);

    // Adding a newer goal invalidates the memo and places it first.
    deliver(2, { type: "goal", goal: datedGoal("G-3", "newest", 300) });
    const afterAdd = goalList();
    expect(afterAdd).not.toBe(initial);
    expect(afterAdd.map((g) => g.id)).toEqual(["G-3", "G-2", "G-1"]);

    // Removing a goal via snapshot resync invalidates the memo and drops it.
    snapshot.mockResolvedValueOnce(snapWith(3, [datedGoal("G-1", "oldest", 100), datedGoal("G-3", "newest", 300)]));
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.waitFor(() => expect(goalList().map((g) => g.id)).toEqual(["G-3", "G-1"]));
    expect(goalList()).not.toBe(afterAdd);
  });
});
