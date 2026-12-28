import { render, waitFor } from "@solidjs/testing-library";
import { invoke } from "@tauri-apps/api/core";
import { describe, expect, it, vi } from "vitest";

const goal = (over: object = {}) => ({
  id: "G-1", title: "Goal", state: "in_review", verified_pin: null, progress: { verified: 0, observed: 0, machine: 2, human: 0, human_done: 0 }, needs_you: 0,
  run_no: 1, rework_cycles: 0, max_rework: 3, updated_at: 0, cost_usd: 0, budget: { soft_usd: 1, hard_usd: 2, soft_hours: 1, hard_hours: 2 }, overlaps: [], diffstat: null, ...over,
});
vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({ settings: { language: "en", muted_goals: [] }, goals: {} as Record<string, unknown>, projects: [], engines: [], inbox: [], snoozed: [], now: 0 });
  return { state, toast: vi.fn(), act: async <T,>(fn: () => Promise<T>) => fn(), onTrace: () => () => {}, refreshProjects: async () => {}, goalList: () => [], __goal: (g: { id: string }) => setState("goals", g.id, g) };
});
const { __goal } = (await import("../../data/store")) as unknown as { __goal: (g: object) => void };
const { LifecycleGlyph } = await import("../Glyph");
const { PeekDrawer } = await import("../PeekDrawer");
const { Trace } = await import("../Trace");

const answer = (replies: Record<string, unknown>) => vi.mocked(invoke).mockImplementation((async (cmd: string) => replies[cmd] ?? null) as typeof invoke);
/** The result marks under `root`, by the words a screen reader gets. */
const marks = (root: ParentNode) => [...root.querySelectorAll(".result")].map((m) => [m.className, m.getAttribute("title")]);

describe("a green check is a pass that counts, on the snapshot you see", () => {
  it("the peek draws a result of an older snapshot as stale, passed or not, and tells no red to green of it", async () => {
    const summary = goal();
    __goal(summary);
    const criterion = (id: string, passed: boolean, stale: boolean) => ({
      criterion: { id, title: id, kind: { type: "exec", command: "true", timeout_secs: 1 } }, passed_on_base: false, observed: null, human_checked: false,
      verified: { pin: "p", passed, exit_code: 0, duration_ms: 1, output_tail: "", at: 0, stale, held_out: false },
    });
    answer({ goal: { summary, criteria: [criterion("C1", true, true), criterion("C2", false, true), criterion("C3", true, false)], claims: [], runs: [], sentinels: [], contract: {} } });
    const { container } = render(() => <PeekDrawer goalId="G-1" onClose={() => {}} />);
    await waitFor(() => expect(container.querySelectorAll(".peek-crit-item")).toHaveLength(3));
    const rows = [...container.querySelectorAll(".peek-crit-item")];
    expect(rows.map((r) => marks(r)[0])).toEqual([["result result-stale", "Stale"], ["result result-stale", "Stale"], ["result result-pass", "passed"]]);
    expect(rows.map((r) => r.textContent!.includes("red → green"))).toEqual([false, false, true]);
  });

  it("a merged goal whose pass does not count wears the mark of one without machine evidence, and says why", () => {
    const merged = (not_evidence: boolean, pin: string | null) => {
      const { container } = render(() => <LifecycleGlyph goal={goal({ state: "integrated", verified_pin: pin, progress: { ...goal().progress, verified: 2, not_evidence } }) as never} />);
      return container.querySelector("svg")!;
    };
    const [counts, held, none] = [merged(false, "p"), merged(true, "p"), merged(false, null)];
    expect(held.innerHTML).toBe(none.innerHTML);
    expect(held.getAttribute("stroke")).toBe(none.getAttribute("stroke"));
    expect(held.innerHTML).not.toBe(counts.innerHTML);
    expect([counts, held, none].map((g) => g.getAttribute("aria-label"))).toEqual(["Merged", "Merged, Passed, doesn't count", "Merged"]);
  });

  it("the trace tells how a test went before the change without colour: failing there is what a new test should do", async () => {
    const event = (passed: boolean) => ({ kind: "baseline_result", criterion: "C1", command: "true", base: "abcdef1234567", passed, error: null });
    answer({ trace: [true, false].map((passed, i) => ({ seq: 2 - i, goal_id: "G-1", at: 0, source: "tower", event: event(passed) })) });
    const { container } = render(() => <Trace id="G-1" />);
    await waitFor(() => expect(marks(container)).toHaveLength(2));
    expect(marks(container)).toEqual([["result", "failed"], ["result", "passed"]]);
  });
});
