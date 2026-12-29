import { cleanup, render } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

const [tick, setTick] = createSignal(0);
const [quiet, setQuiet] = createSignal(false);

vi.mock("../../data/store", async () => {
  const { createStore } = await import("solid-js/store");
  const [state] = createStore({ settings: { language: "en" }, goals: {}, inbox: [], projects: [], activity: [] });
  return {
    state,
    act: async <T,>(fn: () => Promise<T>) => fn(),
    goalList: () => [],
    patchSettings: vi.fn(),
    markActivitySeen: vi.fn(),
    toast: vi.fn(),
    quietNow: () => {
      tick();
      return quiet();
    },
  };
});

const { openPalette, closePalette } = await import("../../lib/layers");
const { CommandPalette } = await import("../Palette");

afterEach(() => {
  closePalette();
  cleanup();
  setQuiet(false);
  setTick(0);
});

describe("CommandPalette", () => {
  it("keeps option DOM nodes intact across clock ticks when quiet mode does not change, and updates the label when it does", () => {
    openPalette("keyboard");
    const { container } = render(() => <CommandPalette />);

    const optionsBefore = [...container.querySelectorAll<HTMLElement>('#palette-list [role="option"]')];
    expect(optionsBefore.length).toBeGreaterThan(0);
    expect(optionsBefore.some((el) => el.textContent?.includes("Quiet for 1 hour"))).toBe(true);

    // Advance the clock signal without changing quiet state: option nodes must not be remounted.
    setTick(1);
    setTick(2);
    const optionsAfterTick = [...container.querySelectorAll<HTMLElement>('#palette-list [role="option"]')];
    expect(optionsAfterTick).toHaveLength(optionsBefore.length);
    for (let i = 0; i < optionsBefore.length; i++) {
      expect(optionsAfterTick[i]).toBe(optionsBefore[i]);
    }

    // When quiet mode actually toggles, the quiet option label updates.
    setQuiet(true);
    const optionsAfterToggle = [...container.querySelectorAll<HTMLElement>('#palette-list [role="option"]')];
    expect(optionsAfterToggle.some((el) => el.textContent?.includes("Notifications on"))).toBe(true);
    expect(optionsAfterToggle.some((el) => el.textContent?.includes("Quiet for 1 hour"))).toBe(false);
  });
});
