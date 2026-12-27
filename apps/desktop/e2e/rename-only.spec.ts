import { expect, test } from "@playwright/test";

import { enrichReview } from "./rich";
import { openTower } from "./tauri";

// One file that was only renamed, or only made executable, turned the whole review into the error page.
test("rename-only: files without a changed line say what changed, and the others are there to review", async ({ page }) => {
  await openTower(page, "review/G-0003", {
    enrich: (F) => {
      enrichReview(F);
      const r = F["review-G-0003"], unit = r.units[0];
      const file = (path: string, status: string, old_path: string | null = null) => ({ path, old_path, status, additions: 0, deletions: 0, binary: false, hunks: [] });
      const added = [file("src/moved.sh", "renamed", "src/old.sh"), file("bin/run.sh", "modified")];
      r.files.unshift(...added);
      unit.files.unshift(...added.map((f) => f.path));
    },
  });
  const file = (path: string) => page.locator(`.file[data-file-path="${path}"]`);
  await expect(file("src/moved.sh").locator(".file-head")).toContainText("src/old.sh");
  await expect(file("src/moved.sh").locator("table, .file-binary")).toHaveCount(0);
  await expect(file("bin/run.sh")).toContainText("Only the permissions changed");
  await expect(page.locator(".review-diff table .ln-btn").first()).toBeVisible();
  await file("src/moved.sh").locator(".file-viewed").click();
  await expect(file("src/moved.sh").locator(".file-viewed")).toHaveText("Reviewed");
});
