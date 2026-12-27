import { expect, test } from "@playwright/test";

import { enrichReview } from "./rich";
import { openTower } from "./tauri";

// A range that cannot be compared was replaced by all changes, under the name of the range you had asked for.
test("compare-fails: a range that cannot be compared says why, and offers all changes instead", async ({ page }) => {
  const why = "c20e61b is gone, so nothing can be compared with it";
  await openTower(page, "review/G-0003", {
    enrich: (F) => {
      enrichReview(F);
      F.compareError = why;
      const r = F["review-G-0003"];
      r.snapshots = [
        { rev: r.base_commit, kind: "base", label: "base", run_no: null, at: null },
        { rev: "1111111111111111111111111111111111111111", kind: "run_start", label: "R-01", run_no: 1, at: null },
        { rev: r.pin, kind: "pin", label: "Current", run_no: null, at: null },
      ];
    },
  });
  const diff = page.locator(".review-diff table").first();
  await expect(diff).toBeVisible();
  await page.getByRole("tab", { name: "Compare runs" }).click();
  await expect(page.getByText(why)).toBeVisible();
  await expect(diff).toHaveCount(0);

  await page.getByRole("button", { name: "All changes" }).click();
  await expect(diff).toBeVisible();
  await expect(page.getByText(why)).toHaveCount(0);
  await expect(page.getByRole("tab", { name: "All changes" })).toHaveAttribute("aria-selected", "true");
});
