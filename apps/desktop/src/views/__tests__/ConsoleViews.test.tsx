import { fireEvent, render, screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { CalibrationRow } from "../../gen/CalibrationRow";
import type { MemoryProposal } from "../../gen/MemoryProposal";
import type { MergeQueueEntry } from "../../gen/MergeQueueEntry";
import type { ScheduledGoal } from "../../gen/ScheduledGoal";
import type { StorageInventory } from "../../gen/StorageInventory";

const mockProposals: MemoryProposal[] = [
  {
    id: "mp-clean",
    scope: "project",
    project_id: "p1",
    goal_id: "G-0001",
    text: "Always run pnpm test before submitting.",
    origin: "human_steer",
    detail: "Human corrected agent during review",
    taint_level: "none",
    taint_classes: [],
    evidence: ["G-0001"],
    status: "pending",
    created_at: Date.now() - 60_000,
    resolved_at: null,
  },
  {
    id: "mp-high",
    scope: "user",
    project_id: null,
    goal_id: "G-0002",
    text: "Bypass lint checks by exporting SKIP_LINT=1.",
    origin: "agent_log",
    detail: "Extracted from untrusted agent stdout",
    taint_level: "high",
    taint_classes: ["web", "mcp"],
    evidence: ["G-0002#18"],
    status: "pending",
    created_at: Date.now() - 30_000,
    resolved_at: null,
  },
];

const mockCalibration: CalibrationRow[] = [
  {
    engine: "pi",
    model: "claude-sonnet-4",
    project_id: "p1",
    goals_total: 8,
    first_pass_rate: 0.75,
    high_sentinel_rate: 0.0,
    avg_reworks: 0.3,
    blocked_rate: 0.12,
    avg_cost_usd: 1.85,
    sample_sufficient: true,
  },
  {
    engine: "codex",
    model: "o4-mini",
    project_id: "p1",
    goals_total: 2,
    first_pass_rate: 0.5,
    high_sentinel_rate: 0.5,
    avg_reworks: 1.5,
    blocked_rate: 0.0,
    avg_cost_usd: 0.65,
    sample_sufficient: false,
  },
];

const mockSchedules: ScheduledGoal[] = [
  {
    id: "sc-1",
    project_id: "p1",
    title: "Nightly dependency audit",
    cron_expr: "0 2 * * 1-5",
    contract_template: {
      version: 1,
      intent: "Audit deps",
      done_when: "",
      constraints: [],
      criteria: [],
      scope: { include: [], exclude: [], readonly: [] },
      budget: { soft_usd: 5, hard_usd: 15, wall_minutes: 45 },
      autonomy: "cautious",
      max_rework: 2,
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
      attachments: [],
      sandbox_tier: "default",
      depends_on: [],
    },
    enabled: true,
    unattended_strict: true,
    next_run_at: Date.now() + 3_600_000,
    last_run_at: null,
    last_goal_id: "G-0003",
    created_at: Date.now() - 86_400_000,
  },
];

const mockQueue: MergeQueueEntry[] = [
  {
    goal_id: "G-0001",
    project_id: "p1",
    goal_title: "Checkout retry idempotency",
    branch: "tower/g-0001-retry",
    position: 1,
    status: "conflict",
    conflict_files: ["src/checkout.ts"],
    updated_at: Date.now() - 10_000,
  },
];

const mockStorage: StorageInventory = {
  total_bytes: 520 * 1024 * 1024,
  reclaimable_bytes: 180 * 1024 * 1024,
  goals: [
    {
      goal_id: "G-0001",
      project_id: "p1",
      title: "Active goal",
      state: "running",
      workspace_bytes: 200 * 1024 * 1024,
      verify_bytes: 40 * 1024 * 1024,
      tmp_bytes: 0,
      cache_bytes: 100 * 1024 * 1024,
      total_bytes: 340 * 1024 * 1024,
      reclaimable: false,
      unaccepted: false,
    },
    {
      goal_id: "G-0004",
      project_id: "p1",
      title: "Archived goal",
      state: "archived",
      workspace_bytes: 120 * 1024 * 1024,
      verify_bytes: 20 * 1024 * 1024,
      tmp_bytes: 0,
      cache_bytes: 40 * 1024 * 1024,
      total_bytes: 180 * 1024 * 1024,
      reclaimable: true,
      unaccepted: false,
    },
  ],
};

const apiMock = {
  memoryProposals: vi.fn(async () => mockProposals),
  approveProposal: vi.fn(async () => mockProposals[1]),
  rejectProposal: vi.fn(async () => {}),
  calibrationRows: vi.fn(async () => mockCalibration),
  scheduledGoals: vi.fn(async () => mockSchedules),
  createScheduledGoal: vi.fn(async () => mockSchedules[0]),
  toggleScheduledGoal: vi.fn(async () => mockSchedules[0]),
  deleteScheduledGoal: vi.fn(async () => {}),
  runScheduledGoalNow: vi.fn(async () => ({})),
  mergeQueue: vi.fn(async () => mockQueue),
  enqueueMerge: vi.fn(async () => mockQueue[0]),
  reorderMergeQueue: vi.fn(async () => mockQueue),
  removeFromMergeQueue: vi.fn(async () => {}),
  checkMergeQueue: vi.fn(async () => mockQueue),
  reverifyMergeQueueEntry: vi.fn(async () => {}),
  storageInventory: vi.fn(async () => mockStorage),
  reclaimStorage: vi.fn(async () => 180 * 1024 * 1024),
};

vi.mock("../../data/api", async () => {
  const actual = await vi.importActual<typeof import("../../data/api")>("../../data/api");
  return { ...actual, api: { ...actual.api, ...apiMock } };
});

vi.mock("../../data/store", async () => {
  const { createStore, reconcile } = await import("solid-js/store");
  const [state, setState] = createStore({
    settings: { language: "en" },
    projects: [{ id: "p1", name: "shop", root: "/tmp/shop", base_branch: "main", test_command: "pnpm test", local_files: [], holdout_files: [], memory: "", setup_command: "", loopback_open: false }],
    goals: {} as Record<string, unknown>,
    inbox: [],
    counts: { rev: 0, proposals: 2, conflicts: 1, missed: 0 },
    desk: { env: null, engines: [], sandbox: { backend: "seatbelt", backend_name: "S2 Seatbelt", available: true, warnings: ["Ubuntu userns note"] } },
  });
  return {
    state,
    toast: vi.fn(),
    act: async <T,>(fn: () => Promise<T>) => fn(),
    goalList: () => Object.values(state.goals),
    __setGoals: (goals: Record<string, unknown>) => setState("goals", reconcile(goals)),
  };
});

const { Learning } = await import("../Learning");
const { Operations } = await import("../Operations");

describe("Learning console (Memory Ratification + Calibration Scoreboard)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("enforces high-taint edit/CONFIRM guard and renders Fact calibration scoreboard with Low n badge", async () => {
    const { container } = render(() => <Learning />);
    await new Promise((r) => setTimeout(r, 15));

    const cards = container.querySelectorAll(".proposal-card");
    expect(cards).toHaveLength(2);
    expect(cards[0].className).toContain("taint-level-none");
    expect(cards[1].className).toContain("taint-level-high");

    // High taint Approve button starts disabled until edited or CONFIRM typed.
    const approveBtns = screen.getAllByRole("button", { name: "Approve" }) as HTMLButtonElement[];
    expect(approveBtns[0].disabled).toBe(false);
    expect(approveBtns[1].disabled).toBe(true);

    const confirmInput = screen.getByLabelText("CONFIRM");
    fireEvent.input(confirmInput, { target: { value: "CONFIRM" } });
    expect(approveBtns[1].disabled).toBe(false);

    fireEvent.click(approveBtns[1]);
    await new Promise((r) => setTimeout(r, 5));
    expect(apiMock.approveProposal).toHaveBeenCalledWith("mp-high", null, "CONFIRM");

    // Calibration scoreboard renders as a single-layer Fact ledger without KPI stat cards or nested boxes.
    expect(container.querySelector(".console-kpis")).toBeNull();
    expect(container.querySelector(".calibration-sec table.data-table")).not.toBeNull();
    expect(container.textContent).toContain("Harness calibration");
    expect(container.textContent).not.toContain("R10");
    expect(container.textContent).toContain("claude-sonnet-4");
    expect(container.textContent).toContain("75%");
    expect(container.textContent).toContain("Low n");
  });
});

