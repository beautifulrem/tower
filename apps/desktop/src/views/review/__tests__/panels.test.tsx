import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { GoalDetail } from "../../../gen/GoalDetail";

vi.mock("../../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en", muted_goals: [] as string[], quiet_until: null },
    goals: {
      "G-0001": { id: "G-0001", state: "in_review", verified_pin: "a4a90b2deadbeef", branch: null, pr: null, project_id: "p1", project_name: "shop", progress: { verified: 2, observed: 1, machine: 2, human: 1, human_done: 0 } },
    } as Record<string, unknown>,
    inbox: [],
    desk: { env: { issues: [] } as { issues: Array<{ kind: string }> } | null },
  });
  return { state, toast: vi.fn(), act: async <T,>(fn: () => Promise<T>) => fn(), __setEnvIssues: (issues: Array<{ kind: string }> | null) => setState("desk", "env", issues && { issues }), __setProgress: (p: unknown) => (setState as (...path: unknown[]) => void)("goals", "G-0001", "progress", p), __setPin: (pin: string | null) => (setState as (...path: unknown[]) => void)("goals", "G-0001", "verified_pin", pin) };
});

const { AcceptPanel, VerifyPanel } = await import("../panels");
const { __setEnvIssues, __setProgress, __setPin } = (await import("../../../data/store")) as unknown as { __setEnvIssues: (issues: Array<{ kind: string }> | null) => void; __setProgress: (p: unknown) => void; __setPin: (pin: string | null) => void };

const detail = {
  criteria: [
    { criterion: { id: "C1", title: "Tests pass", kind: { type: "exec", command: "npm test", timeout_secs: 600 } }, verified: null, passed_on_base: null, observed: null, human_checked: false },
    { criterion: { id: "H1", title: "Looks right in the browser", kind: { type: "human" } }, verified: null, passed_on_base: null, observed: null, human_checked: false },
  ],
  claims: [{ id: "a1", kind: "assumption", text: "quantities are always 1", criterion: null, at: 0, run_no: 1, approved: null, consistency: "unsupported", evidence: null }],
  sentinels: [{ sentinel: "expectations_changed", severity: 3, title: "Changed what a test expects", detail: "tests/total.test.ts" }],
  runs: [],
} as unknown as GoalDetail;

describe("VerifyPanel", () => {
  it("with machine criteria and no verified pin (your edit in review moved it), says not machine-verified, never that there are none", () => {
    __setPin(null);
    try {
      const { container } = render(() => <VerifyPanel id="G-0001" detail={detail} loading={false} onClose={() => {}} />);
      const head = container.querySelector(".verify-head")!.textContent!;
      expect(head).not.toContain("no machine criteria");
      expect(head).toContain("Not machine-verified");
    } finally {
      __setPin("a4a90b2deadbeef");
    }
  });

  it("with no machine criteria, says accepting rests on your judgement", () => {
    __setPin(null);
    __setProgress({ verified: 0, observed: 0, machine: 0, human: 1, human_done: 0 });
    try {
      const { container } = render(() => <VerifyPanel id="G-0001" detail={detail} loading={false} onClose={() => {}} />);
      expect(container.querySelector(".verify-head")!.textContent).toContain("no machine criteria");
    } finally {
      __setPin("a4a90b2deadbeef");
      __setProgress({ verified: 2, observed: 1, machine: 2, human: 1, human_done: 0 });
    }
  });

  it("puts the pictures first: look criteria stand above the output tails, each row keeping its id", () => {
    const withLook = {
      ...detail,
      criteria: [
        ...detail.criteria,
        {
          criterion: { id: "C3", title: "The checkout page still looks right", kind: { type: "look", start: "npm run dev", url: "http://localhost:3000/", timeout_secs: 60 } },
          verified: null,
          passed_on_base: null,
          look: { base: null, pin: null, base_error: "not captured", pin_error: "not captured" },
          observed: null,
          human_checked: false,
        },
      ],
    } as unknown as GoalDetail;
    const { container } = render(() => <VerifyPanel id="G-0001" detail={withLook} loading={false} onClose={() => {}} />);
    const ids = [...container.querySelectorAll(".verify-item .criterion-row > .num")].map((el) => el.textContent);
    expect(ids).toEqual(["C3", "C1", "H1"]);
  });

  it("puts what most needs your eye first: after the pictures, a pass that is not evidence, then a failure, and the passes last", () => {
    const v = (passed: boolean) => ({ pin: "a4a90b2deadbeef", passed, exit_code: passed ? 0 : 1, duration_ms: 900, output_tail: "", at: 0, stale: false, held_out: false });
    const exec = (id: string, verified: unknown, canary?: string) => ({
      criterion: { id, title: id, kind: { type: "exec", command: "npm test", timeout_secs: 60 } },
      verified,
      passed_on_base: null,
      observed: null,
      human_checked: false,
      canary,
    });
    const mixed = { ...detail, criteria: [exec("C1", v(true)), exec("C2", v(true)), exec("C3", null), exec("C4", v(false)), exec("C5", v(true), "tampered")] } as unknown as GoalDetail;
    const { container } = render(() => <VerifyPanel id="G-0001" detail={mixed} loading={false} onClose={() => {}} />);
    const ids = [...container.querySelectorAll(".verify-item .criterion-row > .num")].map((el) => el.textContent);
    expect(ids).toEqual(["C5", "C4", "C3", "C1", "C2"]);
  });
});

