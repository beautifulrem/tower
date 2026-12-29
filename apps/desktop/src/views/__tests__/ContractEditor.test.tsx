import { cleanup, fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en", engine: "pi", default_model: "", default_thinking: "" },
    projects: [{ id: "p1", name: "shop", root: "/x/shop", test_command: "pnpm test", base_branch: "main" }] as Array<{
      id: string;
      name: string;
      root: string;
      test_command: string | null;
      base_branch: string;
    }>,
    goals: {
      "G-0009": {
        id: "G-0009",
        project_id: "p1",
        project_name: "shop",
        title: "Prepare payment schema",
        state: "running",
        pause_reason: null,
        mode: "executing",
        live_line: null,
        progress: { verified: 1, observed: 1, machine: 2, human: 0, human_done: 0 },
        diffstat: null,
        cost_usd: 0.4,
        budget: { soft_usd: 5, hard_usd: 8, wall_minutes: 90 },
        wall_ms: 0,
        run_no: 1,
        rework_cycles: 0,
        max_rework: 3,
        needs_you: 0,
        verified_pin: null,
        branch: null,
        created_at: 1000,
        updated_at: 1000,
        run_started_at: null,
        last_viewed_at: null,
        overlaps: [],
        pr: null,
        engine: "pi",
      },
    } as Record<string, Record<string, unknown>>,
    inbox: [],
    desk: { env: { issues: [] } as { issues: { kind: string }[] } | null, engines: [] },
  });
  return {
    state,
    setState,
    setEnv: (env: typeof state.desk.env) => setState("desk", "env", env),
    toast: vi.fn(),
    act: async <T,>(fn: () => Promise<T>) => {
      try {
        return await fn();
      } catch {
        return undefined;
      }
    },
    goalList: () => Object.values(state.goals),
  };
});

const nativeChoice = vi.hoisted(() => ({ next: null as string | null }));
vi.mock("../../lib/native", async (orig) => {
  const actual = await orig<typeof import("../../lib/native")>();
  return {
    ...actual,
    popupChoice: async () => nativeChoice.next,
  };
});

const validated: unknown[] = [];
const draft = vi.hoisted(() => ({
  tier: "default",
  fail: false,
  goalFails: false,
  holdout: "ok" as "ok" | "none" | "ratifyFails",
  atts: [] as Array<Record<string, unknown>>,
  createGate: null as Promise<void> | null,
  goalGate: null as Promise<void> | null,
  criteria: null as Array<Record<string, unknown>> | null,
  validate: null as ((c: { intent: string } & Record<string, unknown>) => Array<{ level: "error" | "warning"; field: string; message: string }> | Promise<Array<{ level: "error" | "warning"; field: string; message: string }>>) | null,
}));
const look = {
  id: "C4",
  title: "The checkout page still looks right",
  kind: { type: "look", start: "npm run dev", url: "http://localhost:3000/checkout", timeout_secs: 60, steps: ["click #buy", "type #qty 2"] },
};
vi.mock("../../data/api", async () => {
  const { invoke } = await import("@tauri-apps/api/core");
  return {
    api: {
      models: async () => [
        { provider: "anthropic", id: "claude-sonnet-4-5", name: "Claude Sonnet 4.5", reasoning: true, cost_input: 3, cost_output: 15, context_window: 200000 },
        { provider: "anthropic", id: "claude-opus-4-5", name: "Claude Opus 4.5", reasoning: true, cost_input: 15, cost_output: 75, context_window: 200000 },
      ],
      validateContract: async (c: unknown) => {
        validated.push(structuredClone(c));
        return draft.validate ? await draft.validate(c as { intent: string } & Record<string, unknown>) : [];
      },
      baseTests: async () => null,
      updateDraft: (id: string, title: string, contract: unknown) =>
        draft.fail ? Promise.reject("the draft is invalid") : invoke("update_draft", { id, title, contract }),
      amendContract: (id: string, contract: unknown) => invoke("amend_contract", { id, contract }),
      ratify: (id: string) => invoke("ratify", { id }),
      createGoal: async (g: Record<string, unknown>) => {
        await invoke("create_goal", g);
        await draft.createGate;
        return { id: "G-0100" };
      },
      generateHoldoutDrafts: async (projectId: string, intent: string) => {
        await invoke("generate_holdout_drafts", { projectId, intent });
        if (draft.holdout === "none") throw "the project is gone";
        return [{ id: "d1", filename: "holdout/total.test.js", rationale: "The total with a discount", code: "test('total', () => {});" }];
      },
      ratifyHoldoutDraft: async (projectId: string, filename: string, code: string) => {
        await invoke("ratify_holdout_draft", { projectId, filename, code });
        if (draft.holdout === "ratifyFails") throw "holdout/ is read-only";
        return filename;
      },
      deleteAttachment: (goalId: string, attachmentId: string) => invoke("delete_attachment", { goalId, attachmentId }),
      saveAttachment: async (goalId: string, name: string) => {
        await invoke("save_attachment", { goalId, name });
        return { id: "att_1", name, mime: "image/png", path: "att_1.png", size_bytes: 4, created_at: 1 };
      },
      goal: async () => {
        await draft.goalGate;
        if (draft.goalFails) throw "the store is locked";
        return {
      summary: { title: "Fix the cart total", project_id: "p1" },
      contract: {
        version: 2,
        intent: "Fix it",
        done_when: "",
        constraints: [],
        criteria: draft.criteria ?? [look],
        scope: { include: [], exclude: [], readonly: [] },
        budget: { soft_usd: 5, hard_usd: 8, wall_minutes: 90 },
        autonomy: "standard",
        max_rework: 3,
        setup: "",
        model: "",
        thinking: "",
        stop_conditions: [],
        network: false,
        ports: [],
        loopback_open: false,
        engine: "",
        escalation_model: "",
        escalation_after_reworks: 2,
        attachments: draft.atts,
        sandbox_tier: draft.tier,
        depends_on: [],
      },
    };
      },
  },
  errorText: (e: unknown) => String(e),
  };
});

