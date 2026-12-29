/** Keyboard accessibility for CommandPalette (⌘K) and PathPalette (⌘P): active-descendant IDs, scrollIntoView, live status regions, empty-list clamping, Escape focus return, and reopen reset. */
import { fireEvent, render, screen } from "@solidjs/testing-library";
import { Show, createSignal } from "solid-js";
import { createStore } from "solid-js/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type MockGoal = {
  id: string;
  title: string;
  state: string;
  progress: { passed: number; total: number; machine: number };
  verified_pin: string | null;
};

const makeGoal = (id: string, title: string): MockGoal => ({
  id,
  title,
  state: "running",
  progress: { passed: 0, total: 1, machine: 0 },
  verified_pin: null,
});

const [mockState, setMockState] = createStore({
  settings: { language: "en", muted_goals: [] as string[], quiet_until: null as number | null },
  goals: {} as Record<string, MockGoal>,
  projects: [{ id: "p1", name: "shop", test_command: "pnpm test" }],
  inbox: [] as unknown[],
  snoozed: [] as unknown[],
  env: { issues: [] as unknown[] },
});

vi.mock("../../data/store", () => ({
  state: mockState,
  drafts: {},
  toast: vi.fn(),
  goalList: () => Object.values(mockState.goals),
  patchSettings: vi.fn(),
  quietNow: () => false,
  act: async <T,>(fn: () => Promise<T>) => fn(),
}));

const { CommandPalette } = await import("../Palette");
const { PathPalette } = await import("../../views/review/sidebar");
const { closePalette, openPalette, paletteOpen } = await import("../../lib/layers");

describe("CommandPalette keyboard accessibility", () => {
  beforeEach(() => {
    closePalette();
    setMockState("goals", {});
  });

  afterEach(() => {
    closePalette();
    vi.restoreAllMocks();
  });

  it("tracks active-descendant IDs and scrolls active options into view", () => {
    const scrollSpy = vi.spyOn(Element.prototype, "scrollIntoView");
    openPalette("keyboard");
    render(() => <CommandPalette />);

    const input = screen.getByRole<HTMLInputElement>("combobox");
    const options = screen.getAllByRole("option");
    expect(options.length).toBeGreaterThan(2);

    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-0");
    expect(options[0].id).toBe("palette-opt-0");
    expect(options[0].getAttribute("aria-selected")).toBe("true");

    scrollSpy.mockClear();
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-1");
    expect(options[1].id).toBe("palette-opt-1");
    expect(options[1].getAttribute("aria-selected")).toBe("true");
    expect(scrollSpy).toHaveBeenCalledWith({ block: "nearest" });
    expect(scrollSpy.mock.instances.at(-1)).toBe(options[1]);

    scrollSpy.mockClear();
    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-0");
    expect(scrollSpy).toHaveBeenCalledWith({ block: "nearest" });
    expect(scrollSpy.mock.instances.at(-1)).toBe(options[0]);
  });

  it("announces result counts and empty state in polite live regions without wrapping the action button", () => {
    openPalette("keyboard");
    const { container } = render(() => <CommandPalette />);

    const count = container.querySelector(".palette-foot .num");
    expect(count?.getAttribute("role")).toBe("status");
    expect(count?.getAttribute("aria-live")).toBe("polite");
    expect(count?.getAttribute("aria-atomic")).toBe("true");

    const input = screen.getByRole<HTMLInputElement>("combobox");
    fireEvent.input(input, { target: { value: "zzzz-no-match" } });

    const emptyStatus = container.querySelector(".palette-empty [role='status']");
    expect(emptyStatus).not.toBeNull();
    expect(emptyStatus?.textContent).toContain("zzzz-no-match");
    const actionBtn = container.querySelector(".palette-empty-action button");
    expect(actionBtn).not.toBeNull();
    expect(emptyStatus?.contains(actionBtn!)).toBe(false);
  });

  it("clamps empty-list ArrowDown and reactive list shrinkage without selecting -1", () => {
    setMockState("goals", {
      "G-0001": makeGoal("G-0001", "Alpha zebra"),
      "G-0002": makeGoal("G-0002", "Beta zebra"),
    });
    const scrollSpy = vi.spyOn(Element.prototype, "scrollIntoView");
    openPalette("keyboard");
    render(() => <CommandPalette />);

    const input = screen.getByRole<HTMLInputElement>("combobox");
    fireEvent.input(input, { target: { value: "zzzz-no-match" } });
    expect(input.getAttribute("aria-activedescendant")).toBeNull();

    scrollSpy.mockClear();
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBeNull();
    expect(scrollSpy).not.toHaveBeenCalled();

    // Recovering to a non-empty list selects option 0 cleanly.
    fireEvent.input(input, { target: { value: "zebra" } });
    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-0");
    expect(screen.getAllByRole("option")[0].getAttribute("aria-selected")).toBe("true");

    // Move to last matching goal, then shrink the backing store reactively.
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-1");
    setMockState("goals", "G-0002", undefined as unknown as MockGoal);
    expect(screen.getAllByRole("option")).toHaveLength(1);
    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-0");
    expect(screen.getAllByRole("option")[0].getAttribute("aria-selected")).toBe("true");
  });

  it("restores focus on Escape and resets query and selection on reopen", () => {
    render(() => (
      <>
        <button type="button" onClick={() => openPalette("keyboard")}>
          Open palette
        </button>
        <CommandPalette />
      </>
    ));

    const trigger = screen.getByRole<HTMLButtonElement>("button", { name: "Open palette" });
    trigger.focus();
    expect(document.activeElement).toBe(trigger);

    fireEvent.click(trigger);
    const input = screen.getByRole<HTMLInputElement>("combobox");
    expect(document.activeElement).toBe(input);

    fireEvent.input(input, { target: { value: "open" } });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-1");

    fireEvent.keyDown(input, { key: "Escape" });
    expect(paletteOpen()).toBe(false);
    expect(document.activeElement).toBe(trigger);

    // Reopen resets query and selection to option 0.
    openPalette("keyboard");
    const reopened = screen.getByRole<HTMLInputElement>("combobox");
    expect(reopened.value).toBe("");
    expect(reopened.getAttribute("aria-activedescendant")).toBe("palette-opt-0");
  });
});