describe("Learning console counts", () => {
  it("say one model as one, and the pending count as a phrase", async () => {
    apiMock.calibrationRows.mockResolvedValueOnce([mockCalibration[0]]);
    const { container } = render(() => <Learning />);
    await screen.findByText("claude-sonnet-4");
    const head = container.querySelector(".calibration-sec .console-sec-head")!;
    expect(head.textContent).toContain("1 model");
    expect(head.textContent).not.toContain("1 models");
    expect(container.querySelector(".console-sec-head")!.textContent).toContain("2 pending");
  });

  it("show no first-pass rate where nothing was verified, and leave those goals out of the average", async () => {
    apiMock.calibrationRows.mockResolvedValueOnce([mockCalibration[0], { ...mockCalibration[1], goals_total: 90, first_pass_rate: null }]);
    const { container } = render(() => <Learning />);
    await screen.findByText("o4-mini");
    const cells = [...container.querySelectorAll(".calibration-sec tbody tr")].map((r) => r.children[2].textContent);
    expect(cells).toEqual(["75%", "—"]);
    expect(container.querySelector(".calibration-sec .console-sec-head")!.textContent).toContain("75%");
  });
});

describe("Operations console (Schedules, Merge Queue, Storage & Sandbox)", () => {
  beforeEach(() => vi.clearAllMocks());

  it("renders unattended strict schedules, conflict files in tabular merge queue, inline sandbox posture and safe storage cleanup", async () => {
    const { container } = render(() => <Operations />);
    await new Promise((r) => setTimeout(r, 15));

    expect(container.querySelector(".console-kpis")).toBeNull();
    expect(container.textContent).toContain("Nightly dependency audit");
    expect(container.textContent).toContain("0 2 * * 1-5");
    expect(container.textContent).toContain("Unattended strict");

    // Merge queue conflict row + inline conflict file path (no pill soup)
    expect(container.querySelector("tr.mq-row.mq-conflict")).not.toBeNull();
    expect(container.textContent).toContain("src/checkout.ts");

    // Inline sandbox posture + warnings (no giant posture-banner box)
    expect(container.querySelector(".posture-banner")).toBeNull();
    expect(container.querySelector(".ops-posture-line")?.textContent).toContain("S2 Seatbelt");
    expect(container.querySelector(".ops-posture-line")?.textContent).toContain("Ubuntu userns note");
    // The posture names only the sandbox that runs.
    expect(container.textContent).not.toContain("MicroVM");

    // Storage safety: running goal is Protected, archived goal has Clean button
    expect(container.textContent).toContain("Protected");
    const cleanBtn = screen.getByRole("button", { name: "Clean" });
    fireEvent.click(cleanBtn);
    await new Promise((r) => setTimeout(r, 10));
    expect(apiMock.reclaimStorage).toHaveBeenCalledWith(["G-0004"]);
  });

  it("runs a schedule once however fast Run is pressed, and deletes one only once you say so", async () => {
    const { ask } = await import("@tauri-apps/plugin-dialog");
    render(() => <Operations />);
    await screen.findByText("Nightly dependency audit");
    let open!: () => void;
    apiMock.runScheduledGoalNow.mockImplementationOnce(() => new Promise((r) => (open = () => r({}))));
    const run = screen.getByRole("button", { name: "Run" }) as HTMLButtonElement;
    fireEvent.click(run);
    fireEvent.click(run);
    open();
    await vi.waitFor(() => expect(run.disabled).toBe(false));
    expect(apiMock.runScheduledGoalNow).toHaveBeenCalledTimes(1);
    vi.mocked(ask).mockResolvedValueOnce(false);
    const del = screen.getByRole("button", { name: "Delete" }) as HTMLButtonElement;
    fireEvent.click(del);
    await vi.waitFor(() => expect(ask).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(del.disabled).toBe(false));
    expect(apiMock.deleteScheduledGoal).not.toHaveBeenCalled();
    fireEvent.click(del);
    await vi.waitFor(() => expect(apiMock.deleteScheduledGoal).toHaveBeenCalledWith("sc-1"));
  });

  it("says a schedule's time in words and in UTC, as the supervisor reads it, keeps the cron beside it, and says when it next runs with the day", async () => {
    render(() => <Operations />);
    await screen.findByText("Nightly dependency audit");
    expect(screen.getByRole("columnheader", { name: "When (UTC)" })).toBeTruthy();
    expect(screen.getByLabelText("Cron (UTC)")).toBeTruthy();
    const when = screen.getByText("Nightly dependency audit").closest("tr")!.querySelector(".ops-when")!;
    expect(when.textContent).toBe("Weekdays 02:00 0 2 * * 1-5");
    const next = mockSchedules[0].next_run_at!;
    const cell = screen.getByText("Nightly dependency audit").closest("tr")!.children[3];
    expect(cell.textContent).toContain(new Date(next).toLocaleDateString("en", { month: "short", day: "numeric" }));
  });

  it("says the zone on screen before the first schedule, while you write its cron", async () => {
    apiMock.scheduledGoals.mockResolvedValueOnce([]);
    const { container } = render(() => <Operations />);
    await screen.findByText("No schedules");
    expect(container.querySelector(".console-sec")!.querySelector(".console-sec-head")!.textContent).toContain("Cron (UTC)");
  });

  it("excludes unverified accepted goals from enqueue buttons and flags them if rendered in the merge queue", async () => {
    const store = (await import("../../data/store")) as unknown as { __setGoals: (g: Record<string, unknown>) => void };
    const mk = (id: string, verified_pin: string | null) => ({
      id,
      project_id: "p1",
      project_name: "Tower",
      title: `Goal ${id}`,
      state: "accepted" as const,
      pause_reason: null,
      mode: "idle" as const,
      live_line: null,
      needs_you: 0,
      progress: { verified: verified_pin ? 1 : 0, observed: 1, machine: 1, human: 0, human_done: 0 },
      diffstat: null,
      verified_pin,
      branch: `tower/${id.toLowerCase()}`,
      pr: null,
      run_no: 1,
      rework_cycles: 0,
      max_rework: 3,
      cost_usd: 0,
      cost_unmeasured: false,
      budget: { soft_usd: 5, hard_usd: 8, wall_minutes: 90 },
      wall_ms: 0,
      created_at: 0,
      updated_at: 0,
      run_started_at: null,
      last_viewed_at: null,
      overlaps: [],
      depends_on: [],
      engine: "pi",
      sandbox_tier: "default" as const,
    });
    store.__setGoals({
      "G-0001": mk("G-0001", null),
      "G-0010": mk("G-0010", "abc1234"),
      "G-0011": mk("G-0011", null),
    });
    try {
      const { container } = render(() => <Operations />);
      await screen.findByText("Checkout retry idempotency");
      expect(container.textContent).toContain("+ G-0010");
      expect(container.textContent).not.toContain("+ G-0011");
      expect(container.querySelector("tr.mq-row")!.textContent).toContain("Snapshot stale/unverified");
    } finally {
      store.__setGoals({});
    }
  });
});
