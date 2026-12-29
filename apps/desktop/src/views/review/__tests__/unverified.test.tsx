import { fireEvent, render, screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { GoalDetail } from "../../../gen/GoalDetail";
import { invoked } from "../../../test/setup";

vi.mock("../../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({ settings: { language: "en" }, goals: {} as Record<string, unknown>, inbox: [], desk: { env: { issues: [] } } });
  return { state, toast: vi.fn(), act: async <T,>(fn: () => Promise<T>) => fn(), __goal: (over: object) => setState("goals", { "G-1": { id: "G-1", state: "in_review", project_id: "p", project_name: "shop", branch: null, pr: null, ...over } }) };
});
const { AcceptPanel } = await import("../panels");
const { __goal } = (await import("../../../data/store")) as unknown as { __goal: (over: object) => void };

const machine = { verified: 0, observed: 0, machine: 2, human: 0, human_done: 0 };
const exec = (id: string, verified: unknown = null) => ({ criterion: { id, title: id, kind: { type: "exec", command: "true", timeout_secs: 1 } }, verified, passed_on_base: null, observed: null, human_checked: false });
const human = (id: string, human_checked = false) => ({ criterion: { id, title: id, kind: { type: "human" } }, verified: null, passed_on_base: null, observed: null, human_checked });
const details = (criteria: unknown[]) => ({ criteria, claims: [], sentinels: [], runs: [] }) as unknown as GoalDetail;
const stale = { pin: "old", passed: true, exit_code: 0, duration_ms: 1, output_tail: "", at: 0, stale: true, held_out: false };

const retry = vi.fn();
const open = (detail: GoalDetail | undefined, loading = false) => {
  render(() => <AcceptPanel id="G-1" viewed={1} total={1} detail={detail} loading={loading} onRetry={retry} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
  const primary = document.querySelector<HTMLButtonElement>(".panel-actions .btn-primary")!;
  return { primary, words: screen.getByRole("dialog").textContent!, reason: document.querySelector(".panel-actions .panel-reason")?.textContent };
};

describe("a snapshot nothing vouches for is not accepted", () => {
  beforeEach(() => {
    invoked.length = 0;
    retry.mockClear();
  });

  for (const [name, detail] of [
    ["never verified", details([exec("C1"), exec("C2")])],
    ["only an older snapshot was verified", details([exec("C1", stale), exec("C2", stale)])],
  ] as const) {
    it(`${name}: says so, never that it passed, and verifying again is right there`, () => {
      __goal({ verified_pin: null, progress: machine });
      const { primary, words, reason } = open(detail);
      expect(words).not.toMatch(/pass(ed)?\b/i);
      expect([primary.disabled, reason]).toEqual([true, "Not machine-verified"]);
      fireEvent.click(screen.getByRole("button", { name: "Verify again" }));
      expect(invoked.map((i) => i.cmd)).toEqual(["retry_verify"]);
    });
  }

  it("the goal's details could not be read: says so, with a retry, and nothing about what they hold", () => {
    __goal({ verified_pin: "a4a90b2", progress: { ...machine, verified: 2 } });
    const { primary, words, reason } = open(undefined);
    expect(words).not.toMatch(/pass(ed)?\b|clear|0 high/i);
    expect([primary.disabled, reason]).toEqual([true, "Couldn't load this"]);
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(retry).toHaveBeenCalledOnce();
  });

  it("the goal's details are still being read: says that, not that they could not be", () => {
    __goal({ verified_pin: "a4a90b2", progress: { ...machine, verified: 2 } });
    const { primary, reason } = open(undefined, true);
    expect([primary.disabled, reason]).toEqual([true, "Loading…"]);
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it("a human-only goal whose checked snapshot is no longer current explains why verification is needed and offers Verify again without blaming a machine criterion", () => {
    __goal({ verified_pin: null, progress: { verified: 0, observed: 0, machine: 0, human: 1, human_done: 1 } });
    const { primary, words, reason } = open(details([human("H1", true)]));
    expect([primary.disabled, reason]).toEqual([true, "Verify current snapshot first"]);
    expect(words).toContain("The current snapshot is not verified for this contract; verify again so Tower can check it before accepting.");
    expect(words).toContain("This goal has no machine criteria: accepting rests entirely on your judgement.");
    expect(words).not.toMatch(/not machine-verified|fail(ed)?\b|pass(ed)?\b/i);
    fireEvent.click(screen.getByRole("button", { name: "Verify again" }));
    expect(invoked.map((i) => i.cmd)).toEqual(["retry_verify"]);
  });

  it("a fresh human-only goal with all human checks completed can be accepted", () => {
    __goal({ verified_pin: "a4a90b2", progress: { verified: 0, observed: 0, machine: 0, human: 1, human_done: 1 } });
    const { primary, words, reason } = open(details([human("H1", true)]));
    expect([primary.disabled, reason]).toEqual([false, undefined]);
    expect(screen.queryByRole("button", { name: "Verify again" })).toBeNull();
    expect(words).toContain("This goal has no machine criteria: accepting rests entirely on your judgement.");
    expect(words).toContain("Snapshot fresh");
    expect(words).toContain("Human checks clear");
  });
});
