import { expect, test } from "@playwright/test";

import { openTower, settled } from "./tauri";

// WebKit began to hold the scroll position itself when something grows above it (Safari 27, macOS 27); the trace did so
// too, and one page back moved you two.
test("trace-stays: the row you read stays where it is when an earlier page comes in above it", async ({ page }) => {
  await openTower(page, "goal/G-0002", {
    enrich: (F) => {
      const note = (seq: number) => ({ seq, goal_id: "G-0002", at: 1_700_000_000_000 + seq * 20_000, source: "tower", event: { kind: "note", text: `note ${seq}`, tower: false } });
      F["trace-G-0002"] = Array.from({ length: 700 }, (_, i) => note(700 - i));
    },
  });
  await settled(page, "goal/G-0002");
  await page.keyboard.press("w");
  const scroller = page.locator(".trace-scroll");
  await expect(scroller.locator(".trace-row").last()).toContainText("note 700");
  expect(await scroller.evaluate((el) => getComputedStyle(el).overflowAnchor)).toBe("none");
  for (let turn = 0; turn < 3; turn++) {
    const moved = await scroller.evaluate(async (el) => {
      const frame = () => new Promise((r) => requestAnimationFrame(r));
      // At the very top the browser would hold on to the "earlier" button; 20 px down it is a row.
      el.scrollTop = 20;
      const top = el.getBoundingClientRect().top;
      const row = [...el.querySelectorAll<HTMLElement>(".trace-row")].find((r) => r.getBoundingClientRect().bottom > top + 1)!;
      const at = row.getBoundingClientRect().top, text = row.textContent, rows = el.querySelectorAll(".trace-row").length;
      for (let i = 0; i < 120 && el.querySelectorAll(".trace-row").length === rows && el.querySelector(".trace-row")!.textContent === text; i++) await frame();
      for (let i = 0; i < 5; i++) await frame();
      return { by: Math.abs(row.getBoundingClientRect().top - at), earlier: el.querySelector(".trace-row")!.textContent !== text, there: row.isConnected };
    });
    expect(moved.earlier, "an earlier page came in").toBe(true);
    expect(moved.there).toBe(true);
    expect(moved.by).toBeLessThan(1);
  }
});
