// @ts-expect-error -- the app's tsconfig has no Node types; vitest runs on Node.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import windows from "../../../src-tauri/tauri.conf.json";

// Vitest runs from apps/desktop.
const read = (file: string) => readFileSync(file, "utf8") as string;
const css = read("src/styles/tokens.css");
const phone = read("../../crates/tower-supervisor/src/remote.html");

type Rgba = [number, number, number, number];
/** A token as sRGB, clipped to the gamut as a browser paints it. */
function rgba(value: string): Rgba {
  const m = /^oklch\(([\d.]+) ([\d.]+) ([\d.]+)(?: \/ ([\d.]+))?\)$/.exec(value);
  if (!m) throw new Error(`${value} is not one oklch() colour`);
  const [L, C, H] = [Number(m[1]), Number(m[2]), (Number(m[3]) * Math.PI) / 180];
  const [a, b] = [C * Math.cos(H), C * Math.sin(H)];
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const n = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const linear = [4.0767416621 * l - 3.3077115913 * n + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * n - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * n + 1.707614701 * s];
  const [red, green, blue] = linear.map((v) => Math.min(1, Math.max(0, v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055)));
  return [red, green, blue, Number(m[4] ?? 1)];
}
/** `top` laid over the opaque `under`. */
const over = (top: Rgba, under: Rgba): Rgba => [0, 1, 2].map((i) => top[i] * top[3] + under[i] * (1 - top[3])).concat(1) as Rgba;
const luminance = (c: Rgba) => [0.2126, 0.7152, 0.0722].reduce((sum, k, i) => sum + k * (c[i] <= 0.04045 ? c[i] / 12.92 : ((c[i] + 0.055) / 1.055) ** 2.4), 0);
const contrast = (x: Rgba, y: Rgba) => {
  const [a, b] = [luminance(x), luminance(y)];
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
};
/** One decimal, as docs/12 §12.4 states them. */
const least = (ink: Rgba, grounds: Rgba[]) => Math.round(Math.min(...grounds.map((g) => contrast(ink, g))) * 10) / 10;

/** The `--name: value;` pairs of a block. */
const declared = (block: string) => Object.fromEntries([...block.matchAll(/(--[\w-]+): ([^;]+);/g)].map(([, name, value]) => [name, value]));
const block = (from: string, text = css) => text.slice(text.indexOf(from), text.indexOf("}", text.indexOf(from)));
const themes = { dark: declared(block(':root[data-theme="dark"]')), light: declared(block(':root[data-theme="light"]')) };

describe.each(["dark", "light"] as const)("%s", (name) => {
  const token = (v: string) => rgba(themes[name][v]);
  const states = (v: string) => [token(v), over(token("--hover"), token(v)), over(token("--sel"), token(v))];
  const grounds = ["--desk", "--sheet", "--ref", "--card", "--well"].flatMap(states);

  it("each ink reads on each ground, at rest, under the pointer and selected", () => {
    const floors = { dark: [11.7, 7.2, 4.6], light: [12.8, 7, 4.5] }[name];
    expect(["--ink", "--ink-2", "--ink-3"].map((ink) => least(token(ink), grounds))).toEqual(floors);
  });

  it("a keycap's letter, on a ground of its own over any of these, reads in --ink-2", () => {
    expect(least(token("--ink-2"), grounds.map((g) => over(token("--hover"), g)))).toBeGreaterThanOrEqual(4.5);
  });

  it("the primary button reads, and so does a card's head", () => {
    expect(least(token("--btn-ink"), [token("--btn")])).toBeGreaterThanOrEqual(15.3);
    for (const bg of ["--amber-bg", "--red-bg"]) expect(least(token("--ink-2"), [token(bg)]), bg).toBeGreaterThanOrEqual(4.5);
  });

  it("a changed line and a changed word are tinted enough to be seen", () => {
    const strength = ["--add", "--del", "--add-w", "--del-w"].map((v) => token(v)[3]);
    expect(strength).toEqual({ dark: [0.1, 0.11, 0.22, 0.26], light: [0.12, 0.09, 0.19, 0.16] }[name]);
  });

  it("code reads on a changed line and on a changed word", () => {
    const [lines, words] = [["--add", "--del"], ["--add-w", "--del-w"]].map((tints) => tints.map((v) => over(token(v), token("--sheet"))));
    // A word's tint lies over its line's.
    const inLine = ["--add", "--del"].map((v) => over(token(`${v}-w`), over(token(v), token("--sheet"))));
    for (const k of ["--k-key", "--k-str", "--k-fn", "--k-num"]) {
      expect(least(token(k), lines), `${k} on a line`).toBeGreaterThanOrEqual(5);
      expect(least(token(k), [...words, ...inLine]), `${k} on a word`).toBeGreaterThanOrEqual(4.6);
    }
    expect(least(token("--ink-3"), lines), "a comment on a line").toBeGreaterThanOrEqual(4.5);
    expect(least(token("--ink-2"), inLine), "a comment on a word").toBeGreaterThanOrEqual(4.6);
  });

  it("the phone's page has the same values under its own names", () => {
    const names = {
      "--bg": "--desk", "--bg-raised": "--sheet", "--bg-inset": "--well", "--bg-strip": "--ref", "--bg-hover": "--hover", "--bg-selected": "--sel",
      "--border-subtle": "--line", "--border": "--edge", "--border-strong": "--edge-2",
      "--text-1": "--ink", "--text-2": "--ink-2", "--text-3": "--ink-3", "--text-4": "--ink-3", "--focus": "--ink",
      "--st-attention": "--amber", "--attention-bg": "--amber-bg", "--st-danger": "--red", "--st-verified": "--green", "--st-active": "--blue",
    };
    const { "--mark-hook": _, ...page } = declared(name === "light" ? block(":root", phone) : block(":root", phone.slice(phone.indexOf("prefers-color-scheme: dark"))));
    expect(page).toEqual(Object.fromEntries(Object.entries(names).map(([own, ours]) => [own, themes[name][ours]])));
  });
});

it("the diff lies on the sheet, and a comment in a changed word takes the darker ink", () => {
  const review = read("src/styles/app/review.css");
  expect(review).toMatch(/\n\.file \{[^}]*background: var\(--bg-app\);/);
  expect(review).toMatch(/\.w-add,\n\.w-del \{\n {2}--code-token-comment: var\(--ink-2\);/);
});

it("the keycaps on tinted rows take --ink-2", () => {
  const rule = /([^}]*)\{\n {2}color: var\(--text-2\);\n\}/.exec(read("src/styles/app/controls.css").split("takes text-3 under 4.5:1. */")[1])![1];
  for (const row of [".side-row:is(:hover, .active)", ".palette-item.selected", ".run-row-back:focus-visible", ".btn-ghost:hover"]) expect(rule).toContain(`${row} .kbd`);
});

it("the window is the sheet's colour before the page is there", () => {
  const hex = rgba(themes.dark["--sheet"]).slice(0, 3).map((v) => Math.round(v * 255).toString(16).padStart(2, "0")).join("");
  expect(windows.app.windows[0].backgroundColor).toBe(`#${hex}`);
});
