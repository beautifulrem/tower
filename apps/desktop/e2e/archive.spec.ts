// Work you have not accepted is in no branch: archiving or cleaning it says so first (docs/03 §3.2).
import { expect, type Page, test } from "@playwright/test";

import { openTower } from "./tauri";

const LOST = "The changes of G-0002 are in no branch; cleaning up deletes them";
const sent = (page: Page, command: string) =>
  page.evaluate((command) => (window as any).__towerCalls.filter(([c]: [string]) => c === command).map(([, a]: [string, unknown]) => a), command);
const asked = (page: Page) => sent(page, "plugin:dialog|message") as Promise<{ message: string }[]>;
/** Picks `item` in the goal's "…" menu. */
const pick = async (page: Page, item: string) => {
  await page.getByRole("button", { name: "More actions" }).click();
  await expect.poll(() => page.evaluate((item) => !!(window as any).__towerMenu?.[item], item)).toBe(true);
  await page.evaluate((item) => (window as any).__towerMenu[item].onmessage("click"), item);
};
const open = (page: Page, state: string, onlyCopy?: string) =>
  openTower(page, "goal/G-0002", { enrich: (F) => void ((F["goal-G-0002"].summary.state = state), (F.goals.find((g: any) => g.id === "G-0002").state = state), (F.onlyCopy = onlyCopy)) });

test("archive-asks: a goal waiting for acceptance is archived once you were told what is lost", async ({ page }) => {
  await open(page, "in_review", LOST);
  await pick(page, "Archive");
  await expect.poll(async () => (await asked(page)).map((d) => d.message)).toEqual([LOST]);
  await expect.poll(() => sent(page, "archive"), { message: "cancelled, nothing more is sent" }).toEqual([{ id: "G-0002", unaccepted: false }]);
  await page.evaluate(() => ((window as any).__towerAsk = true));
  await pick(page, "Archive");
  await expect.poll(async () => (await sent(page, "archive")).at(-1)).toEqual({ id: "G-0002", unaccepted: true });
});

test("archive-asks: an accepted goal is archived without a question", async ({ page }) => {
  await open(page, "accepted");
  await pick(page, "Archive");
  await expect.poll(() => sent(page, "archive")).toEqual([{ id: "G-0002", unaccepted: false }]);
  await expect(page.getByText("Archived", { exact: true }).first()).toBeVisible();
  expect(await asked(page)).toEqual([]);
});

test("archive-asks: cleaning one goal's only copy says so first, and Clean all leaves it out", async ({ page }) => {
  const usage = (goal_id: string, more: object) => ({ goal_id, project_id: "p", title: goal_id, state: "archived", workspace_bytes: 4e6, verify_bytes: 0, tmp_bytes: 0, cache_bytes: 0, total_bytes: 4e6, reclaimable: false, unaccepted: false, ...more });
  await openTower(page, "operations", {
    enrich: (F) => {
      F.onlyCopy = LOST;
      F.storageInventory = { total_bytes: 8e6, reclaimable_bytes: 4e6, goals: [usage("G-0002", { unaccepted: true }), usage("G-0004", { reclaimable: true })] };
    },
  });
  await page.evaluate(() => ((window as any).__towerAsk = true));
  await page.getByRole("button", { name: /^Clean \(/ }).click();
  await expect.poll(() => sent(page, "reclaim_storage")).toEqual([{ goalIds: ["G-0004"] }]);
  await page.getByRole("row", { name: /G-0002/ }).getByRole("button", { name: "Clean" }).click();
  await expect.poll(async () => (await sent(page, "remove_workspace"))).toEqual([{ id: "G-0002", unaccepted: false }, { id: "G-0002", unaccepted: true }]);
  expect((await asked(page)).at(-1)!.message).toBe(LOST);
});
