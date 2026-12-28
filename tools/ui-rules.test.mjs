// What tools/ui-rules.mjs catches, and what it leaves alone. Usage: node tools/ui-rules.test.mjs
import assert from "node:assert/strict";
import test from "node:test";

import { brokenLinks, countImportant, missingClasses, selectorClasses, usedClasses, wrongUses } from "./ui-rules.mjs";

const source = `
  // a comment may say old-name
  /* or old-name */
  const kind = { primary: 1, "ghost": 2 };
  const b = <button class={\`btn btn-\${props.kind} \${on ? "is-on" : ""}\`} title="it's // no comment" />;
  const row = <tr class="row row-head" classList={{ open: open() }} />;
`;

test("a class a spec looks for and nothing draws is found", () => {
  const spec = `
    await expect(page.locator(".row .old-name")).toHaveCount(0);
    await expect(page.locator('div.gone > button:not(.missing)')).toHaveCount(0);
    await expect(page.locator(\`.lost[data-id="\${id}"]\`)).toHaveCount(0);
    await expect(row).toHaveClass(/\\bshut\\b/);
    await expect(row).toHaveClass("row closed");
    await page.locator(".btn-danger").click();
    await expect(page.locator(".left >> nth=0")).toHaveCount(0);
    await expect(page.locator("output.away, circle.off >> visible=true")).toHaveCount(0);
  `;
  assert.deepEqual(missingClasses(usedClasses(spec), source), ["old-name", "gone", "missing", "lost", "btn-danger", "left", "away", "off", "shut", "closed"]);
});

test("a class that is drawn, whole or put together, and a string that is no selector are left alone", () => {
  const spec = `
    // .in-a-comment
    await page.locator(".btn-primary, .btn-ghost:has-text(\\"a .b\\")").click();
    await expect(page.locator("tr.row-head >> nth=0")).toHaveClass(/(^| )open( |$)/);
    await expect(page.locator(\`.row.\${name}\`)).toHaveClass(/is-on/);
    await openTower(page, "src/cart.js", "e.g. this", "cart.js", "3.5 s", "G-0001.x");
  `;
  assert.deepEqual(missingClasses(usedClasses(spec), source), []);
  for (const text of ["cart.js", "e.g. this", "README.md", "a.b.example/x", "3.5"]) assert.deepEqual(selectorClasses(text), [], text);
});

test("every !important counts, and nothing else does", () => {
  assert.equal(countImportant("a { color: red !important; margin: 0 !important }"), 2);
  assert.equal(countImportant("a { color: red } /* important */"), 0);
});

test("an import against the direction, and what Solid 2 has no more, are found in a new folder", () => {
  assert.deepEqual(wrongUses("kit/Button.tsx", 'import { api } from "../data/api";\nimport { Trace } from "../parts/Trace";'), ["data/api", "parts/Trace"]);
  assert.deepEqual(wrongUses("rules/time.ts", 'import { t } from "../locales";'), ["locales"]);
  assert.deepEqual(wrongUses("sheets/goal/Goal.tsx", 'const Fleet = lazy(() => import("../../shell/Fleet"));'), ["shell/Fleet"]);
  assert.deepEqual(wrongUses("parts/Look.tsx", "const [a] = createResource(b);\n<div use:drag classList={{ on: a() }} />;"), ["createResource", "use:", "classList"]);
  assert.deepEqual(wrongUses("components/Old.tsx", 'import { Portal } from "solid-js/web";'), ["solid-js/web"]);
});

test("an import with the direction, and an older folder's ways, are left alone", () => {
  assert.deepEqual(wrongUses("kit/Button.tsx", 'import { Portal } from "../data/solid";\nimport { ime } from "../commands/ime";\nimport { cx } from "./cx"; // classList'), []);
  assert.deepEqual(wrongUses("data/store.ts", 'import { t } from "../lib/i18n";\nimport type { Goal } from "../gen/Goal";\nconst because = "use: this";'), []);
  assert.deepEqual(wrongUses("data/solid.ts", 'export { render } from "solid-js/web";'), []);
  assert.deepEqual(wrongUses("components/Old.tsx", 'import { api } from "../data/api";\n<div classList={{ on: true }} />;'), []);
});

const files = { "docs/a.md": "# One\n\n## 二、两件事（含 `code`）\n## Same\n## Same\n", "docs/img/x.png": "", docs: "" };
const read = (f) => files[f.replace(/\/$/, "")] ?? null;

test("a relative link to no file, or to no heading, is found", () => {
  const text = "[a](docs/b.md) [b](docs/a.md#two) ![c](docs/img/y.png) [d](#nowhere)\n\n[ref]: docs/c.md\n\n<img src=\"docs/z.png\">\n";
  assert.deepEqual(brokenLinks("README.md", text, read), ["docs/b.md", "docs/a.md#two", "docs/img/y.png", "#nowhere", "docs/c.md", "docs/z.png"]);
});

test("a link that leads somewhere, to the web, or that is code is left alone", () => {
  const text = "## 🚀 Start\n[a](docs/a.md#one) [b](docs/a.md#二两件事含-code) [c](docs/a.md#same-1) [d](#-start) [e](docs/) [f](https://x.test/y) [g](mailto:x@y.test)\n`[h](no.md)`\n```\n[i](no.md)\n```\n";
  assert.deepEqual(brokenLinks("README.md", text, read), []);
});