describe("PathPalette keyboard accessibility", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("sets option IDs, tracks aria-activedescendant, and scrolls active options into view", () => {
    const scrollSpy = vi.spyOn(Element.prototype, "scrollIntoView");
    const paths = ["src/a.ts", "src/b.ts", "src/c.ts"];
    render(() => <PathPalette paths={paths} fileOf={() => undefined} onClose={() => {}} onPick={() => {}} />);

    const input = screen.getByRole<HTMLInputElement>("combobox");
    const options = screen.getAllByRole("option");
    expect(options).toHaveLength(3);

    expect(options[0].id).toBe("path-opt-0");
    expect(options[1].id).toBe("path-opt-1");
    expect(input.getAttribute("aria-activedescendant")).toBe("path-opt-0");
    expect(options[0].getAttribute("aria-selected")).toBe("true");

    scrollSpy.mockClear();
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBe("path-opt-1");
    expect(options[1].getAttribute("aria-selected")).toBe("true");
    expect(scrollSpy).toHaveBeenCalledWith({ block: "nearest" });
    expect(scrollSpy.mock.instances.at(-1)).toBe(options[1]);

    scrollSpy.mockClear();
    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(input.getAttribute("aria-activedescendant")).toBe("path-opt-0");
    expect(scrollSpy).toHaveBeenCalledWith({ block: "nearest" });
    expect(scrollSpy.mock.instances.at(-1)).toBe(options[0]);
  });

  it("announces result counts and empty state in polite live regions", () => {
    const { container } = render(() => (
      <PathPalette paths={["src/a.ts", "src/b.ts"]} fileOf={() => undefined} onClose={() => {}} onPick={() => {}} />
    ));

    const count = container.querySelector(".palette-foot .num");
    expect(count?.getAttribute("role")).toBe("status");
    expect(count?.getAttribute("aria-live")).toBe("polite");
    expect(count?.getAttribute("aria-atomic")).toBe("true");

    const input = screen.getByRole<HTMLInputElement>("combobox");
    fireEvent.input(input, { target: { value: "does-not-exist" } });

    const emptyStatus = container.querySelector(".palette-empty [role='status']");
    expect(emptyStatus).not.toBeNull();
    expect(emptyStatus?.textContent).toContain("does-not-exist");
  });

  it("clamps empty-list ArrowDown and reactive paths shrinkage", () => {
    const scrollSpy = vi.spyOn(Element.prototype, "scrollIntoView");
    const [paths, setPaths] = createSignal(["src/a.ts", "src/b.ts", "src/c.ts"]);
    render(() => <PathPalette paths={paths()} fileOf={() => undefined} onClose={() => {}} onPick={() => {}} />);

    const input = screen.getByRole<HTMLInputElement>("combobox");
    fireEvent.input(input, { target: { value: "no-such-file" } });
    expect(input.getAttribute("aria-activedescendant")).toBeNull();

    scrollSpy.mockClear();
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBeNull();
    expect(scrollSpy).not.toHaveBeenCalled();

    // Clearing query returns selection to option 0.
    fireEvent.input(input, { target: { value: "" } });
    expect(input.getAttribute("aria-activedescendant")).toBe("path-opt-0");

    // Move to last option, then shrink paths reactively.
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBe("path-opt-2");

    setPaths(["src/a.ts"]);
    expect(screen.getAllByRole("option")).toHaveLength(1);
    expect(input.getAttribute("aria-activedescendant")).toBe("path-opt-0");
    expect(screen.getAllByRole("option")[0].getAttribute("aria-selected")).toBe("true");
  });

  it("restores focus on Escape and resets query and selection on reopen", () => {
    const [open, setOpen] = createSignal(false);
    render(() => (
      <>
        <button type="button" onClick={() => setOpen(true)}>
          Open paths
        </button>
        <Show when={open()}>
          <PathPalette paths={["src/a.ts", "src/b.ts"]} fileOf={() => undefined} onClose={() => setOpen(false)} onPick={() => setOpen(false)} />
        </Show>
      </>
    ));

    const trigger = screen.getByRole<HTMLButtonElement>("button", { name: "Open paths" });
    trigger.focus();
    expect(document.activeElement).toBe(trigger);

    fireEvent.click(trigger);
    const input = screen.getByRole<HTMLInputElement>("combobox");
    expect(document.activeElement).toBe(input);

    fireEvent.input(input, { target: { value: "src/" } });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBe("path-opt-1");

    fireEvent.keyDown(input, { key: "Escape" });
    expect(open()).toBe(false);
    expect(document.activeElement).toBe(trigger);

    fireEvent.click(trigger);
    const reopened = screen.getByRole<HTMLInputElement>("combobox");
    expect(reopened.value).toBe("");
    expect(reopened.getAttribute("aria-activedescendant")).toBe("path-opt-0");
  });
});
