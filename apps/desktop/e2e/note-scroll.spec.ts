// A note being written in a long file survives scrolling: the rows are drawn as they come into view.
import { expect, test } from "@playwright/test";

import { openTower } from "./tauri";

test("note-survives-scroll: what you type stays, with the caret, however you scroll", async ({ page }) => {
  await openTower(page, "review/G-0003", {
    enrich: (F) => {
      const view = F["review-G-0003"];
      const lines = Array.from({ length: 500 }, (_, i) => ({ kind: "add", old_no: null, new_no: i + 1, text: `const n${i} = ${i};` }));
      view.files = [{ path: "src/long.js", old_path: null, status: "added", additions: 500, deletions: 0, binary: false, hunks: [{ header: "@@ -0,0 +1,500 @@", lines }] }];
      view.units = [{ ...view.units[0], files: ["src/long.js"], lines: 500 }];
    },
  });
  await page.getByLabel("Line 12: comment").last().click();
  const box = page.locator(".review-diff textarea");
  await box.fill("half a note");
  await box.press("ArrowLeft");
  const scroll = (by: number) => page.locator(".review-diff").evaluate(async (pane, by) => {
    pane.scrollBy({ top: by });
    await new Promise((r) => setTimeout(r, 200));
  }, by);
  for (const by of [1, 6000, -6001]) {
    await scroll(by);
    await expect(box).toBeFocused();
  }
  await expect(box).toBeInViewport();
  await page.keyboard.type("X");
  await expect(box).toHaveValue("half a notXe");
});
