/** The goal page's acceptance list (docs/redesign/4-pages.md), by its numbers. */
import { expect, test } from "@playwright/test";

import { detailMoved, openTower, settled } from "./tauri";

test("goal-4: a refresh moves nothing you opened, scrolled to or selected", async ({ page }) => {
  await openTower(page, "goal/G-0003", {
    enrich: (F) => (F["goal-G-0003"].criteria[1].verified.output_tail = Array.from({ length: 200 }, (_, i) => `line ${i + 1} of what C2 wrote`).join("\n")),
  });
  await settled(page, "goal/G-0003");
  const c2 = page.locator(".criterion").nth(1);
  await c2.getByRole("button", { name: /passed/ }).click();
  const output = c2.locator(".output-tail");
  await expect(output).toBeVisible();
  const read = () =>
    output.evaluate((el) => ({
      inside: el.scrollTop,
      page: [...document.querySelectorAll("*")].filter((e) => e !== el && e.scrollTop > 0).map((e) => [e.className, e.scrollTop]),
      selected: getSelection()!.toString(),
      same: el === (window as any).__output,
    }));
  await output.evaluate((el) => {
    (window as any).__output = el;
    el.scrollIntoView({ block: "center" });
    el.scrollTop = (el.scrollHeight - el.clientHeight) / 2;
    const text = el.firstChild as Text;
    const from = text.data.indexOf("line 100 ");
    getSelection()!.setBaseAndExtent(text, from, text, text.data.indexOf("\nline 103 "));
  });
  const before = await read();
  expect(before.inside + before.page.reduce((n, [, top]) => n + Number(top), 0)).toBeGreaterThan(0);
  expect(before.selected.split("\n")).toHaveLength(3);
  expect(before.same).toBe(true);

  // The refresh lands: the contract's version, which it changes, is written.
  await page.evaluate(() => ((window as any).__towerFixtures["goal-G-0003"].contract.version = 7));
  await detailMoved(page, "G-0003");
  await expect(page.locator(".goal-identity")).toContainText("Contract v7");
  expect(await read()).toEqual(before);
});
