/**
 * Type that carries evidence: every mono text reads exactly as written (no
 * programming ligatures, no contextual alternates), and body text keeps
 * whole words at the end of a line.
 */
import { expect, test } from "@playwright/test";

import { enrichCanary } from "./rich";
import { openTower } from "./tauri";

const features = (el: Element) => {
  const s = getComputedStyle(el);
  return { family: s.fontFamily, features: s.fontFeatureSettings };
};

test("the masthead is quiet untracked meta in Chinese too (no tracked capitals anywhere), the clause titles are untracked headings; an empty state's reason has its own measure and no orphan", async ({ page }) => {
  await openTower(page, "new", { lang: "zh-CN" });
  // Wait for the real ContractEditor masthead, not the lazy-route ContractSkeleton
  // which also renders a `.contract-mast` placeholder past 150 ms.
  await expect(page.locator(".editor:not(.contract-skeleton) .contract-mast-word")).toBeVisible();
  const spacing = (sel: string) => page.locator(sel).first().evaluate((el) => (parseFloat(getComputedStyle(el).letterSpacing) || 0) / parseFloat(getComputedStyle(el).fontSize));
  expect(await spacing(".editor:not(.contract-skeleton) .contract-mast")).toBeCloseTo(0, 2);
  expect(await spacing(".clause-title")).toBeCloseTo(0, 2);
  expect(await page.locator(".editor:not(.contract-skeleton) .contract-mast").evaluate((el) => getComputedStyle(el).textTransform)).toBe("none");
  await openTower(page, "goal/G-0004", { lang: "zh-CN" });
  const body = page.locator(".goal-page .empty-body").first();
  await expect(body).toBeVisible();
  const style = await body.evaluate((el) => ({ wrap: getComputedStyle(el).textWrap ?? getComputedStyle(el).getPropertyValue("text-wrap"), max: getComputedStyle(el).maxWidth }));
  expect(style.wrap).toMatch(/pretty/);
  expect(style.max).not.toBe("none");
  // No line of the reason is a lone character or word: every line box is wider than four characters.
  const widths = await body.evaluate((el) => {
    const r = document.createRange();
    r.selectNodeContents(el);
    // One line is several boxes: a <wbr> parts them.
    const lines = new Map<number, number>();
    for (const x of r.getClientRects()) lines.set(x.bottom, (lines.get(x.bottom) ?? 0) + x.width / parseFloat(getComputedStyle(el).fontSize));
    return [...lines.values()];
  });
  for (const w of widths) expect(w).toBeGreaterThan(4);
});

test("Chinese text is measured in characters (em), not in Latin digits (ch): 28 a line under an empty state, 40 on a card", async ({ page }) => {
  const measure = (sel: string) => page.locator(sel).first().evaluate((el) => parseFloat(getComputedStyle(el).maxWidth) / parseFloat(getComputedStyle(el).fontSize));
  await openTower(page, "overview", { lang: "zh-CN", enrich: (F) => ((F.goals = []), (F.inbox = [])) });
  await expect(page.locator(".empty-body").first()).toBeVisible();
  expect(await measure(".empty-body")).toBeCloseTo(28, 1);
  // Too narrow for all of it on one line, it breaks after a clause, whichever way WebKit reads `keep-all`.
  const lines = await page.locator(".empty-body").first().evaluate((el) => {
    el.style.width = "20em";
    const out: string[] = [];
    let top = NaN;
    for (const node of el.childNodes)
      for (let i = 0; i < (node.nodeValue ?? "").length; i++) {
        const r = document.createRange();
        r.setStart(node, i);
        r.setEnd(node, i + 1);
        const at = [...r.getClientRects()].at(-1)!.top;
        if (Math.abs(at - top) > 4 || !out.length) out.push("");
        top = at;
        out[out.length - 1] += node.nodeValue![i];
      }
    return out;
  });
  expect(lines.length).toBeGreaterThan(1);
  for (const line of lines.slice(0, -1)) expect(line).toMatch(/[，；：、。 ]$/);
  await openTower(page, "inbox", { lang: "zh-CN" });
  await expect(page.locator(".decision-body").first()).toBeVisible();
  expect(await measure(".decision-body")).toBeCloseTo(40, 1);
  // English keeps its 72ch: the width of 72 digits in the body's own font.
  await openTower(page, "inbox", { lang: "en" });
  const body = page.locator(".decision-body").first();
  await expect(body).toBeVisible();
  const [max, zeros] = await body.evaluate((el) => {
    const probe = document.createElement("span");
    probe.textContent = "0".repeat(72);
    el.appendChild(probe);
    const w = probe.getBoundingClientRect().width;
    probe.remove();
    return [parseFloat(getComputedStyle(el).maxWidth), w];
  });
  expect(Math.abs(max - zeros) / zeros).toBeLessThan(0.02);
});

test("mono text has no ligatures: a sentinel's evidence, a command, an id, a key cap", async ({ page }) => {
  await openTower(page, "goal/G-0001", { enrich: enrichCanary });
  const evidence = page.locator(".sentinel-machine").filter({ hasText: "assert.strictEqual = (a, b) => (a === 10.02" }).first();
  await expect(evidence).toBeVisible();
  for (const el of [evidence, page.locator(".goal-page .criterion-cmd").first(), page.locator(".goal-sub .code-val").first(), page.locator(".kbd").first()]) {
    const f = await el.evaluate(features);
    expect(f.family).toMatch(/JetBrains Mono/);
    expect(f.features).toContain('"liga" 0');
    expect(f.features).toContain('"calt" 0');
  }
  // The UI font keeps its own features (Inter's contextual alternates and the single-storey a).
  expect((await page.locator(".goal-title").evaluate(features)).features).toContain('"calt"');
  expect((await page.locator(".goal-title").evaluate(features)).features).not.toContain('"calt" 0');
});
