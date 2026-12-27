import { expect, test } from "@playwright/test";

import { openTower } from "./tauri";

for (const [how, lines] of [["whole", 700], ["a window of its rows", 5000]] as const)
  test(`file-header-sticks: 600 lines into a file drawn ${how}, its head is still at the top, and ↑ walks no line under it`, async ({ page }) => {
    await openTower(page, "review/G-0003", {
      enrich: (F) => {
        const r = F["review-G-0003"];
        Object.assign(r.files[0], {
          status: "added",
          additions: lines,
          deletions: 0,
          hunks: [{ header: `@@ -0,0 +1,${lines} @@`, lines: Array.from({ length: lines }, (_, i) => ({ kind: "add", old_no: null, new_no: i + 1, text: `line ${i + 1}` })) }],
        });
      },
    });
    const pane = page.locator(".review-diff"), head = pane.locator(".file-head").first();
    await expect(pane.locator(".ln-btn").first()).toBeVisible();
    await pane.evaluate((el) => (el.scrollTop = 600 * el.querySelector(".ln-btn")!.closest("tr")!.getBoundingClientRect().height));
    const headAt = async () => (await head.boundingBox())!.y - (await pane.boundingBox())!.y;
    await expect.poll(headAt).toBeLessThanOrEqual(1);
    expect(await headAt()).toBeGreaterThanOrEqual(-1);

    // From a line in the middle of the pane, up past its top edge.
    const box = (await pane.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + 200);
    for (let i = 0; i < 25; i++) await page.keyboard.press("ArrowUp");
    const line = await page.evaluate(() => {
      const row = document.activeElement!.closest("tr")!;
      return { top: row.getBoundingClientRect().top, head: row.closest(".file")!.querySelector(".file-head")!.getBoundingClientRect().bottom, on: document.activeElement!.className };
    });
    expect(line.on).toContain("ln-btn");
    expect(line.top).toBeGreaterThanOrEqual(line.head - 1);
  });
