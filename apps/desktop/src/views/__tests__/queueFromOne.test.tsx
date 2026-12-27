import { render } from "@solidjs/testing-library";
import { invoke } from "@tauri-apps/api/core";
import { expect, it, vi } from "vitest";

import type { MergeQueueEntry } from "../../gen/MergeQueueEntry";

vi.mock("../../data/store", () => ({
  state: { settings: { language: "en" }, projects: [], goals: {}, inbox: [], now: 0, desk: { env: null, sandbox: null, engines: [] }, counts: { rev: 0 } },
  toast: () => {},
  act: async <T,>(fn: () => Promise<T>) => fn(),
  goalList: () => [],
}));
const { Operations } = await import("../Operations");

it("the merge queue counts from one, as the supervisor does", async () => {
  // `merge_queue.position` is 1..=N in each project (tower-store's merge_queue.rs).
  const entry = (goal_id: string, position: number): MergeQueueEntry => ({ goal_id, project_id: "p", goal_title: goal_id, branch: null, position, status: "queued", conflict_files: [], updated_at: 0 });
  vi.mocked(invoke).mockImplementation((async (cmd: string) => (cmd === "merge_queue" ? [entry("G-1", 1), entry("G-2", 2)] : null)) as typeof invoke);
  const { container } = render(() => <Operations />);
  await vi.waitFor(() => expect([...container.querySelectorAll(".mq-pos")].map((c) => c.textContent)).toEqual(["#1", "#2"]));
});
