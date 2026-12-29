import { render, screen } from "@solidjs/testing-library";
import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DiffFile } from "../../../gen/DiffFile";
import type { TraceEntry } from "../../../gen/TraceEntry";
import { DETAIL_IRRELEVANT, DETAIL_RELOAD_DEBOUNCE_MS } from "../../../lib/detailReload";

type TraceListener = (entry: TraceEntry) => void;
const listeners = new Map<string, Set<TraceListener>>();

vi.mock("../../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en" },
    goals: {
      "G-1": {
        id: "G-1",
        state: "in_review",
        verified_pin: null as string | null,
        progress: {},
      },
    } as Record<string, { id: string; state: string; verified_pin: string | null; progress: Record<string, number> }>,
    projects: [],
    inbox: [],
    lost: 0,
  });
  return {
    state,
    toast: vi.fn(),
    goalList: () => [],
    onTrace: (goalId: string, fn: TraceListener) => {
      let set = listeners.get(goalId);
      if (!set) listeners.set(goalId, (set = new Set()));
      set.add(fn);
      return () => set.delete(fn);
    },
    act: async <T,>(fn: () => Promise<T>) => (await fn()) ?? null,
    __setGoal: (patch: Partial<{ state: string; verified_pin: string | null }>) => {
      setState("goals", "G-1", (prev) => ({ ...prev, ...patch }));
    },
    __bumpLost: () => setState("lost", (n) => n + 1),
    __resetStore: () => {
      setState("lost", 0);
      setState("goals", "G-1", {
        id: "G-1",
        state: "in_review",
        verified_pin: null,
        progress: {},
      });
    },
  };
});
vi.mock("../../../lib/highlight", () => ({ highlight: async () => null, languageOf: () => null }));

const { Review } = await import("../../Review");
const { __setGoal, __bumpLost, __resetStore } = (await import("../../../data/store")) as unknown as {
  __setGoal: (patch: Partial<{ state: string; verified_pin: string | null }>) => void;
  __bumpLost: () => void;
  __resetStore: () => void;
};

const file = (): DiffFile => ({
  path: "a.txt",
  old_path: null,
  status: "modified",
  additions: 1,
  deletions: 0,
  binary: false,
  hunks: [
    {
      header: "@@ -1,1 +1,2 @@",
      lines: [
        { kind: "context", old_no: 1, new_no: 1, text: "one" },
        { kind: "add", old_no: null, new_no: 2, text: "two" },
      ],
    },
  ],
});

const emitTrace = (kind: string) => {
  const entry = { goal_id: "G-1", event: { kind } } as unknown as TraceEntry;
  listeners.get("G-1")?.forEach((fn) => fn(entry));
};

const callsFor = (cmd: string) => vi.mocked(invoke).mock.calls.filter(([c]) => c === cmd).length;

async function openReview() {
  const stat = { files: 1, additions: 1, deletions: 0 };
  const replies: Record<string, unknown> = {
    ui_state: {},
    goal: {
      summary: { id: "G-1", state: "in_review", verified_pin: null, progress: {} },
      criteria: [],
      claims: [],
      runs: [],
      sentinels: [],
      contract: { criteria: [], scope: {} },
    },
    review: {
      goal_id: "G-1",
      base_commit: "b",
      from: "b",
      pin: "p",
      stat,
      units: [{ id: "u", title: "Unit", files: ["a.txt"], lines: 1, risk: 0, risk_reasons: [] }],
      files: [file()],
      snapshots: [],
      moved_hunks: {},
      formatting_hunks: {},
    },
  };
  vi.mocked(invoke).mockImplementation((async (cmd: string) => replies[cmd] ?? null) as typeof invoke);
  const view = render(() => <Review id="G-1" />);
  await screen.findAllByRole("button", { name: "More file actions" });
  vi.useFakeTimers();
  vi.mocked(invoke).mockClear();
  return view;
}

