// A snapshot nothing vouches for is not accepted, whichever way you try.
import { expect, test } from "@playwright/test";

import { openTower, settled } from "./tauri";

const sent = (page: import("@playwright/test").Page, cmd: string) => page.evaluate((cmd) => (window as any).__towerCalls.filter(([c]: [string]) => c === cmd).length, cmd);

for (const [name, change] of [
  ["never verified", (F: any) => F["goal-G-0003"].criteria.forEach((c: any) => (c.verified = null))],
  ["only an older snapshot verified", (F: any) => F["goal-G-0003"].criteria.forEach((c: any) => c.verified && (c.verified.stale = true))],
  ["details not read", (F: any) => void delete F["goal-G-0003"]],
] as const) {
  test(`accept-unverified: ${name}: the primary does nothing by click or key`, async ({ page }) => {
    await openTower(page, "review/G-0003", {
      enrich: (F) => {
        F.goals.find((g: any) => g.id === "G-0003").verified_pin = null;
        F.environment.issues = [];
        change(F);
      },
    });
    await settled(page, "review/G-0003");
    await page.keyboard.press("Meta+Shift+Enter");
    const primary = page.getByRole("dialog").locator(".panel-actions .btn-primary");
    await expect(primary).toBeDisabled();
    await primary.click({ force: true });
    await primary.focus();
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(true)))));
    expect(await sent(page, "accept")).toBe(0);
    await expect(page.getByRole("dialog").getByRole("button", { name: name === "details not read" ? "Retry" : "Verify again" })).toBeVisible();
  });
}
