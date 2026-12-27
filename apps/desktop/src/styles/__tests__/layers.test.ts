// @ts-expect-error -- the app's tsconfig has no Node types; vitest runs on Node.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Vitest runs from apps/desktop.
const read = (file: string) => (readFileSync(`src/styles/${file}`, "utf8") as string).replace(/\/\*[\s\S]*?\*\//g, "").trim();

/** The blocks of `css`, outermost only: what stands before the brace, and what is inside. */
function blocks(css: string): [string, string][] {
  const out: [string, string][] = [];
  for (let at = 0, open; (open = css.indexOf("{", at)) >= 0; ) {
    let end = open + 1;
    for (let depth = 1; depth; end++) depth += css[end] === "{" ? 1 : css[end] === "}" ? -1 : 0;
    out.push([css.slice(at, open).trim().replace(/\s+/g, " "), css.slice(open + 1, end - 1)]);
    at = end;
  }
  return out;
}

describe("the layers of the styles (docs/redesign/5-architecture.md §5.10)", () => {
  const app = read("app.css");
  const imports = [...app.matchAll(/@import "\.\/(.+?)"(.*);/g)].map(([, file, layer]) => [file, layer.trim()]);

  it("stand in this order, before anything else", () => {
    expect((readFileSync("src/styles/app.css", "utf8") as string).split("\n")[0]).toBe("@layer reset, tokens, base, old, kit, parts, sheets;");
  });

  it("take every file: the tokens their own, the older files old, and base.css says its layers itself", () => {
    const main = readFileSync("src/main.tsx", "utf8") as string;
    expect(main.match(/"\.\/styles\/[^"]+"/g)).toEqual(['"./styles/app.css"']);
    expect(blocks(app)).toEqual([]);
    expect(imports.slice(0, 2)).toEqual([["tokens.css", "layer(tokens)"], ["base.css", ""]]);
    expect(imports.slice(2).map(([, layer]) => layer)).toEqual(imports.slice(2).map(() => "layer(old)"));
    expect(imports.slice(2).map(([file]) => file)).toEqual([
      ...["shell", "grammar", "controls", "overview", "goal", "decisions", "review", "layers", "editor", "board", "review-panes"].map((f) => `app/${f}.css`),
      "console.css",
      "workbenches.css",
    ]);
  });

  it("keep every rule on an element in reset or base, and the rules on a class in old", () => {
    const layers = blocks(read("base.css"));
    expect(layers.map(([name]) => name)).toEqual(["@layer reset", "@layer base", "@layer old"]);
    const selectors = ([, css]: [string, string]) => blocks(css).map(([s]) => s);
    const [reset, base, old] = layers.map(selectors);
    expect(reset).toEqual([
      "*, *::before, *::after",
      "html, body, #root",
      "h1, h2, h3, p",
      "button, input, textarea, select",
      'input[type="number"]::-webkit-inner-spin-button, input[type="number"]::-webkit-outer-spin-button',
      "textarea",
    ]);
    expect(base).toEqual([
      "html",
      "body",
      ':root[lang="zh-CN"] body',
      'button, [role="button"], [role="tab"], [role="radio"], [role="switch"], [role="option"], label, summary, a',
      "input, textarea, [contenteditable]",
      "::selection",
      ":focus-visible",
      "code, pre, samp, kbd",
    ]);
    expect(old.filter((s) => !s.includes("."))).toEqual(["@media (prefers-reduced-motion: reduce)"]);
  });
});
