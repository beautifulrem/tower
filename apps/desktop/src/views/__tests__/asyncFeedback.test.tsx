import { cleanup, fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import { invoke } from "@tauri-apps/api/core";
import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const baseSettings = vi.hoisted(() => ({
  pi_path: "",
  default_model: "",
  default_thinking: "",
  max_concurrent: 3,
  load_user_extensions: false,
  extra_extensions: [] as string[],
  user_memory: "",
  editor: "",
  language: "en",
  quiet_until: null,
  muted_goals: [] as string[],
  engine: "pi",
  claude_acp_command: "",
  remote_enabled: true,
  remote_port: 7317,
  remote_token: "",
  remote_local_network: false,
  push_url: "",
  quiet_hours: null,
  push_ready: false,
  default_escalation_model: "",
  default_escalation_after_reworks: 2,
  default_sandbox_tier: "default",
  flaky_rerun: false,
}));

const toastMock = vi.hoisted(() => vi.fn());
let resetSettingsState: () => void = () => {};

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const { invoke: tauriInvoke } = await import("@tauri-apps/api/core");
  const [state, setState] = createStore({
    settings: structuredClone(baseSettings),
    desk: { env: null, sandbox: null, engines: [], phone: null, push: null },
    projects: [],
    goals: {},
    inbox: [],
    snoozed: [],
    now: 0,
  });
  resetSettingsState = () => setState("settings", structuredClone(baseSettings));
  const act = async <T,>(fn: () => Promise<T>) => {
    try {
      return await fn();
    } catch (e) {
      toastMock("error", String(e));
      return undefined;
    }
  };
  return {
    state,
    toast: toastMock,
    act,
    saveSettings: async (patch: Partial<typeof baseSettings> | (() => Partial<typeof baseSettings>)) => {
      const next = { ...state.settings, ...(typeof patch === "function" ? patch() : patch) };
      const res = await act(() => tauriInvoke<[number, typeof baseSettings]>("save_settings", { settings: next }));
      if (!res) return;
      setState("settings", res[1]);
      return res[1];
    },
    pendingSettings: () => Promise.resolve(),
    resetRemoteToken: async () => undefined,
    goalList: () => [],
    onTrace: () => () => {},
    setGoalMuted: () => {},
    quietNow: () => false,
    quietUntil: () => null,
  };
});

vi.stubGlobal(
  "IntersectionObserver",
  class {
    observe() {}
    disconnect() {}
  },
);

const { useLatestLoad, useSingleFlight, useStatusStamp } = await import("../../lib/async");
const { Settings } = await import("../Settings");
const { HoldoutDrafts } = await import("../goal/HoldoutDrafts");
const { SteerBox } = await import("../goal/SteerBox");

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

async function flushMicrotasks(turns = 6) {
  for (let i = 0; i < turns; i++) await Promise.resolve();
}

