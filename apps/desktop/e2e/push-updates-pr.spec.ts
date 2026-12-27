import { expect, test } from "@playwright/test";

import { openTower } from "./tauri";

// A pull request that is open already takes the push: opening a second one from the same branch fails.
for (const [state, button, says, openPr] of [
  ["open", "Push to update the PR", "Push tower/g-0004 to PR #42? A push cannot be undone.", false],
  ["closed", "Push and open PR", "Push tower/g-0004 to origin and open a PR? A push cannot be undone.", true],
] as const)
  test(`push-updates-pr: with a pull request that is ${state}, the dialog says where the push goes and the push does that`, async ({ page }) => {
    await openTower(page, "goal/G-0002", {
      enrich: (F) => {
        const pr = { url: "https://github.com/acme/shop/pull/42", status: { state, passed: 1, failed: 0, pending: 0, failing: [] } };
        for (const g of [F["goal-G-0002"].summary, F.goals.find((g: any) => g.id === "G-0002")]) Object.assign(g, { state: "accepted", branch: "tower/g-0004", pr });
      },
    });
    await page.evaluate(() => ((window as any).__towerAsk = true));
    await page.getByRole("button", { name: button, exact: true }).click();
    const calls = (command: string) => page.evaluate((c) => (window as any).__towerCalls.filter(([n]: [string]) => n === c).map(([, a]: [string, unknown]) => a), command);
    await expect.poll(() => calls("push")).toEqual([{ id: "G-0002", openPr }]);
    expect((await calls("plugin:dialog|message")).map((d: any) => d.message)).toEqual([says]);
  });
