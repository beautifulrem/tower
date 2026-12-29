import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { GoalDetail } from "../../../gen/GoalDetail";

const goal = vi.hoisted(() => ({ id: "G-1", state: "running", verified_pin: null, progress: { verified: 0, observed: 0, machine: 0, human: 1, human_done: 0 } }));
vi.mock("../../../data/store", () => ({
  state: { settings: { language: "en" }, goals: { "G-1": goal }, inbox: [], desk: { env: { issues: [] }, engines: [] }, now: 0 },
  toast: vi.fn(),
  act: async <T,>(fn: () => Promise<T>) => fn(),
}));
const { CriterionRow } = await import("../CriterionRow");
const { AcceptPanel } = await import("../../review/panels");

const human = { criterion: { id: "C1", title: "Looks right", kind: { type: "human" } }, verified: null, passed_on_base: null, observed: null, human_checked: false };
const why = "The agent is running; pause it to check this";
const places = {
  "the goal page": (state: string) => render(() => <CriterionRow goalId="G-1" c={human as never} state={state} />),
  "the accept panel": (state: string) => {
    goal.state = state;
    const detail = { criteria: [human], claims: [], sentinels: [], runs: [] } as unknown as GoalDetail;
    return render(() => <AcceptPanel id="G-1" viewed={1} total={1} detail={detail} onRetry={() => {}} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
  },
};

describe.each(Object.entries(places))("a human criterion on %s", (_, show) => {
  it("cannot be ticked while the agent works on it, and says why; once it stopped, it can", () => {
    const { unmount } = show("running");
    expect((screen.getByRole("checkbox") as HTMLInputElement).disabled).toBe(true);
    expect(screen.queryByText(why)).not.toBeNull();
    unmount();
    show("in_review");
    expect((screen.getByRole("checkbox") as HTMLInputElement).disabled).toBe(false);
    expect(screen.queryByText(why)).toBeNull();
  });
});
