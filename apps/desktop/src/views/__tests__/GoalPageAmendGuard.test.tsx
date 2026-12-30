import { fireEvent, render } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { GoalSummary } from "../../gen/GoalSummary";
import type { LifecycleState } from "../../gen/LifecycleState";

const menuListeners = new Map<string, (e: { payload: string }) => void>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, cb: (e: { payload: string }) => void) => {
    menuListeners.set(event, cb);
    return () => {
      menuListeners.delete(event);
    };
  }),
}));

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en", engine: "pi", muted_goals: [] as string[], quiet_until: null },
    goals: {} as Record<string, GoalSummary>,
    projects: [{ id: "p1", name: "shop", test_command: "pnpm test" }],
    inbox: [],
    streams: {} as Record<string, string>,
    lost: false,
    desk: { env: null, sandbox: null, engines: [] },
  });
  return {
    state,
    toast: vi.fn(),
    act: async <T,>(fn: () => Promise<T>) => fn(),
    onTrace: () => () => {},
    setGoalMuted: vi.fn(async () => true),
    __setGoal: (g: GoalSummary) => setState("goals", g.id, g),
  };
});

vi.mock("../../data/api", () => ({
  api: {
    goal: vi.fn(async () => undefined),
    markViewed: vi.fn(async () => {}),
    pause: vi.fn(async () => {}),
    resume: vi.fn(async () => {}),
    undoRollback: vi.fn(async () => {}),
  },
  errorText: (e: unknown) => String(e),
}));

const { GoalPage } = await import("../GoalPage");
const { __setGoal } = (await import("../../data/store")) as unknown as { __setGoal: (g: GoalSummary) => void };
const nav = await import("../../lib/nav");

function makeGoal(id: string, state: LifecycleState): GoalSummary {
  return {
    id,
    project_id: "p1",
    project_name: "shop",
    title: `Goal ${id}`,
    state,
    pause_reason: null,
    mode: "idle",
    live_line: null,
    needs_you: 0,
    progress: { verified: 1, observed: 1, machine: 1, human: 0, human_done: 0 },
    diffstat: { files: 1, additions: 2, deletions: 0 },
    verified_pin: "abc1234",
    branch: "tower/g-0001",
    pr: null,
    run_no: 1,
    rework_cycles: 0,
    max_rework: 3,
    cost_usd: 0.1,
    cost_unmeasured: false,
    budget: { soft_usd: 5, hard_usd: 8, wall_minutes: 90 },
    wall_ms: 1000,
    created_at: 1000,
    updated_at: 1000,
    run_started_at: null,
    last_viewed_at: null,
    overlaps: [],
    depends_on: [],
    engine: "pi",
    sandbox_tier: "default",
  };
}

describe("GoalPage amend guards", () => {
  beforeEach(() => {
    nav.go({ name: "goal", id: "G-0001" });
  });

  it("blocks shift+e and goal:amend when the goal is accepted or integrated", () => {
    for (const st of ["accepted", "integrated"] as const) {
      nav.go({ name: "goal", id: "G-0001" });
      __setGoal(makeGoal("G-0001", st));
      const { unmount } = render(() => <GoalPage id="G-0001" />);

      fireEvent.keyDown(document.body, { key: "E", code: "KeyE", shiftKey: true });
      expect(nav.route(), `shift+e in ${st}`).toEqual({ name: "goal", id: "G-0001" });

      menuListeners.get("tower://menu")?.({ payload: "goal:amend" });
      expect(nav.route(), `goal:amend in ${st}`).toEqual({ name: "goal", id: "G-0001" });

      unmount();
    }
  });

  it("allows shift+e and goal:amend when the goal is in_review", () => {
    __setGoal(makeGoal("G-0001", "in_review"));
    const { unmount } = render(() => <GoalPage id="G-0001" />);

    fireEvent.keyDown(document.body, { key: "E", code: "KeyE", shiftKey: true });
    expect(nav.route()).toEqual({ name: "new", amendId: "G-0001" });

    nav.go({ name: "goal", id: "G-0001" });
    menuListeners.get("tower://menu")?.({ payload: "goal:amend" });
    expect(nav.route()).toEqual({ name: "new", amendId: "G-0001" });

    unmount();
  });
});