beforeEach(() => {
  toastMock.mockClear();
  resetSettingsState();
  vi.mocked(invoke).mockReset();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("shared async primitives", () => {
  it("useSingleFlight ignores overlapping calls while busy and recovers after settlement", async () => {
    const first = deferred<string>();
    const second = deferred<string>();
    const fn = vi.fn<() => Promise<string>>().mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);

    let dispose!: () => void;
    const action = createRoot((d) => {
      dispose = d;
      return useSingleFlight(fn);
    });

    expect(action.busy()).toBe(false);
    const p1 = action.run();
    expect(action.busy()).toBe(true);
    const ignored = await action.run();
    expect(ignored).toBeUndefined();
    expect(fn).toHaveBeenCalledTimes(1);

    first.resolve("ok");
    await expect(p1).resolves.toBe("ok");
    expect(action.busy()).toBe(false);

    const p2 = action.run();
    expect(action.busy()).toBe(true);
    dispose();
    second.resolve("after-dispose");
    await expect(p2).resolves.toBe("after-dispose");
    await action.run();
    expect(fn).toHaveBeenCalledTimes(2);
  });

  it("useLatestLoad drops stale overlapping responses and ignores post-unmount completions", async () => {
    const req1 = deferred<string>();
    const req2 = deferred<string>();
    const req3 = deferred<string>();
    const fetcher = vi
      .fn<() => Promise<string>>()
      .mockReturnValueOnce(req1.promise)
      .mockReturnValueOnce(req2.promise)
      .mockReturnValueOnce(req3.promise);
    const onSuccess = vi.fn();
    const onError = vi.fn();

    let dispose!: () => void;
    const loader = createRoot((d) => {
      dispose = d;
      return useLatestLoad(fetcher, { onSuccess, onError });
    });

    const p1 = loader.load();
    const p2 = loader.load();
    expect(loader.loading()).toBe(true);

    // Latest request settles first; stale request resolves later and must be ignored.
    req2.resolve("fresh");
    await p2;
    expect(loader.loading()).toBe(false);
    expect(onSuccess).toHaveBeenCalledTimes(1);
    expect(onSuccess).toHaveBeenLastCalledWith("fresh");

    req1.resolve("stale");
    await p1;
    expect(onSuccess).toHaveBeenCalledTimes(1);
    expect(onError).not.toHaveBeenCalled();

    // Unmounting while a request is active drops both late rejections and late resolutions.
    const p3 = loader.load();
    expect(loader.loading()).toBe(true);
    dispose();
    req3.reject(new Error("late failure"));
    await p3;
    await loader.load();
    expect(fetcher).toHaveBeenCalledTimes(3);
    expect(onError).not.toHaveBeenCalled();
    expect(onSuccess).toHaveBeenCalledTimes(1);

    const req4 = deferred<string>();
    const onSuccessAfterDispose = vi.fn();
    const onErrorAfterDispose = vi.fn();
    let dispose2!: () => void;
    const loader2 = createRoot((d) => {
      dispose2 = d;
      return useLatestLoad(() => req4.promise, {
        onSuccess: onSuccessAfterDispose,
        onError: onErrorAfterDispose,
      });
    });
    const p4 = loader2.load();
    expect(loader2.loading()).toBe(true);
    dispose2();
    req4.resolve("late success");
    await p4;
    expect(onSuccessAfterDispose).not.toHaveBeenCalled();
    expect(onErrorAfterDispose).not.toHaveBeenCalled();
  });

  it("useStatusStamp renders role=status, resets timer on repeat updates, and clears on cleanup", () => {
    vi.useFakeTimers();
    let stamp!: ReturnType<typeof useStatusStamp>;
    const { unmount } = render(() => {
      stamp = useStatusStamp({ duration: 5000, class: "saved-stamp" });
      return <stamp.Stamp />;
    });

    stamp.show("First");
    expect(screen.getByRole("status").textContent).toBe("First");

    vi.advanceTimersByTime(3000);
    stamp.show("Second");
    expect(screen.getByRole("status").textContent).toBe("Second");

    // 3s after second update -> still visible because the 5s timer was reset.
    vi.advanceTimersByTime(3000);
    expect(screen.getByRole("status").textContent).toBe("Second");

    vi.advanceTimersByTime(2000);
    expect(screen.queryByRole("status")).toBeNull();

    stamp.show(() => "Translated");
    expect(screen.getByRole("status").textContent).toBe("Translated");
    stamp.clear();
    expect(stamp.active()).toBe(false);
    expect(screen.queryByRole("status")).toBeNull();

    // Count the stamp's own timer. Rendering may also schedule unrelated work in jsdom.
    const start = vi.spyOn(globalThis, "setTimeout");
    const stop = vi.spyOn(globalThis, "clearTimeout");
    try {
      stamp.show("Before unmount");
      const index = start.mock.calls.findIndex(([, delay]) => delay === 5000);
      expect(index).toBeGreaterThanOrEqual(0);
      const timer = start.mock.results[index].value;
      expect(stop).not.toHaveBeenCalledWith(timer);
      unmount();
      expect(stop).toHaveBeenCalledWith(timer);
      start.mockClear();
      stamp.show("After unmount");
      expect(start).not.toHaveBeenCalled();
    } finally {
      start.mockRestore();
      stop.mockRestore();
    }
  });
});

describe("Settings section-scoped save stamps", () => {
  const clauseIds = ["set-engine", "set-memory", "set-phone", "set-attention"] as const;

  function mockSettingsApi(opts: { failSave?: boolean } = {}) {
    let rev = 0;
    vi.mocked(invoke).mockImplementation((async (cmd: string, args?: { settings: typeof baseSettings }) => {
      if (cmd === "save_settings") {
        if (opts.failSave) throw "disk full";
        return [++rev, args!.settings];
      }
      if (cmd === "models") return [];
      if (cmd === "remote_info") return { links: [], kinds: [], qr_svg: "", tailscale: false, problem: null };
      return null;
    }) as typeof invoke);
  }

  it.each([
    {
      name: "Engine and defaults",
      clauseId: "set-engine",
      edit: () => {
        const input = screen.getByLabelText(/^Editor command/) as HTMLInputElement;
        fireEvent.input(input, { target: { value: "zed" } });
        fireEvent.focusOut(input);
      },
    },
    {
      name: "Your memory",
      clauseId: "set-memory",
      edit: () => {
        const box = screen.getByLabelText("Your memory") as HTMLTextAreaElement;
        fireEvent.input(box, { target: { value: "Run tests before finishing" } });
        fireEvent.focusOut(box);
      },
    },
    {
      name: "Phone",
      clauseId: "set-phone",
      edit: () => {
        const port = screen.getByLabelText("Port") as HTMLInputElement;
        fireEvent.input(port, { target: { value: "7400" } });
        fireEvent.focusOut(port);
      },
    },
    {
      name: "Notifications and pushes",
      clauseId: "set-attention",
      edit: () => {
        const pushUrl = screen.getByLabelText(/^Push to/) as HTMLInputElement;
        fireEvent.input(pushUrl, { target: { value: "https://ntfy.example.net/tower" } });
        fireEvent.focusOut(pushUrl);
      },
    },
  ])("shows Saved at HH:MM with role=status only in $name and clears it after 5s", async ({ clauseId, edit }) => {
    vi.useFakeTimers();
    mockSettingsApi();
    const { container } = render(() => <Settings />);
    await flushMicrotasks();

    edit();
    await flushMicrotasks();

    for (const id of clauseIds) {
      const head = container.querySelector(`#${id} .clause-head`)!;
      const stamp = head.querySelector<HTMLElement>('.saved-stamp[role="status"]');
      if (id === clauseId) {
        expect(stamp, `${id} should display its local saved stamp`).not.toBeNull();
        expect(stamp!.textContent).toMatch(/^Saved at \d{2}:\d{2}$/);
      } else {
        expect(stamp, `${id} should not display a saved stamp`).toBeNull();
      }
    }

    vi.advanceTimersByTime(5000);
    expect(container.querySelector(`#${clauseId} .clause-head .saved-stamp`)).toBeNull();
  });

  it("marks the original section when another section retries its failed save", async () => {
    vi.useFakeTimers();
    mockSettingsApi({ failSave: true });
    const { container } = render(() => <Settings />);
    await flushMicrotasks();
    const memory = screen.getByLabelText("Your memory");
    fireEvent.input(memory, { target: { value: "Keep this note" } });
    fireEvent.focusOut(memory);
    await flushMicrotasks();
    expect(container.querySelector(".saved-stamp")).toBeNull();

    mockSettingsApi();
    fireEvent.focusOut(screen.getByLabelText(/^Editor command/));
    await flushMicrotasks();
    expect(container.querySelector("#set-memory .saved-stamp")).not.toBeNull();
    expect(container.querySelector("#set-engine .saved-stamp")).toBeNull();
  });

  it("does not confirm a write without a settings receipt", async () => {
    vi.useFakeTimers();
    mockSettingsApi();
    const { container } = render(() => <Settings />);
    await flushMicrotasks();
    vi.mocked(invoke).mockResolvedValueOnce(null);
    const memory = screen.getByLabelText("Your memory");
    fireEvent.input(memory, { target: { value: "Need a receipt" } });
    fireEvent.focusOut(memory);
    await flushMicrotasks();
    expect(container.querySelector(".saved-stamp")).toBeNull();
  });

  it("surfaces act() error toast and shows no stamp when save fails, and cleans up timers on unmount", async () => {
    vi.useFakeTimers();
    mockSettingsApi({ failSave: true });
    const { container, unmount } = render(() => <Settings />);
    await flushMicrotasks();

    const box = screen.getByLabelText("Your memory") as HTMLTextAreaElement;
    fireEvent.input(box, { target: { value: "Prefer explicit returns" } });
    fireEvent.focusOut(box);
    await flushMicrotasks();

    expect(toastMock).toHaveBeenCalledWith("error", expect.stringContaining("disk full"));
    expect(container.querySelector('#set-memory .clause-head .saved-stamp')).toBeNull();
    unmount();

    // Now verify timer cleanup on unmount after a successful save.
    mockSettingsApi({ failSave: false });
    const second = render(() => <Settings />);
    await flushMicrotasks();
    const box2 = screen.getByLabelText("Your memory") as HTMLTextAreaElement;
    fireEvent.input(box2, { target: { value: "Keep diffs small" } });
    fireEvent.focusOut(box2);
    await flushMicrotasks();
    expect(second.container.querySelector('#set-memory .clause-head .saved-stamp[role="status"]')).not.toBeNull();
    expect(vi.getTimerCount()).toBe(1);
    second.unmount();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("shows Phone and Notifications save stamps only after save_settings settles", async () => {
    vi.useFakeTimers();
    const phoneSave = deferred<[number, typeof baseSettings]>();
    const pushSave = deferred<[number, typeof baseSettings]>();
    let saveCall = 0;
    vi.mocked(invoke).mockImplementation((async (cmd: string) => {
      if (cmd === "save_settings") {
        saveCall += 1;
        return saveCall === 1 ? phoneSave.promise : pushSave.promise;
      }
      if (cmd === "models") return [];
      if (cmd === "remote_info") return { links: [], kinds: [], qr_svg: "", tailscale: false, problem: null };
      return null;
    }) as typeof invoke);

    const { container } = render(() => <Settings />);
    await flushMicrotasks();

    const port = screen.getByLabelText("Port") as HTMLInputElement;
    fireEvent.input(port, { target: { value: "7401" } });
    fireEvent.focusOut(port);
    await flushMicrotasks();
    expect(container.querySelector('#set-phone .clause-head .saved-stamp[role="status"]')).toBeNull();

    phoneSave.resolve([1, { ...baseSettings, remote_port: 7401 }]);
    await flushMicrotasks();
    expect(container.querySelector('#set-phone .clause-head .saved-stamp[role="status"]')).not.toBeNull();

    const pushUrl = screen.getByLabelText(/^Push to/) as HTMLInputElement;
    fireEvent.input(pushUrl, { target: { value: "https://ntfy.example.net/pending" } });
    fireEvent.focusOut(pushUrl);
    await flushMicrotasks();
    expect(container.querySelector('#set-attention .clause-head .saved-stamp[role="status"]')).toBeNull();

    pushSave.resolve([2, { ...baseSettings, remote_port: 7401, push_url: "https://ntfy.example.net/pending" }]);
    await flushMicrotasks();
    expect(container.querySelector('#set-attention .clause-head .saved-stamp[role="status"]')).not.toBeNull();
  });
});

describe("HoldoutDrafts loading and concurrency guards", () => {
  it("shows Tower static Loading indicator, sets busy/disabled on Regenerate, and ignores post-unmount completions", async () => {
    const first = deferred<Array<{ id: string; filename: string; rationale: string; code: string }>>();
    const second = deferred<Array<{ id: string; filename: string; rationale: string; code: string }>>();
    const third = deferred<Array<{ id: string; filename: string; rationale: string; code: string }>>();
    const lateRatify = deferred<string>();
    let call = 0;
    vi.mocked(invoke).mockImplementation((async (cmd: string) => {
      if (cmd === "ratify_holdout_draft") return lateRatify.promise;
      if (cmd !== "generate_holdout_drafts") return null;
      call += 1;
      if (call === 1) return first.promise;
      if (call === 2) return second.promise;
      return third.promise;
    }) as typeof invoke);

    const { container, unmount } = render(() => <HoldoutDrafts projectId="p1" intent="Fix total" onClose={() => {}} />);

    // Initial load immediately renders non-animated Loading indicator and marks Regenerate busy + disabled.
    const regen = screen.getByRole("button", { name: "Regenerate drafts" }) as HTMLButtonElement;
    expect(regen.disabled).toBe(true);
    expect(regen.getAttribute("aria-busy")).toBe("true");
    expect(screen.getByRole("status").textContent).toContain("Generating holdout drafts…");

    first.resolve([{ id: "d1", filename: "holdout/first.test.ts", rationale: "First rationale", code: "test('1', () => {});" }]);
    await waitFor(() => expect(regen.disabled).toBe(false));
    expect(regen.getAttribute("aria-busy")).toBe("false");
    expect(screen.queryByText("Generating holdout drafts…")).toBeNull();
    expect(screen.getByDisplayValue("holdout/first.test.ts")).toBeTruthy();

    // Clicking Regenerate re-enters loading/busy state and replaces drafts when resolved.
    fireEvent.click(regen);
    expect(regen.disabled).toBe(true);
    expect(regen.getAttribute("aria-busy")).toBe("true");
    expect(screen.getByRole("status").textContent).toContain("Generating holdout drafts…");

    second.resolve([{ id: "d2", filename: "holdout/second.test.ts", rationale: "Second rationale", code: "test('2', () => {});" }]);
    await waitFor(() => expect(screen.getByDisplayValue("holdout/second.test.ts")).toBeTruthy());
    expect(regen.disabled).toBe(false);

    // Start both a ratify and a regenerate, then unmount: neither completion handler may run.
    fireEvent.click(screen.getByRole("button", { name: "Approve into holdout/" }));
    fireEvent.click(regen);
    expect(regen.disabled).toBe(true);
    unmount();
    third.resolve([{ id: "d3", filename: "holdout/late.test.ts", rationale: "Late", code: "" }]);
    lateRatify.resolve("holdout/second.test.ts");
    await flushMicrotasks();
    expect(container.innerHTML).toBe("");
    expect(toastMock).not.toHaveBeenCalled();
  });

  it("drops stale project A drafts and ratification replies when switching to project B", async () => {
    const genA = deferred<Array<{ id: string; filename: string; rationale: string; code: string }>>();
    const genB = deferred<Array<{ id: string; filename: string; rationale: string; code: string }>>();
    const genC = deferred<Array<{ id: string; filename: string; rationale: string; code: string }>>();
    const ratifyB = deferred<string>();
    const ratifyCalls: Array<{ projectId: string; filename: string; code: string }> = [];

    vi.mocked(invoke).mockImplementation((async (cmd: string, args: unknown) => {
      if (cmd === "generate_holdout_drafts") {
        const pid = (args as { projectId: string }).projectId;
        if (pid === "proj-A") return genA.promise;
        if (pid === "proj-B") return genB.promise;
        return genC.promise;
      }
      if (cmd === "ratify_holdout_draft") {
        ratifyCalls.push(args as { projectId: string; filename: string; code: string });
        return ratifyB.promise;
      }
      return null;
    }) as typeof invoke);

    const [projectId, setProjectId] = createSignal("proj-A");
    render(() => <HoldoutDrafts projectId={projectId()} intent="Fix checkout" onClose={() => {}} />);

    // Switch from A to B before A's generation resolves, then resolve A's stale generation.
    setProjectId("proj-B");
    genA.resolve([{ id: "a1", filename: "holdout/from-a.test.ts", rationale: "A rationale", code: "test('A', () => {});" }]);
    await flushMicrotasks();

    // A's draft must not appear under B, so B cannot ratify A's draft.
    expect(screen.queryByDisplayValue("holdout/from-a.test.ts")).toBeNull();
    expect(screen.queryByRole("button", { name: "Approve into holdout/" })).toBeNull();

    // Resolving B's generation renders B's draft and ratifies against proj-B.
    genB.resolve([{ id: "b1", filename: "holdout/from-b.test.ts", rationale: "B rationale", code: "test('B', () => {});" }]);
    await waitFor(() => expect(screen.getByDisplayValue("holdout/from-b.test.ts")).toBeTruthy());

    fireEvent.click(screen.getByRole("button", { name: "Approve into holdout/" }));
    expect(ratifyCalls).toEqual([{ projectId: "proj-B", filename: "holdout/from-b.test.ts", code: "test('B', () => {});" }]);

    // Switching away while B's ratification is in flight drops B's late ratification reply.
    setProjectId("proj-C");
    ratifyB.resolve("holdout/from-b.test.ts");
    await flushMicrotasks();
    expect(toastMock).not.toHaveBeenCalled();
    expect(screen.queryByDisplayValue("holdout/from-b.test.ts")).toBeNull();
  });

  it("retains ratified stamp for unchanged regenerated draft and unratifies changed code under the same ID", async () => {
    let genCall = 0;
    const v1 = { id: "same-id", filename: "holdout/calc.test.ts", rationale: "Check total", code: "test('v1', () => {});" };
    const v2 = { id: "same-id", filename: "holdout/calc.test.ts", rationale: "Check total", code: "test('v2', () => {});" };

    vi.mocked(invoke).mockImplementation((async (cmd: string) => {
      if (cmd === "generate_holdout_drafts") {
        genCall += 1;
        return genCall === 3 ? [v2] : [v1];
      }
      if (cmd === "ratify_holdout_draft") return v1.filename;
      return null;
    }) as typeof invoke);

    render(() => <HoldoutDrafts projectId="p1" intent="Fix total" onClose={() => {}} />);
    await waitFor(() => expect(screen.getByDisplayValue("holdout/calc.test.ts")).toBeTruthy());

    fireEvent.click(screen.getByRole("button", { name: "Approve into holdout/" }));
    await waitFor(() => expect(screen.getByText("You approved, hidden")).toBeTruthy());
    expect(screen.queryByRole("button", { name: "Approve into holdout/" })).toBeNull();

    // Regenerating identical content under the same ID keeps the ratified stamp.
    const regen = screen.getByRole("button", { name: "Regenerate drafts" });
    fireEvent.click(regen);
    await waitFor(() => expect(genCall).toBe(2));
    await waitFor(() => expect(screen.getByText("You approved, hidden")).toBeTruthy());
    expect(screen.queryByRole("button", { name: "Approve into holdout/" })).toBeNull();

    // Regenerating changed code under the same ID clears the ratified state so the user can edit/ratify it.
    fireEvent.click(regen);
    await waitFor(() => expect(genCall).toBe(3));
    await waitFor(() => expect(screen.getByDisplayValue("test('v2', () => {});")).toBeTruthy());
    expect(screen.queryByText("You approved, hidden")).toBeNull();
    expect(screen.getByRole("button", { name: "Approve into holdout/" })).toBeTruthy();

    // A second approved draft must use a new filename. Re-generating the first, already-written
    // file should still show the receipt, even if the generator reuses its draft ID.
    const filename = screen.getByDisplayValue(v2.filename);
    filename.focus();
    fireEvent.input(filename, { target: { value: "holdout/another.test.ts" } });
    expect(document.activeElement).toBe(filename);
    const editor = screen.getByDisplayValue(v2.code);
    editor.focus();
    fireEvent.input(editor, { target: { value: v2.code + " " } });
    expect(document.activeElement).toBe(editor);
    fireEvent.click(screen.getByRole("button", { name: "Approve into holdout/" }));
    await screen.findByText("You approved, hidden");
    fireEvent.click(regen);
    await screen.findByDisplayValue(v1.code);
    expect(screen.getByText("You approved, hidden")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Approve into holdout/" })).toBeNull();
  });
});

describe("SteerBox single-flight guard and receipt timer cleanup", () => {
  it("blocks duplicate Cmd+Enter and button submissions while in flight, and re-enables after settlement", async () => {
    vi.useFakeTimers();
    const first = deferred<string>();
    const second = deferred<string>();
    const calls: unknown[] = [];
    vi.mocked(invoke).mockImplementation((async (cmd: string, args: unknown) => {
      if (cmd !== "steer") return null;
      calls.push(args);
      return calls.length === 1 ? first.promise : second.promise;
    }) as typeof invoke);

    render(() => <SteerBox id="G-1" running />);
    const ta = screen.getByRole("textbox") as HTMLTextAreaElement;
    const btn = screen.getByRole("button", { name: /Send/ }) as HTMLButtonElement;

    fireEvent.input(ta, { target: { value: "Check edge cases" } });
    fireEvent.keyDown(ta, { key: "Enter", metaKey: true });
    // Rapid second shortcut and button click while first call is pending must be ignored.
    fireEvent.keyDown(ta, { key: "Enter", metaKey: true });
    fireEvent.click(btn);

    expect(calls).toHaveLength(1);
    expect(btn.disabled).toBe(true);
    expect(btn.getAttribute("aria-busy")).toBe("true");

    first.resolve("queued");
    await flushMicrotasks();

    expect(btn.getAttribute("aria-busy")).toBe("false");
    expect(ta.value).toBe("");
    expect(screen.getByRole("status").textContent).toContain("after the current step");

    // Second submission resets the 5s receipt timer and works after settlement.
    vi.advanceTimersByTime(3000);
    fireEvent.input(ta, { target: { value: "Second steer" } });
    expect(btn.disabled).toBe(false);
    fireEvent.click(btn);
    expect(calls).toHaveLength(2);
    second.resolve("queued");
    await flushMicrotasks();

    vi.advanceTimersByTime(3000);
    expect(screen.getByRole("status")).toBeTruthy();
    vi.advanceTimersByTime(2000);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("keeps input editable on error and cleans up receipt timer on unmount", async () => {
    vi.useFakeTimers();
    const pending = deferred<string>();
    let attempt = 0;
    vi.mocked(invoke).mockImplementation((async (cmd: string) => {
      if (cmd !== "steer") return null;
      attempt += 1;
      if (attempt === 1) throw "supervisor busy";
      return pending.promise;
    }) as typeof invoke);

    const { unmount } = render(() => <SteerBox id="G-1" running={false} />);
    const ta = screen.getByRole("textbox") as HTMLTextAreaElement;
    const btn = screen.getByRole("button", { name: /Queue/ }) as HTMLButtonElement;

    fireEvent.input(ta, { target: { value: "Preserve this directive" } });
    fireEvent.click(btn);
    await flushMicrotasks();

    expect(toastMock).toHaveBeenCalledWith("error", expect.stringContaining("supervisor busy"));
    expect(ta.disabled).toBe(false);
    expect(ta.value).toBe("Preserve this directive");
    expect(btn.disabled).toBe(false);
    expect(btn.getAttribute("aria-busy")).toBe("false");

    // Retry and unmount while pending: late resolution must not schedule a dangling timer.
    fireEvent.click(btn);
    expect(btn.disabled).toBe(true);
    unmount();
    pending.resolve("queued_for_next_run");
    await flushMicrotasks();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("preserves text edits and newly added attachments made while a send is pending", async () => {
    const firstSend = deferred<string>();
    const steerCalls: Array<{ id: string; text: string; queue: boolean }> = [];
    let attSeq = 0;

    vi.mocked(invoke).mockImplementation((async (cmd: string, args: unknown) => {
      if (cmd === "save_attachment") {
        attSeq += 1;
        const { name } = args as { name: string };
        return { id: `att-${attSeq}`, name, path: `.tower/attachments/${name}`, mime: "image/png", bytes: 4 };
      }
      if (cmd === "steer") {
        steerCalls.push(args as { id: string; text: string; queue: boolean });
        return firstSend.promise;
      }
      return null;
    }) as typeof invoke);

    const { container } = render(() => <SteerBox id="G-1" running />);
    const ta = screen.getByRole("textbox") as HTMLTextAreaElement;
    const fileInput = container.querySelector('input[type="file"]') as HTMLInputElement;
    const btn = screen.getByRole("button", { name: /Send/ }) as HTMLButtonElement;

    const firstFile = new File(["img1"], "first.png", { type: "image/png" });
    fireEvent.change(fileInput, { target: { files: [firstFile] } });
    await waitFor(() => expect(screen.getByText("first.png")).toBeTruthy());

    fireEvent.input(ta, { target: { value: "First directive" } });
    fireEvent.click(btn);
    expect(steerCalls).toHaveLength(1);
    expect(steerCalls[0].text).toContain("First directive");
    expect(steerCalls[0].text).toContain("[attachment: .tower/attachments/first.png]");

    // While the first send is in flight, type a second message and attach a second file.
    fireEvent.input(ta, { target: { value: "Second draft" } });
    const secondFile = new File(["img2"], "second.png", { type: "image/png" });
    fireEvent.change(fileInput, { target: { files: [secondFile] } });
    await waitFor(() => expect(screen.getByText("second.png")).toBeTruthy());

    // Resolve the first send: sent attachment is removed, while the new text and second attachment survive.
    firstSend.resolve("queued");
    await waitFor(() => expect(screen.queryByText("first.png")).toBeNull());
    expect(ta.value).toBe("Second draft");
    expect(screen.getByText("second.png")).toBeTruthy();
  });
});