const { ContractEditor, parsePorts } = await import("../ContractEditor");

describe("a look criterion's steps", () => {
  const lastSteps = () => (validated.at(-1) as { criteria: Array<{ kind: { steps?: string[] } }> }).criteria[0].kind.steps;

  it("are in the contract you amend, numbered and editable: no clause is invisible", async () => {
    const { container } = render(() => <ContractEditor amendId="G-0001" />);
    await waitFor(() => expect(screen.getByLabelText("C4 step 1")).toBeTruthy());
    expect([...container.querySelectorAll(".look-step")].map((li) => `${li.querySelector(".look-step-no")!.textContent} ${(li.querySelector("input") as HTMLInputElement).value}`)).toEqual([
      "01 click #buy",
      "02 type #qty 2",
    ]);
    fireEvent.click(screen.getByText("Step").closest("button")!);
    const third = (await waitFor(() => screen.getByLabelText("C4 step 3"))) as HTMLInputElement;
    expect(third.placeholder).toBe("e.g. press Enter");
    fireEvent.input(third, { target: { value: "wait for .total" } });
    await waitFor(() => expect(lastSteps()).toEqual(["click #buy", "type #qty 2", "wait for .total"]));
    fireEvent.input(third, { target: { value: "drag a b" } });
    await waitFor(() => expect(third.getAttribute("aria-invalid")).toBe("true"));
  });

  it("leave the contract with the last one removed, and a criterion without steps says what steps are", async () => {
    const { container } = render(() => <ContractEditor amendId="G-0001" />);
    await waitFor(() => expect(screen.getByLabelText("C4 step 2")).toBeTruthy());
    fireEvent.click(screen.getByLabelText("Remove step 2"));
    fireEvent.click(screen.getByLabelText("Remove step 1"));
    await waitFor(() => expect(container.querySelectorAll(".look-step")).toHaveLength(0));
    await waitFor(() => expect(lastSteps()).toBeUndefined());
    expect(container.querySelector(".look-steps .field-hint")!.textContent).toMatch(/Before the picture: click, type, press, wait, wait for/);
  });
});

