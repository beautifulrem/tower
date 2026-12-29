// @ts-expect-error -- the app's tsconfig has no Node types; vitest runs on Node.
import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";

// Vitest runs from apps/desktop.
const boot = readFileSync("public/theme-boot.js", "utf8") as string;
const theme = readFileSync("src/lib/theme.ts", "utf8") as string;

describe("the first frame's theme", () => {
  it("is read from the same storage keys the app's theme module writes", () => {
    const keys = [...theme.matchAll(/^const (?:KEY|SIZE_KEY) = "([^"]+)";$/gm)].map((m: RegExpMatchArray) => m[1]);
    expect(keys).toEqual(["tower.theme", "tower.size"]);
    for (const k of keys) expect(boot).toContain(`"${k}"`);
  });

  it("applies the saved choice, and the system's for \"system\", as the app does", () => {
    const run = (theme: string | null, size: string | null) => {
      localStorage.clear();
      if (theme) localStorage.setItem("tower.theme", theme);
      if (size) localStorage.setItem("tower.size", size);
      new Function(boot)();
      return [document.documentElement.dataset.theme, document.documentElement.dataset.size];
    };
    // jsdom now implements matchMedia. Exercise both system preferences explicitly.
    const media = vi.spyOn(window, "matchMedia");
    try {
      media.mockReturnValue({ matches: false } as MediaQueryList);
      expect(run("light", "large")).toEqual(["light", "large"]);
      expect(run(null, "huge")).toEqual(["dark", "standard"]);
      expect(media).toHaveBeenCalledWith("(prefers-color-scheme: light)");
      media.mockReturnValue({ matches: true } as MediaQueryList);
      expect(run("dark", "compact")).toEqual(["dark", "compact"]);
      expect(run("system", null)).toEqual(["light", "standard"]);
    } finally {
      media.mockRestore();
    }
  });
});