describe("Review detail reload denylist and goal state watch", () => {
  beforeEach(() => {
    listeners.clear();
    __resetStore();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  for (const kind of [
    "contract_ratified",
    "verify_started",
    "run_started",
    "canary_checked",
    "state_changed",
    "baseline_result",
  ] as const) {
    it(`reloads detail without reloading view on ${kind}`, async () => {
      await openReview();

      emitTrace(kind);
      expect(callsFor("goal")).toBe(0);
      expect(callsFor("review")).toBe(0);

      await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS);
      expect(callsFor("goal")).toBe(1);
      expect(callsFor("review")).toBe(0);
    });
  }

  it("coalesces rapid bursts of detail-invalidating events into one api.goal call", async () => {
    await openReview();

    emitTrace("criterion_result");
    await vi.advanceTimersByTimeAsync(200);
    emitTrace("canary_checked");
    await vi.advanceTimersByTimeAsync(200);
    emitTrace("sentinel_hit");

    expect(callsFor("goal")).toBe(0);
    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS);
    expect(callsFor("goal")).toBe(1);
    expect(callsFor("review")).toBe(0);
  });

  it("ignores noisy trace events in DETAIL_IRRELEVANT", async () => {
    await openReview();

    for (const kind of DETAIL_IRRELEVANT) {
      emitTrace(kind);
    }
    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS * 2);

    expect(callsFor("goal")).toBe(0);
    expect(callsFor("review")).toBe(0);
  });

  it("keeps RELOAD_VIEW immediate for snapshot-changing events", async () => {
    await openReview();

    emitTrace("pinned");
    expect(callsFor("review")).toBe(1);
    expect(callsFor("goal")).toBe(0);

    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS);
    expect(callsFor("goal")).toBe(1);
    expect(callsFor("review")).toBe(1);
  });

  it("reloads detail when g()?.state or g()?.verified_pin changes without reloading view", async () => {
    await openReview();

    __setGoal({ state: "verifying" });
    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS);
    expect(callsFor("goal")).toBe(1);
    expect(callsFor("review")).toBe(0);

    __setGoal({ verified_pin: "abc1234" });
    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS);
    expect(callsFor("goal")).toBe(2);
    expect(callsFor("review")).toBe(0);
  });

  it("cancels a pending detail reload when Review unmounts", async () => {
    const { unmount } = await openReview();

    emitTrace("verify_started");
    unmount();

    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS * 2);
    expect(callsFor("goal")).toBe(0);
    expect(listeners.get("G-1")?.size ?? 0).toBe(0);
  });

  it("refreshes detail during sustained streams of events arriving faster than the reload window", async () => {
    await openReview();

    for (let i = 0; i < 20; i++) {
      emitTrace("criterion_result");
      await vi.advanceTimersByTimeAsync(500);
    }

    const callsDuringStream = callsFor("goal");
    expect(callsDuringStream).toBeGreaterThan(1);
    expect(callsDuringStream).toBeLessThan(20);
    expect(callsFor("review")).toBe(0);

    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS);
    expect(callsFor("goal")).toBeGreaterThanOrEqual(callsDuringStream);
    expect(callsFor("review")).toBe(0);
  });

  it("still reloads both detail and view on state.lost recovery without duplicate detail fetch", async () => {
    await openReview();

    emitTrace("verify_started");
    __bumpLost();

    expect(callsFor("goal")).toBe(1);
    expect(callsFor("review")).toBe(1);

    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS * 2);
    expect(callsFor("goal")).toBe(1);
    expect(callsFor("review")).toBe(1);

    // Subsequent events after state.lost still schedule detail reloads.
    emitTrace("criterion_result");
    await vi.advanceTimersByTimeAsync(DETAIL_RELOAD_DEBOUNCE_MS);
    expect(callsFor("goal")).toBe(2);
    expect(callsFor("review")).toBe(1);
  });
});