describe("AcceptPanel", () => {
  it("accepting is not blocked by a tampered canary alone", () => {
    const checked = { ...detail, criteria: detail.criteria.map((c) => ({ ...c, human_checked: true })) } as GoalDetail;
    render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={checked} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect((screen.getByText("Accept anyway").closest("button") as HTMLButtonElement).disabled).toBe(false);
  });

  it("lists what is still open: the assumption, the sentinel and the unviewed units", () => {
    render(() => <AcceptPanel id="G-0001" viewed={1} total={3} detail={detail} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect(screen.getByText(/Unconfirmed assumption: quantities are always 1/)).toBeTruthy();
    expect(screen.getByText("Changed what a test expects")).toBeTruthy();
    expect(screen.getByText("Sentinels")).toBeTruthy();
    expect(screen.getByText(/2 review units not marked reviewed/)).toBeTruthy();
    // Said once: the unviewed units are in the open list, not repeated as a count.
    expect(screen.queryByText(/reviewed 1\/3/)).toBeNull();
  });

  it("blocks accepting until every human criterion is checked, saying so on the criterion's own row and beside the disabled button", () => {
    render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={detail} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect(screen.getByText("Waiting for your check")).toBeTruthy();
    // Not only in a tooltip: the reason stands next to the button it disables, and leads to the box to tick.
    expect(screen.getByText("Tick H1 first").closest(".panel-actions")).toBeTruthy();
    const accept = screen.getByText("Accept anyway").closest("button")!;
    expect(accept.disabled).toBe(true);
    expect(screen.getByText(/reviewed 3\/3/)).toBeTruthy();
  });

  it("does not put a focus ring on a button when it opens", () => {
    render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={detail} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect(document.activeElement?.getAttribute("role")).toBe("dialog");
  });

  it("says the verifier's word with its pin", () => {
    const quiet = { ...detail, sentinels: [] } as unknown as GoalDetail;
    render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={quiet} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect(screen.getByText("@a4a90b2")).toBeTruthy();
    expect(screen.getByText(/All 2 machine criteria passed/)).toBeTruthy();
  });

  // As the supervisor counts (summaries.rs `progress`): a high finding of this verification holds every pass, so the
  // stamp is withheld and the sentence says none counts, rather than "All passed" over a red sentinel.
  it("counts no pass while a high-severity finding of this verification stands", () => {
    const { container } = render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={detail} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect(container.querySelector(".stamp.stamp-tampered")).not.toBeNull();
    expect(screen.queryByText(/All 2 machine criteria passed/)).toBeNull();
    expect(screen.getByText(/2 machine criteria passed; none counts while a high-severity finding stands/)).toBeTruthy();
  });

  it("names a counted pass's caveats as a judgement, so accepting asks twice, under the stamp that says so", () => {
    const base = { verified: 2, observed: 1, machine: 2, human: 1, human_done: 0 };
    __setProgress({ ...base, qualified: { test_machinery: true, assertions_unchecked: false, flaky: true } });
    try {
      const calm = { ...detail, sentinels: [], claims: [], criteria: detail.criteria.map((c) => ({ ...c, human_checked: true })) } as unknown as GoalDetail;
      const { container } = render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={calm} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
      const stamp = container.querySelector(".stamp")!;
      expect(stamp.classList.contains("stamp-tampered")).toBe(false);
      expect(stamp.textContent).toContain("Verified, with caveats");
      const judgement = container.querySelector(".open-judgement")!;
      expect(judgement.textContent).toContain("code reaches into the test runner, flaky: passed on rerun");
      expect(judgement.querySelector(".mark-attention")).not.toBeNull();
      expect(screen.getByText("Accept anyway")).toBeTruthy();
    } finally {
      // A store merges objects: the caveats are cleared by name.
      __setProgress({ ...base, qualified: undefined });
    }
  });

  it("waits for the identity check before enabling acceptance", () => {
    __setEnvIssues(null);
    try {
      const checked = { ...detail, criteria: detail.criteria.map((c) => ({ ...c, human_checked: true })) } as GoalDetail;
      const { container } = render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={checked} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
      const accept = screen.getByText("Accept anyway").closest("button")!;
      expect(accept.disabled).toBe(true);
      expect(container.querySelector(".panel-blockers")!.textContent).toContain("Checking…");
      __setEnvIssues([]);
      expect(accept.disabled).toBe(false);
    } finally {
      __setEnvIssues([]);
    }
  });

  it("without a git identity blocks accepting and offers the form, for this repository by default", () => {
    __setEnvIssues([{ kind: "git_identity_missing" }]);
    try {
      const checked = { ...detail, criteria: detail.criteria.map((c) => ({ ...c, human_checked: true })) } as GoalDetail;
      const { container } = render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={checked} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
      expect(container.querySelector(".panel-blockers")!.textContent).toMatch(/git has no name and email/);
      expect((screen.getByText("Accept anyway").closest("button") as HTMLButtonElement).disabled).toBe(true);
      expect((screen.getByLabelText("Only for shop") as HTMLInputElement).checked).toBe(true);
    } finally {
      __setEnvIssues([]);
    }
  });

  it("with an item that needs your judgement, the primary reads Accept anyway and takes two presses; the items stand first, by weight", async () => {
    const { invoked } = await import("../../../test/setup");
    const checked = { ...detail, criteria: detail.criteria.map((c) => ({ ...c, human_checked: true })) } as GoalDetail;
    const { container } = render(() => <AcceptPanel id="G-0001" viewed={1} total={3} detail={checked} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    const groups = [...container.querySelectorAll(".panel-section > .meta.t3")].map((el) => el.textContent);
    expect(groups).toEqual(["Not evidence, or needs your judgement", "To look at"]);
    expect(container.querySelector(".open-judgement")!.textContent).toMatch(/Changed what a test expects/);
    expect(container.querySelector(".open-notice")!.textContent).toMatch(/quantities are always 1/);
    const button = screen.getByText("Accept anyway").closest("button")!;
    const before = invoked.filter((c) => c.cmd === "accept").length;
    button.click();
    // Armed, not sent: the button says what it is over, and that a second press is needed.
    expect(button.classList.contains("armed")).toBe(true);
    expect(button.textContent).toBe("Press again to accept anyway");
    expect(invoked.filter((c) => c.cmd === "accept").length).toBe(before);
    button.click();
    await Promise.resolve();
    expect(invoked.filter((c) => c.cmd === "accept").length).toBe(before + 1);
  });

  it("with nothing red open, accepting is one press, under the plain heading", async () => {
    const { invoked } = await import("../../../test/setup");
    const calm = { ...detail, sentinels: [], criteria: detail.criteria.map((c) => ({ ...c, human_checked: true })) } as unknown as GoalDetail;
    const { container } = render(() => <AcceptPanel id="G-0001" viewed={1} total={3} detail={calm} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect([...container.querySelectorAll(".panel-section > .meta.t3")].map((el) => el.textContent)).toEqual(["Still open (does not block accepting)"]);
    const before = invoked.filter((c) => c.cmd === "accept").length;
    screen.getByText("Accept and write branch").closest("button")!.click();
    await Promise.resolve();
    expect(invoked.filter((c) => c.cmd === "accept").length).toBe(before + 1);
  });

  it("does not count a pass with a tampered canary: the seal is withheld, the sentence says how many count, and the criterion heads the open list", () => {
    const tampered = {
      ...detail,
      sentinels: [],
      criteria: [
        ...detail.criteria,
        {
          criterion: { id: "C2", title: "Rounding tests pass", kind: { type: "exec", command: "node --test", timeout_secs: 120 } },
          verified: { pin: "a4a90b2deadbeef", passed: true, exit_code: 0, duration_ms: 900, output_tail: "", at: 0, stale: false, held_out: false, held_out_proof: null },
          passed_on_base: null,
          observed: null,
          human_checked: false,
          canary: "tampered",
        },
      ],
    } as unknown as GoalDetail;
    const { container } = render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={tampered} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    expect(container.querySelector(".stamp.stamp-tampered")).not.toBeNull();
    expect(screen.queryByText(/All 2 machine criteria passed/)).toBeNull();
    expect(screen.getByText(/1 of 2 machine criteria count: in one, a test that must fail passed/)).toBeTruthy();
    const open = [...container.querySelectorAll(".panel-section .row.meta")].map((el) => el.textContent ?? "");
    expect(open[0]).toMatch(/C2: a test that must fail passed, so this pass doesn't count/);
    // The same ! the pass wears everywhere else; the red × is a sentinel's.
    const first = container.querySelector(".panel-section .row.meta")!;
    expect(first.querySelector(".mark-attention")).not.toBeNull();
    expect(first.querySelector(".mark-danger")).toBeNull();
  });

  it("displays the physical Acceptance Seal 4-point pre-flight checklist", () => {
    const clean = {
      ...detail,
      sentinels: [],
      criteria: detail.criteria.map((c) => ({ ...c, human_checked: true })),
    } as unknown as GoalDetail;
    const { container } = render(() => <AcceptPanel id="G-0001" viewed={3} total={3} detail={clean} onHumanCheck={() => {}} onClose={() => {}} onDone={() => {}} />);
    const checks = [...container.querySelectorAll(".seal-check")].map((el) => el.textContent);
    expect(checks).toEqual(["Snapshot fresh", "0 high sentinels", "Human checks clear", "No goal changes the same files"]);
  });
});

describe("ChangesPanel steering dispatch & Review extras", () => {
  it("dispatches anchored comments as steering directives on ⌘↩", async () => {
    const { ChangesPanel } = await import("../panels");
    const { invoked } = await import("../../../test/setup");
    const before = invoked.filter((c) => c.cmd === "request_changes").length;
    const { container } = render(() => (
      <ChangesPanel
        id="G-0001"
        comments={[{ path: "src/cart.ts", line: 11, text: "Multiply instead of add" }]}
        onClose={() => {}}
        onSent={() => {}}
        onRemove={() => {}}
      />
    ));
    // The sheet says what goes to the agent: the line comments, counted, with the summary.
    expect(screen.getByText("1 line comment goes to the agent with your summary")).toBeTruthy();
    const ta = container.querySelector("textarea")!;
    ta.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }));
    await Promise.resolve();
    expect(invoked.filter((c) => c.cmd === "request_changes").length).toBe(before + 1);
  });

  it("renders dashed UnitNarrative Claim card with solid risk badges", async () => {
    const { UnitNarrative } = await import("../notes");
    const { container } = render(() => (
      <UnitNarrative
        claim="Replaced addition with multiplication in total() to fix pricing."
        riskReasons={[{ file: "pricing.test.ts", class: "expectation_changed", label: "Expectation changed", risk: 3 }]}
        highSentinels={["Bypass pattern"]}
      />
    ));
    expect(container.querySelector(".unit-narrative.prov-claim")).not.toBeNull();
    expect(screen.getByText(/Agent claims why/)).toBeTruthy();
    expect(screen.getByText("Expectation changed")).toBeTruthy();
    expect(screen.getByText("Bypass pattern")).toBeTruthy();
  });

  it("renders Snapshot Timeline scope switcher with All, Since Last, Last Turn, and Compare Runs", async () => {
    const { TimelineSwitcher } = await import("../Timeline");
    const scopes: string[] = [];
    const compares: Array<[string, string]> = [];
    render(() => (
      <TimelineSwitcher
        scope="compare"
        onScope={(s) => scopes.push(s)}
        previous="prev111"
        pin="pin9999"
        snapshots={[
          { rev: "base000", kind: "base", label: "base @base000", run_no: null, at: null },
          { rev: "run1111", kind: "run_start", label: "R-01 @run1111", run_no: 1, at: 100 },
          { rev: "pin9999", kind: "pin", label: "Current @pin9999", run_no: null, at: 200 },
        ]}
        fromRev="base000"
        toRev="pin9999"
        onCompare={(f, to) => compares.push([f, to])}
        picks={[null, null]}
        onPicks={() => {}}
      />
    ));
    expect(screen.getByRole("tab", { name: "All changes" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Since last review" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Last turn" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Compare runs…" })).toBeTruthy();
    screen.getByRole("tab", { name: "Last turn" }).click();
    expect(scopes).toEqual(["last_turn"]);
  });

  // Review 11, R11-P3-03: an end no point stands at any more left the face blank over a select that fell back to Base.
  it("names a range end no point stands at any more, as the face, the select and its tooltip alike", async () => {
    const { TimelineSwitcher, keyed } = await import("../Timeline");
    const snapshots = [
      { rev: "base000aaaa", kind: "base", label: "", run_no: null, at: null },
      { rev: "run1111aaaa", kind: "run_start", label: "", run_no: 1, at: 100 },
      { rev: "pin9999aaaa", kind: "pin", label: "", run_no: null, at: null },
    ];
    render(() => (
      <TimelineSwitcher scope="compare" onScope={() => {}} previous={null} pin="pin9999aaaa" snapshots={snapshots} fromRev="base000aaaa" toRev="old7777aaaa" onCompare={() => {}} picks={[null, null]} onPicks={() => {}} />
    ));
    const to = screen.getByRole("combobox", { name: "Compare to" }) as HTMLSelectElement;
    expect(to.value).toBe("gone:old7777aaaa");
    expect(to.selectedOptions[0].textContent).toBe("No longer listed @old7777");
    const pick = to.closest(".timeline-pick")!;
    expect(pick.getAttribute("title")).toBe("No longer listed @old7777");
    expect(pick.querySelector(".timeline-pick-face")!.textContent).toBe("No longer listed@old7777");
    expect((screen.getByRole("combobox", { name: "Compare from" }) as HTMLSelectElement).value).toBe(keyed(snapshots)[0].key);
    // Keys say what and where a point is, not when: a fresh verification of the same pin keeps the point you picked.
    expect(keyed([{ ...snapshots[2], kind: "verified", at: 1 }])[0].key).toBe(keyed([{ ...snapshots[2], kind: "verified", at: 2 }])[0].key);
    expect(new Set(keyed([snapshots[1], { ...snapshots[1] }]).map((p) => p.key)).size).toBe(2);
  });
});
