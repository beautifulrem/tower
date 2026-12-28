import { fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

const settings = vi.hoisted(() => ({
  pi_path: "", default_model: "", default_thinking: "", max_concurrent: 3, load_user_extensions: false, extra_extensions: [] as string[], user_memory: "", editor: "", language: "en", quiet_until: null, muted_goals: [],
  engine: "pi", claude_acp_command: "", remote_enabled: false, remote_port: 0, remote_token: "", remote_local_network: false, push_url: "", quiet_hours: null, push_ready: false,
  default_escalation_model: "", default_escalation_after_reworks: 2, default_sandbox_tier: "default", flaky_rerun: false,
}));
vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state] = createStore({ settings, projects: [{ id: "p1", name: "shop", root: "/x", test_command: "pnpm test", base_branch: "main", local_files: [], holdout_files: [] }], goals: {}, engines: [], inbox: [], snoozed: [], now: 0 });
  const none = () => {};
  return { state, toast: none, act: async <T,>(fn: () => Promise<T>) => fn(), goalList: () => [], refreshProjects: async () => {}, refreshEnvironment: async () => {}, onTrace: () => none, setGoalMuted: none, quietNow: () => false };
});
const { ContractEditor } = await import("../ContractEditor");
const { Settings } = await import("../Settings");

// jsdom has none; the settings' index marks the section in view with it.
vi.stubGlobal("IntersectionObserver", class { observe() {} disconnect() {} });
const sent = (command: string) => vi.mocked(invoke).mock.calls.filter(([c]) => c === command).map(([, a]) => a as any);
beforeEach(() => {
  const replies: Record<string, unknown> = { settings: structuredClone(settings), create_goal: { id: "G-1" }, models: [], validate_contract: [], memory: "", providers: [], engines: [] };
  vi.mocked(invoke).mockReset().mockImplementation((async (cmd: string) => replies[cmd] ?? null) as typeof invoke);
});

/** Types `text` a character at a time, as the keyboard does: after each, the box holds just what was typed. */
function typeInto(box: HTMLTextAreaElement, text: string) {
  for (let n = 1; n <= text.length; n++) {
    fireEvent.input(box, { target: { value: text.slice(0, n) } });
    expect(box.value).toBe(text.slice(0, n));
  }
}
const typed = " docs and notes \n\n  second line";
const kept = ["docs and notes", "second line"];

describe("a box with one entry per line keeps what you type, and what is saved is its lines without the blanks", () => {
  it.each([
    ["May change", (c: any) => c.scope.include],
    ["Must not change", (c: any) => c.scope.exclude],
    ["Read-only", (c: any) => c.scope.readonly],
    ["Stop conditions (one per line, optional)", (c: any) => c.stop_conditions],
    ["Constraints (one per line)", (c: any) => c.constraints],
  ])("in the contract: %s, sent with ⌘↩ from inside the box", async (label, of) => {
    render(() => <ContractEditor projectId="p1" />);
    fireEvent.input(screen.getAllByRole("textbox")[0], { target: { value: "Ship it" } });
    typeInto(screen.getByLabelText(label) as HTMLTextAreaElement, typed);
    fireEvent.keyDown(screen.getByLabelText(label), { key: "Enter", metaKey: true });
    await waitFor(() => expect(sent("create_goal")).toHaveLength(1));
    expect(of(sent("create_goal")[0].input.contract)).toEqual(kept);
  });

  it("in the settings: the extensions", async () => {
    render(() => <Settings />);
    const box = (await screen.findByLabelText(/^Extra Pi extensions/)) as HTMLTextAreaElement;
    typeInto(box, typed);
    fireEvent.focusOut(box);
    await waitFor(() => expect(sent("save_settings").at(-1)?.settings.extra_extensions).toEqual(kept));
  });
});