describe("the contract studio", () => {
  it("shows field errors inside their clauses when the paths name a command, cap and line", async () => {
    const { api } = await import("../../data/api");
    const validation = vi.spyOn(api, "validateContract").mockResolvedValue([
      { level: "error", field: "criteria.C1.command", message: "Missing command" },
      { level: "error", field: "budget.soft_usd", message: "Soft cap too high" },
      { level: "error", field: "scope.include.3", message: "Invalid pattern" },
    ]);
    try {
      const { container } = render(() => <ContractEditor amendId="G-0001" />);
      await waitFor(() => expect(container.querySelector(".field-warn")?.textContent).toBe("Missing command"));
      expect(container.querySelector(".editor-grid3 + .field-error")?.textContent).toBe("Invalid pattern");
      expect(container.querySelector(".editor-grid2 .field-error")?.textContent).toBe("Soft cap too high");
    } finally {
      validation.mockRestore();
    }
  });
  it("reads as a 5-clause contract with masthead, numbered clauses, and schedule", () => {
    const { container } = render(() => <ContractEditor projectId="p1" />);
    const mast = container.querySelector(".contract-mast")!;
    expect([...mast.children].map((el) => el.textContent)).toEqual(["New contract", "", "shop"]);
    const heads = [...container.querySelectorAll(".clause-head")].map((h) => `${h.querySelector(".clause-no")!.textContent} ${h.querySelector(".clause-title")!.textContent}`);
    expect(heads).toEqual([
      "01 Intent",
      "02 Acceptance & visual criteria",
      "03 Scope fence & limits",
      "04 Engine, escalation & sandbox",
      "05 Budget & dependencies",
    ]);
    for (const h of container.querySelectorAll(".clause-title")) expect(h.tagName).toBe("H2");
    expect(container.querySelectorAll(".clause-head")[1].querySelectorAll("button")).toHaveLength(3);
    expect(container.querySelector(".section-title")).toBeNull();
  });

  it("declares ports on this machine and can open loopback, both only while the network is off", async () => {
    expect(parsePorts("5432, 6379 5432 x 0 70000")).toEqual([5432, 6379]);
    render(() => <ContractEditor projectId="p1" />);
    expect(screen.getByText("Ports on this machine")).toBeTruthy();
    expect(screen.getByText("Open loopback")).toBeTruthy();
    fireEvent.click(screen.getByRole("switch", { name: /Allow network/ }));
    await waitFor(() => expect(screen.queryByText("Ports on this machine")).toBeNull());
  });

  it("starts where you write: the intent has the focus, and a criterion you add takes it for its title", async () => {
    render(() => <ContractEditor projectId="p1" />);
    await waitFor(() => expect(document.activeElement?.tagName).toBe("TEXTAREA"));
    fireEvent.click(screen.getByRole("button", { name: /^Command$/ }));
    await waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toMatch(/^C\d+ /));
    const ids = Array.from(document.querySelectorAll(".criterion-edit > .num")).map((n) => n.textContent);
    expect(document.activeElement?.getAttribute("aria-label")?.split(" ")[0]).toBe(ids[ids.length - 1]);
  });

  it("supports selecting cross-goal dependencies and sandbox tier defaults", async () => {
    render(() => <ContractEditor projectId="p1" />);
    const depBtn = screen.getByRole("button", { name: /G-0009/ });
    expect(depBtn.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(depBtn);
    expect(depBtn.getAttribute("aria-pressed")).toBe("true");
    await waitFor(() => {
      const latest = validated.at(-1) as { depends_on?: string[]; sandbox_tier?: string; escalation_after_reworks?: number };
      expect(latest?.depends_on).toEqual(["G-0009"]);
      expect(latest?.sandbox_tier).toBe("default");
      expect(latest?.escalation_after_reworks).toBe(2);
    });
  });

  it("claims no sandbox protection until the environment has been checked", async () => {
    const { setEnv } = (await import("../../data/store")) as unknown as { setEnv: (env: { issues: { kind: string }[] } | null) => void };
    setEnv(null);
    try {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      expect(container.querySelector(".clause-summary-items")!.textContent).toContain("Checking…");
      expect(container.textContent).not.toContain("Every run uses the OS kernel sandbox.");
      setEnv({ issues: [{ kind: "no_sandbox" }] });
      expect(container.textContent).toContain("No macOS sandbox");
      expect(container.textContent).not.toContain("Default OS Sandbox");
    } finally {
      setEnv({ issues: [] });
    }
  });

  it("offers no MicroVM tier, even for a contract stored with it: every run is under the OS sandbox, and the clause says so", async () => {
    draft.tier = "micro_vm";
    try {
      const { container } = render(() => <ContractEditor amendId="G-0001" />);
      await waitFor(() => expect(screen.getByLabelText("C4 step 1")).toBeTruthy());
      await new Promise((r) => setTimeout(r, 10));
      expect(container.querySelectorAll('input[name="sandbox_tier"]')).toHaveLength(0);
      const summary = container.querySelector(".clause-summary-items")!.textContent!;
      expect(summary).toContain("Default OS Sandbox");
      expect(summary).not.toContain("MicroVM");
      expect(container.textContent).toContain("Every run uses the OS kernel sandbox.");
      expect(container.textContent).not.toContain("Apple Containerization");
    } finally {
      draft.tier = "default";
    }
  });

  it("opens synthetic holdout drafts as dashed Claim cards and ratifies only on explicit human click", async () => {
    const { invoked } = await import("../../test/setup");
    render(() => <ContractEditor projectId="p1" />);
    fireEvent.click(screen.getByRole("button", { name: /Generate synthetic holdout drafts/ }));
    const ratifyBtns = await waitFor(() => {
      const btns = screen.getAllByRole("button", { name: /Approve into holdout\// });
      expect(btns.length).toBeGreaterThan(0);
      return btns;
    });
    expect(screen.getByText(/Draft claim, inactive until you approve it/)).toBeTruthy();
    const before = invoked.filter((x) => x.cmd === "ratify_holdout_draft").length;
    fireEvent.click(ratifyBtns[0]);
    await waitFor(() => expect(screen.getByText(/You approved, hidden/)).toBeTruthy());
    expect(invoked.filter((x) => x.cmd === "ratify_holdout_draft").length).toBe(before + 1);
  });
});

describe("attachments of a draft", () => {
  const shot = { id: "att_9", name: "checkout.png", mime: "image/png", path: "att_9.png", size_bytes: 4, created_at: 1 };
  const deletes = async () => (await import("../../test/setup")).invoked.filter((x) => x.cmd === "delete_attachment").length;

  it("removing an image and then discarding the edits leaves the saved draft's image in place", async () => {
    draft.atts = [shot];
    try {
      const before = await deletes();
      const { container, unmount } = render(() => <ContractEditor draftId="G-0008" />);
      const remove = await waitFor(() => {
        const b = container.querySelector<HTMLButtonElement>(".att-chip .icon-btn");
        expect(b).toBeTruthy();
        return b!;
      });
      // The cross icon, named for what it does; never the text "×" (review 14, record only).
      expect([remove.textContent, !!remove.querySelector("svg"), remove.getAttribute("aria-label")]).toEqual(["", true, "Remove"]);
      fireEvent.click(remove);
      await waitFor(() => expect(container.querySelector(".att-chip")).toBeNull());
      unmount();
      await new Promise((r) => setTimeout(r, 0));
      expect(await deletes()).toBe(before);
    } finally {
      draft.atts = [];
    }
  });

  it("an image added and removed again, then discarded, leaves no file behind", async () => {
    const { invoked } = await import("../../test/setup");
    const start = invoked.length;
    try {
      const { container, unmount } = render(() => <ContractEditor draftId="G-0008" />);
      const intent = await waitFor(() => {
        const t = container.querySelector<HTMLTextAreaElement>(".field-intent textarea");
        expect(t).toBeTruthy();
        return t!;
      });
      const png = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], "mock.png", { type: "image/png" });
      fireEvent.paste(intent, { clipboardData: { items: [{ kind: "file", getAsFile: () => png }], files: [png] } });
      const remove = await waitFor(() => {
        const b = container.querySelector<HTMLButtonElement>(".att-chip .icon-btn");
        expect(b).toBeTruthy();
        return b!;
      });
      fireEvent.click(remove);
      unmount();
      await new Promise((r) => setTimeout(r, 0));
      expect(invoked.slice(start).some((x) => x.cmd === "delete_attachment" && (x.args as { attachmentId: string }).attachmentId === "att_1")).toBe(true);
    } finally {
      invoked.splice(start);
    }
  });

  it("removing an image and saving deletes its file once the draft without it is saved", async () => {
    const { invoked } = await import("../../test/setup");
    draft.atts = [shot];
    // This save ratifies G-0008; the later tests look for a ratify or a draft update of their own.
    const start = invoked.length;
    try {
      const { container } = render(() => <ContractEditor draftId="G-0008" />);
      const remove = await waitFor(() => {
        const b = container.querySelector<HTMLButtonElement>(".att-chip .icon-btn");
        expect(b).toBeTruthy();
        return b!;
      });
      fireEvent.click(remove);
      const before = await deletes();
      fireEvent.keyDown(window, { key: "Enter", metaKey: true });
      await waitFor(() => expect(invoked.some((x) => x.cmd === "update_draft")).toBe(true));
      await waitFor(() => expect(invoked.filter((x) => x.cmd === "delete_attachment").length).toBe(before + 1));
      const at = invoked.findIndex((x) => x.cmd === "delete_attachment" && (x.args as { attachmentId: string }).attachmentId === "att_9");
      expect(at).toBeGreaterThan(invoked.map((x) => x.cmd).lastIndexOf("update_draft"));
    } finally {
      cleanup();
      invoked.splice(start);
      draft.atts = [];
    }
  });
});

describe("synthetic holdout drafts", () => {
  it("shows no draft when generating failed, and why, never a stand-in to ratify", async () => {
    draft.holdout = "none";
    try {
      render(() => <ContractEditor projectId="p1" />);
      fireEvent.click(screen.getByRole("button", { name: /Generate synthetic holdout drafts/ }));
      await waitFor(() => expect(screen.getByText(/the project is gone/)).toBeTruthy());
      expect(screen.queryByRole("button", { name: /Approve into holdout\// })).toBeNull();
    } finally {
      draft.holdout = "ok";
    }
  });

  it("does not stamp a draft ratified when writing it failed", async () => {
    const { toast } = await import("../../data/store");
    draft.holdout = "ratifyFails";
    try {
      render(() => <ContractEditor projectId="p1" />);
      fireEvent.click(screen.getByRole("button", { name: /Generate synthetic holdout drafts/ }));
      const btn = await waitFor(() => screen.getByRole("button", { name: /Approve into holdout\// }));
      fireEvent.click(btn);
      await waitFor(() => expect(vi.mocked(toast)).toHaveBeenCalledWith("error", expect.stringContaining("read-only")));
      expect(screen.queryByText(/You approved, hidden/)).toBeNull();
      expect(vi.mocked(toast)).not.toHaveBeenCalledWith("success", expect.anything());
      expect(screen.getByRole("button", { name: /Approve into holdout\// })).toBeTruthy();
    } finally {
      draft.holdout = "ok";
    }
  });
});

describe("saving", () => {
  it("never ratifies a draft whose edits failed to save", async () => {
    const { invoked } = await import("../../test/setup");
    draft.fail = true;
    render(() => <ContractEditor draftId="G-0001" />);
    await screen.findByDisplayValue("Fix the cart total");
    fireEvent.keyDown(window, { key: "Enter", metaKey: true });
    await new Promise((r) => setTimeout(r, 0));
    expect(invoked.some((x) => x.cmd === "ratify")).toBe(false);
    draft.fail = false;
  });

  it("creates one goal however fast ⌘↩ is pressed twice", async () => {
    const { invoked } = await import("../../test/setup");
    let open!: () => void;
    draft.createGate = new Promise<void>((r) => (open = r));
    render(() => <ContractEditor projectId="p1" />);
    const before = invoked.filter((x) => x.cmd === "create_goal").length;
    fireEvent.keyDown(window, { key: "Enter", metaKey: true });
    fireEvent.keyDown(window, { key: "Enter", metaKey: true });
    await new Promise((r) => setTimeout(r, 0));
    open();
    expect(invoked.filter((x) => x.cmd === "create_goal").length).toBe(before + 1);
    draft.createGate = null;
  });

  it("leaving while the goal is being created asks nothing and lands on the goal, created once", async () => {
    const { invoked } = await import("../../test/setup");
    const nav = await import("../../lib/nav");
    let open!: () => void;
    draft.createGate = new Promise<void>((r) => (open = r));
    try {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      const intent = container.querySelector(".field-intent textarea") as HTMLTextAreaElement;
      fireEvent.input(intent, { target: { value: "Fix the cart total for discounts" } });
      const before = invoked.filter((x) => x.cmd === "create_goal").length;
      fireEvent.keyDown(window, { key: "Enter", metaKey: true });
      await new Promise((r) => setTimeout(r, 0));
      // Esc, ⌘1 or the sidebar while the save is in flight.
      nav.go({ name: "inbox" });
      await new Promise((r) => setTimeout(r, 0));
      await new Promise((r) => setTimeout(r, 20));
      expect(screen.queryByRole("button", { name: /Keep editing/ })).toBeNull();
      open();
      await waitFor(() => expect(nav.route()).toEqual({ name: "goal", id: "G-0100" }));
      expect(invoked.filter((x) => x.cmd === "create_goal").length).toBe(before + 1);
    } finally {
      draft.createGate = null;
    }
  });

  it("uploads an image pasted into a new contract, so the goal it creates has it", async () => {
    const { invoked } = await import("../../test/setup");
    const { container } = render(() => <ContractEditor projectId="p1" />);
    const intent = container.querySelector(".field-intent textarea") as HTMLTextAreaElement;
    const png = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], "mock.png", { type: "image/png" });
    fireEvent.paste(intent, { clipboardData: { items: [{ kind: "file", getAsFile: () => png }], files: [png] } });
    await waitFor(() => expect(invoked.some((x) => x.cmd === "save_attachment" && (x.args as { goalId: string }).goalId === "draft")).toBe(true));
    fireEvent.keyDown(window, { key: "Enter", metaKey: true });
    await waitFor(() => expect(invoked.some((x) => x.cmd === "create_goal")).toBe(true));
    const sent = invoked.filter((x) => x.cmd === "create_goal").at(-1)!.args as { contract: { attachments: Array<{ path: string; preview?: string }> } };
    expect(sent.contract.attachments.map((a) => [a.path, a.preview])).toEqual([["att_1.png", undefined]]);
  });

  it("never saves a blank form over a draft still loading: the skeleton stands in until it is read", async () => {
    const { invoked } = await import("../../test/setup");
    let open!: () => void;
    draft.goalGate = new Promise<void>((r) => (open = r));
    const { container } = render(() => <ContractEditor draftId="G-0008" />);
    const early = screen.queryByText("Save as draft");
    if (early) fireEvent.click(early);
    fireEvent.keyDown(window, { key: "Enter", metaKey: true });
    const shown = [early === null, container.querySelector(".contract-skeleton") !== null];
    open();
    draft.goalGate = null;
    // Once the draft is drawn, a save sent while it loaded would have been asked for long since.
    await screen.findByDisplayValue("Fix the cart total");
    expect(invoked.filter((x) => x.cmd === "update_draft" && (x.args as { id: string }).id === "G-0008")).toEqual([]);
    expect(shown).toEqual([true, true]);
    expect(container.querySelector(".contract-skeleton")).toBeNull();
  });

  it("never saves over a draft it could not read: the blank form is not your draft", async () => {
    const { invoked } = await import("../../test/setup");
    draft.goalFails = true;
    render(() => <ContractEditor draftId="G-0007" />);
    expect(await screen.findByText("the store is locked")).toBeTruthy();
    expect(screen.queryByText("Save as draft")).toBeNull();
    fireEvent.keyDown(window, { key: "Enter", metaKey: true });
    await new Promise((r) => setTimeout(r, 0));
    expect(invoked.filter((x) => x.cmd === "update_draft" && (x.args as { id: string }).id === "G-0007")).toEqual([]);
    draft.goalFails = false;
  });
});

describe("a title made from the purpose", () => {
  it("keeps a purpose that fits whole, and cuts a long one at a word with an ellipsis, never inside a word", async () => {
    const { titleFrom } = await import("../ContractEditor");
    expect(titleFrom("Checkout shows the discounted total on every page")).toBe("Checkout shows the discounted total on every page");
    const long = titleFrom("Checkout shows the discounted total on every page, including the mobile checkout");
    expect(long).toBe("Checkout shows the discounted total on every page…");
    expect(long.length).toBeLessThanOrEqual(61);
    expect(titleFrom("First line\nsecond line")).toBe("First line");
  });
});

describe("switching projects", () => {
  const multiProjects = [
    { id: "p1", name: "shop", root: "/x/shop", test_command: "pnpm test", base_branch: "main" },
    { id: "p2", name: "ledger", root: "/x/ledger", test_command: "cargo test", base_branch: "main" },
    { id: "p3", name: "docs", root: "/x/docs", test_command: null, base_branch: "main" },
  ];

  const withMultiProjects = async (fn: () => Promise<void>) => {
    const store = (await import("../../data/store")) as unknown as {
      state: { projects: typeof multiProjects };
      setState: (key: "projects", value: typeof multiProjects) => void;
    };
    const prev = store.state.projects.map((p) => ({ ...p }));
    store.setState("projects", multiProjects);
    try {
      await fn();
    } finally {
      cleanup();
      nativeChoice.next = null;
      store.setState("projects", prev);
    }
  };

  it("syncs pristine C1, prunes cross-project depends_on, closes holdout drafts, and notifies when dependencies are cleared", async () => {
    const { toast } = await import("../../data/store");
    await withMultiProjects(async () => {
      vi.mocked(toast).mockClear();
      const { container } = render(() => <ContractEditor projectId="p1" />);
      const cmdInput = () => container.querySelector<HTMLInputElement>(".criterion-cmd-row");
      await waitFor(() => expect(cmdInput()?.value).toBe("pnpm test"));

      // Select a dependency belonging to p1 and open holdout drafts.
      const depBtn = screen.getByRole("button", { name: /G-0009/ });
      fireEvent.click(depBtn);
      expect(depBtn.getAttribute("aria-pressed")).toBe("true");
      const holdoutBtn = screen.getByRole("button", { name: /Generate synthetic holdout drafts/ });
      fireEvent.click(holdoutBtn);
      await waitFor(() => expect(holdoutBtn.getAttribute("aria-expanded")).toBe("true"));

      // Switch p1 -> p2: pristine C1 updates to cargo test, depends_on is pruned, holdout closes, info toast fires.
      nativeChoice.next = "p2";
      const projectSelect = container.querySelector<HTMLButtonElement>(".editor-block .select")!;
      fireEvent.click(projectSelect);
      await waitFor(() => expect(cmdInput()?.value).toBe("cargo test"));
      expect(holdoutBtn.getAttribute("aria-expanded")).toBe("false");
      expect(vi.mocked(toast)).toHaveBeenCalledWith("info", expect.stringContaining("Cleared 1 dependency"));
      await waitFor(() => {
        const latest = validated.at(-1) as { depends_on?: string[]; criteria: Array<{ id: string; kind: { command?: string } }> };
        expect(latest?.depends_on).toEqual([]);
        expect(latest?.criteria[0]?.kind.command).toBe("cargo test");
      });

      // Switch p2 -> p3 (no test_command): pristine C1 is removed, no extra toast since depends_on was already empty.
      vi.mocked(toast).mockClear();
      nativeChoice.next = "p3";
      fireEvent.click(projectSelect);
      await waitFor(() => expect(container.querySelectorAll(".criterion-edit")).toHaveLength(0));
      expect(vi.mocked(toast)).not.toHaveBeenCalled();

      // Switch p3 -> p2 (criteria empty, p2 defines test_command): fresh C1 is seeded.
      nativeChoice.next = "p2";
      fireEvent.click(projectSelect);
      await waitFor(() => expect(cmdInput()?.value).toBe("cargo test"));
    });
  });

  it("preserves a user-customized C1 while still pruning cross-project depends_on", async () => {
    await withMultiProjects(async () => {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      const cmdInput = () => container.querySelector<HTMLInputElement>(".criterion-cmd-row")!;
      await waitFor(() => expect(cmdInput()?.value).toBe("pnpm test"));

      fireEvent.input(cmdInput(), { target: { value: "pnpm test -- checkout" } });
      fireEvent.click(screen.getByRole("button", { name: /G-0009/ }));

      nativeChoice.next = "p2";
      fireEvent.click(container.querySelector<HTMLButtonElement>(".editor-block .select")!);
      await waitFor(() => expect(container.querySelector(".contract-mast-project")?.textContent).toBe("ledger"));
      expect(cmdInput().value).toBe("pnpm test -- checkout");
      await waitFor(() => {
        const latest = validated.at(-1) as { depends_on?: string[]; criteria: Array<{ kind: { command?: string } }> };
        expect(latest?.depends_on).toEqual([]);
        expect(latest?.criteria[0]?.kind.command).toBe("pnpm test -- checkout");
      });
    });
  });

  it("preserves C1 when only its timeout was customized before switching to a project without a test command", async () => {
    await withMultiProjects(async () => {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      const timeoutInput = () => container.querySelector<HTMLInputElement>(".criterion-edit .timeout input")!;
      await waitFor(() => expect(timeoutInput()?.value).toBe("600"));

      fireEvent.input(timeoutInput(), { target: { value: "1200" } });
      nativeChoice.next = "p3";
      fireEvent.click(container.querySelector<HTMLButtonElement>(".editor-block .select")!);
      await waitFor(() => expect(container.querySelector(".contract-mast-project")?.textContent).toBe("docs"));
      expect(container.querySelectorAll(".criterion-edit")).toHaveLength(1);
      expect(timeoutInput().value).toBe("1200");
    });
  });
});

describe("Clause 4 disclosure", () => {
  it("opens Clause 4 by default when amending and keeps it collapsed for a new contract", async () => {
    const newView = render(() => <ContractEditor projectId="p1" />);
    const newFold = newView.container.querySelector<HTMLDetailsElement>("details.clause-fold")!;
    expect(newFold.open).toBe(false);
    cleanup();

    const amendView = render(() => <ContractEditor amendId="G-0001" />);
    await waitFor(() => expect(amendView.container.querySelector("details.clause-fold")).toBeTruthy());
    const amendFold = amendView.container.querySelector<HTMLDetailsElement>("details.clause-fold")!;
    expect(amendFold.open).toBe(true);
  });
});

describe("validation feedback on submit", () => {
  it("keeps the primary button enabled, hides errors until submit, then reveals errors and focuses the first invalid field", async () => {
    const { invoked } = await import("../../test/setup");
    draft.validate = (c) => (c.intent.trim() ? [] : [{ level: "error", field: "intent", message: "The intent cannot be empty" }]);
    const before = invoked.filter((x) => x.cmd === "create_goal").length;
    try {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      const submitBtn = screen.getByRole("button", { name: /Approve and start/ }) as HTMLButtonElement;
      const intent = container.querySelector<HTMLTextAreaElement>(".field-intent textarea")!;
      const titleInput = container.querySelector<HTMLInputElement>(".editor-block input")!;

      // Fresh untouched form: button is enabled, no initial red error text.
      expect(submitBtn.disabled).toBe(false);
      expect(container.querySelector(".editor-foot .reason")?.textContent).toBe("");
      expect(container.querySelector(".field-intent .field-error")).toBeNull();

      // Move focus away, then click submit immediately (no 300ms wait).
      titleInput.focus();
      expect(document.activeElement).toBe(titleInput);
      fireEvent.click(submitBtn);

      await waitFor(() => {
        expect(container.querySelector(".editor-foot .reason")?.textContent).toBe("The intent cannot be empty");
        expect(container.querySelector(".field-intent .field-error")?.textContent).toBe("The intent cannot be empty");
      });
      expect(document.activeElement).toBe(intent);
      expect(invoked.filter((x) => x.cmd === "create_goal").length).toBe(before);

      // Mod+Enter also reveals validation and focuses the invalid field without creating a goal.
      titleInput.focus();
      fireEvent.keyDown(window, { key: "Enter", metaKey: true });
      await waitFor(() => expect(document.activeElement).toBe(intent));
      expect(invoked.filter((x) => x.cmd === "create_goal").length).toBe(before);
    } finally {
      draft.validate = null;
    }
  });

  it("shows no error styling on an untouched form after mount validation settles", async () => {
    draft.validate = (c) => (String(c.intent ?? "").trim() ? [] : [{ level: "error", field: "intent", message: "The intent cannot be empty" }]);
    try {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      await new Promise((r) => setTimeout(r, 0));
      const submitBtn = screen.getByRole("button", { name: /Approve and start/ }) as HTMLButtonElement;
      expect(submitBtn.disabled).toBe(false);
      expect(container.querySelector(".editor-foot .reason")?.textContent).toBe("");
      expect(container.querySelector(".field-intent .field-error")).toBeNull();
    } finally {
      draft.validate = null;
    }
  });

  it("surfaces a retryable error and stops ratification when validateContract rejects, while keeping draft save available", async () => {
    const { invoked } = await import("../../test/setup");
    let rejectVal = true;
    draft.validate = () => (rejectVal ? Promise.reject("validator offline") : []);
    const start = invoked.length;
    try {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      const intent = container.querySelector<HTMLTextAreaElement>(".field-intent textarea")!;
      fireEvent.input(intent, { target: { value: "Fix checkout total" } });

      // Click ratification while validator rejects: blocked, error shown, no writes.
      fireEvent.click(screen.getByRole("button", { name: /Approve and start/ }));
      await waitFor(() => expect(container.querySelector(".editor-foot .reason")?.textContent).toContain("validator offline"));
      expect(invoked.slice(start).filter((x) => ["create_goal", "amend_contract", "update_draft", "ratify"].includes(x.cmd))).toEqual([]);

      // Keyboard submit while validator still rejects: still blocked, not cached as clean.
      fireEvent.keyDown(window, { key: "Enter", metaKey: true });
      await new Promise((r) => setTimeout(r, 0));
      expect(invoked.slice(start).filter((x) => ["create_goal", "amend_contract", "update_draft", "ratify"].includes(x.cmd))).toEqual([]);

      // Normal draft save remains available even when validator rejects.
      fireEvent.click(screen.getByRole("button", { name: /Save as draft/ }));
      await waitFor(() => expect(invoked.slice(start).some((x) => x.cmd === "create_goal" && (x.args as { ratify: boolean }).ratify === false)).toBe(true));
      await waitFor(() => expect((screen.getByRole("button", { name: /Approve and start/ }) as HTMLButtonElement).disabled).toBe(false));

      // Once validator recovers, retrying ratification succeeds.
      rejectVal = false;
      fireEvent.click(screen.getByRole("button", { name: /Approve and start/ }));
      await waitFor(() => expect(invoked.slice(start).some((x) => x.cmd === "create_goal" && (x.args as { ratify: boolean }).ratify === true)).toBe(true));
    } finally {
      draft.validate = null;
      invoked.splice(start);
    }
  });

  it("aborts submission without writing unvalidated values when the form or project changes during a deferred validation", async () => {
    const { invoked } = await import("../../test/setup");
    const store = (await import("../../data/store")) as unknown as {
      state: { projects: Array<{ id: string; name: string; root: string; test_command: string | null; base_branch: string }> };
      setState: (key: "projects", value: Array<{ id: string; name: string; root: string; test_command: string | null; base_branch: string }>) => void;
    };
    const prevProjects = store.state.projects.map((p) => ({ ...p }));
    store.setState("projects", [
      { id: "p1", name: "shop", root: "/x/shop", test_command: "pnpm test", base_branch: "main" },
      { id: "p2", name: "ledger", root: "/x/ledger", test_command: "cargo test", base_branch: "main" },
    ]);
    const pending: Array<(res: Array<{ level: "error" | "warning"; field: string; message: string }>) => void> = [];
    draft.validate = () => new Promise((r) => pending.push(r));
    const start = invoked.length;
    const writes = () => invoked.slice(start).filter((x) => ["create_goal", "amend_contract", "update_draft", "ratify"].includes(x.cmd));
    try {
      // 1. Create path (click): edit soft cap while validation is pending.
      const v1 = render(() => <ContractEditor projectId="p1" />);
      const intent1 = v1.container.querySelector<HTMLTextAreaElement>(".field-intent textarea")!;
      const softCap1 = v1.container.querySelectorAll<HTMLInputElement>(".editor-grid2 input")[0];
      fireEvent.input(intent1, { target: { value: "Fix checkout" } });
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));

      fireEvent.click(screen.getByRole("button", { name: /Approve and start/ }));
      await waitFor(() => expect(pending.length).toBeGreaterThan(0));
      fireEvent.input(softCap1, { target: { value: "0" } });
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));
      expect(writes()).toEqual([]);

      // 2. Create path (keyboard Mod+Enter): switch project while validation is pending.
      fireEvent.input(softCap1, { target: { value: "5" } });
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));
      fireEvent.keyDown(window, { key: "Enter", metaKey: true });
      await waitFor(() => expect(pending.length).toBeGreaterThan(0));
      nativeChoice.next = "p2";
      fireEvent.click(v1.container.querySelector<HTMLButtonElement>(".editor-block .select")!);
      await waitFor(() => expect(v1.container.querySelector(".contract-mast-project")?.textContent).toBe("ledger"));
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));
      expect(writes()).toEqual([]);
      cleanup();

      // 3. Amend path (keyboard Mod+Enter): edit intent while validation is pending.
      const v2 = render(() => <ContractEditor amendId="G-0001" />);
      const intent2 = await waitFor(() => {
        const el = v2.container.querySelector<HTMLTextAreaElement>(".field-intent textarea");
        expect(el).toBeTruthy();
        return el!;
      });
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));
      fireEvent.input(intent2, { target: { value: "Amended intent" } });
      fireEvent.keyDown(window, { key: "Enter", metaKey: true });
      await waitFor(() => expect(pending.length).toBeGreaterThan(0));
      fireEvent.input(intent2, { target: { value: "" } });
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));
      expect(writes()).toEqual([]);
      cleanup();

      // 4. Draft path (click): edit intent while validation is pending.
      const v3 = render(() => <ContractEditor draftId="G-0008" />);
      const intent3 = await waitFor(() => {
        const el = v3.container.querySelector<HTMLTextAreaElement>(".field-intent textarea");
        expect(el).toBeTruthy();
        return el!;
      });
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));
      fireEvent.input(intent3, { target: { value: "Draft intent" } });
      fireEvent.click(screen.getByRole("button", { name: /Approve and start/ }));
      await waitFor(() => expect(pending.length).toBeGreaterThan(0));
      fireEvent.input(intent3, { target: { value: "" } });
      pending.splice(0).forEach((r) => r([]));
      await new Promise((r) => setTimeout(r, 0));
      expect(writes()).toEqual([]);
    } finally {
      cleanup();
      draft.validate = null;
      nativeChoice.next = null;
      store.setState("projects", prevProjects);
      invoked.splice(start);
    }
  });

  it("targets the specific invalid field within its section for empty look steps, zero exec timeout, hard cap, and scope.readonly", async () => {
    try {
      // Empty look step (2nd step) within criterion C4.
      draft.criteria = [{ ...look, kind: { ...look.kind, steps: ["click #buy", ""] } }];
      draft.validate = () => [{ level: "error", field: "criteria.C4.steps.2", message: "step cannot be empty" }];
      render(() => <ContractEditor amendId="G-0001" />);
      const step2 = await waitFor(() => screen.getByLabelText("C4 step 2"));
      fireEvent.click(screen.getByRole("button", { name: /Approve the change/ }));
      await waitFor(() => expect(document.activeElement).toBe(step2));
      cleanup();

      // Exec criterion with timeout_secs 0 (ignoring look criterion with timeout 0).
      draft.criteria = [
        { ...look, kind: { ...look.kind, timeout_secs: 0 } },
        { id: "C2", title: "Tests", kind: { type: "exec", command: "pnpm test", timeout_secs: 0 } },
      ];
      draft.validate = () => [{ level: "error", field: "criteria.C2.timeout_secs", message: "Criterion C2 needs a timeout above 0" }];
      const v2 = render(() => <ContractEditor amendId="G-0001" />);
      const c2Timeout = await waitFor(() => {
        const el = v2.container.querySelectorAll<HTMLInputElement>(".criterion-edit .timeout input")[1];
        expect(el).toBeTruthy();
        return el!;
      });
      fireEvent.click(screen.getByRole("button", { name: /Approve the change/ }));
      await waitFor(() => expect(document.activeElement).toBe(c2Timeout));
      cleanup();

      // Hard cap <= 0 targets the second budget input, and scope.readonly targets the third scope textarea.
      draft.criteria = null;
      draft.validate = () => [{ level: "error", field: "budget.hard_usd", message: "The budget must be above 0" }];
      const v3 = render(() => <ContractEditor projectId="p1" />);
      const hardCap = v3.container.querySelectorAll<HTMLInputElement>(".editor-grid2 input")[1];
      fireEvent.input(hardCap, { target: { value: "0" } });
      fireEvent.click(screen.getByRole("button", { name: /Approve and start/ }));
      await waitFor(() => expect(document.activeElement).toBe(hardCap));

      draft.validate = () => [{ level: "error", field: "scope.readonly.1", message: "Invalid path pattern" }];
      const readonlyBox = v3.container.querySelectorAll<HTMLTextAreaElement>(".editor-grid3 textarea")[2];
      fireEvent.input(readonlyBox, { target: { value: "[" } });
      fireEvent.click(screen.getByRole("button", { name: /Approve and start/ }));
      await waitFor(() => expect(document.activeElement).toBe(readonlyBox));
    } finally {
      cleanup();
      draft.criteria = null;
      draft.validate = null;
    }
  });

  it("publishes submit validation errors immediately when a field is edited and restored while validation is pending", async () => {
    const { invoked } = await import("../../test/setup");
    const pending: Array<{ resolve: (res: Array<{ level: "error" | "warning"; field: string; message: string }>) => void; reject: (err: unknown) => void }> = [];
    draft.validate = () => new Promise((resolve, reject) => pending.push({ resolve, reject }));
    const before = invoked.filter((x) => x.cmd === "create_goal").length;
    try {
      const { container } = render(() => <ContractEditor projectId="p1" />);
      const submitBtn = screen.getByRole("button", { name: /Approve and start/ });
      const intent = container.querySelector<HTMLTextAreaElement>(".field-intent textarea")!;
      const doneWhen = container.querySelectorAll<HTMLTextAreaElement>(".editor-block textarea")[1];

      // Start submit validation while mount validation is still pending (valKey is null).
      fireEvent.click(submitBtn);
      await waitFor(() => expect(pending.length).toBeGreaterThanOrEqual(2));
      const submitReq = pending.at(-1)!;

      // Edit done_when and restore its original value while submit validation is pending.
      fireEvent.input(doneWhen, { target: { value: "temporary" } });
      fireEvent.input(doneWhen, { target: { value: "" } });

      // Resolve only the submit validation request with an error.
      submitReq.resolve([{ level: "error", field: "intent", message: "The intent cannot be empty" }]);
      await waitFor(() => {
        expect(container.querySelector(".editor-foot .reason")?.textContent).toBe("The intent cannot be empty");
        expect(container.querySelector(".field-intent .field-error")?.textContent).toBe("The intent cannot be empty");
      });
      expect(document.activeElement).toBe(intent);
      expect(invoked.filter((x) => x.cmd === "create_goal").length).toBe(before);

      // Same edit-and-restore race when submit validation rejects: retryable error surfaces immediately.
      fireEvent.input(intent, { target: { value: "Fix checkout" } });
      fireEvent.click(submitBtn);
      const rejectReq = await waitFor(() => {
        const last = pending.at(-1);
        expect(last).not.toBe(submitReq);
        return last!;
      });
      fireEvent.input(doneWhen, { target: { value: "temporary" } });
      fireEvent.input(doneWhen, { target: { value: "" } });
      rejectReq.reject("validator offline");
      await waitFor(() => expect(container.querySelector(".editor-foot .reason")?.textContent).toContain("validator offline"));
      expect(invoked.filter((x) => x.cmd === "create_goal").length).toBe(before);
    } finally {
      draft.validate = null;
    }
  });
});
