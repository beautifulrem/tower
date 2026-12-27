// What each action sends to the supervisor. Elements are found by role and name, so a page that is redrawn keeps these
// assertions and changes at most how it is walked.
import { type Page, expect, test } from "@playwright/test";

import { enrichConsole, enrichRollback } from "./rich";
import { calls, openTower, pickAction, sayYes } from "./tauri";

type World = Record<string, any>;
/** The goal as the list and as its own page have it. */
const setGoal = (F: World, id: string, over: object) => {
  for (const g of [F.goals.find((g: any) => g.id === id), F[`goal-${id}`].summary]) Object.assign(g, over);
};
const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const row = (page: Page, name: string | RegExp) => page.getByRole("row", { name });

/** `act` asks first: cancelled, nothing is sent; confirmed, `once` is. */
async function asksFirst(page: Page, act: () => Promise<void>, sent: () => Promise<any[]>, once: object) {
  await act();
  await expect.poll(async () => (await calls(page, "plugin:dialog|message")).length, { message: "it asks" }).toBe(1);
  expect(await sent(), "cancelled").toEqual([]);
  await sayYes(page);
  await act();
  await expect.poll(sent).toEqual([once]);
}

test("commands: Approve and start saves the draft, then ratifies it", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => setGoal(F, "G-0002", { state: "draft" }) });
  await button(page, "Edit contract").click();
  await button(page, /^Approve and start/).click();
  await expect.poll(() => calls(page, "ratify")).toEqual([{ id: "G-0002" }]);
  expect((await calls(page, "update_draft")).map((c) => c.id)).toEqual(["G-0002"]);
});

test("commands: Abandon asks, then gives the goal up", async ({ page }) => {
  await openTower(page, "goal/G-0002");
  await asksFirst(page, () => pickAction(page, "Abandon this goal…"), () => calls(page, "abandon"), { id: "G-0002" });
});

test("commands: Archive puts an accepted goal away", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => setGoal(F, "G-0002", { state: "accepted" }) });
  await pickAction(page, "Archive");
  await expect.poll(() => calls(page, "archive")).toEqual([{ id: "G-0002", unaccepted: false }]);
});

test("commands: Push and open PR asks, then pushes the branch", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => setGoal(F, "G-0002", { state: "accepted", branch: "tower/g-0002", pr: null }) });
  await asksFirst(page, () => button(page, "Push and open PR").click(), () => calls(page, "push"), { id: "G-0002", openPr: true });
});

test("commands: Roll back to here asks, then names the run", async ({ page }) => {
  await openTower(page, "goal/G-0003");
  await asksFirst(page, () => page.getByLabel(/^R-02 /).getByRole("button", { name: /^Roll back to here/ }).click(), () => calls(page, "rollback"), { id: "G-0003", runNo: 2 });
});

test("commands: Undo rollback", async ({ page }) => {
  await openTower(page, "goal/G-0004", { enrich: enrichRollback });
  await button(page, "Undo rollback").click();
  await expect.poll(() => calls(page, "undo_rollback")).toEqual([{ id: "G-0004" }]);
});

test("commands: Revert hunk asks, then names the file and the hunk", async ({ page }) => {
  await openTower(page, "review/G-0003");
  await asksFirst(page, () => button(page, "Revert hunk").first().click(), () => calls(page, "revert_hunk"), { id: "G-0003", path: "src/cart.js", hunk: 0 });
});

test("commands: Delete workspace asks, then deletes it", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => setGoal(F, "G-0002", { state: "abandoned" }) });
  await asksFirst(page, () => pickAction(page, "Delete workspace…"), () => calls(page, "remove_workspace"), { id: "G-0002", unaccepted: false });
});

test("commands: removing a project asks, then removes that one", async ({ page }) => {
  const { fixtures } = await openTower(page, "settings");
  await asksFirst(page, () => page.getByRole("button", { name: "Remove", exact: true }).click(), () => calls(page, "remove_project"), { id: fixtures.projects[0].id });
});

test("commands: the merge queue takes a goal, moves it and lets it go", async ({ page }) => {
  const { fixtures } = await openTower(page, "operations", { enrich: (F) => (enrichConsole(F), setGoal(F, "G-0002", { state: "accepted" })) });
  await button(page, "+ G-0002").click();
  await expect.poll(() => calls(page, "enqueue_merge")).toEqual([{ goalId: "G-0002" }]);
  await row(page, /#2 G-0003/).getByRole("button", { name: "Move up" }).click();
  await expect.poll(() => calls(page, "reorder_merge_queue")).toEqual([{ projectId: fixtures.projects[0].id, goalIds: ["G-0003", "G-0001"] }]);
  await row(page, /#1 G-0001/).getByRole("button", { name: "Remove" }).click();
  await expect.poll(() => calls(page, "remove_from_merge_queue")).toEqual([{ goalId: "G-0001" }]);
});

test("commands: Install & restart installs the update that was found", async ({ page }) => {
  await openTower(page, "settings", { enrich: (F) => (F.updateCheck = { configured: true, available: true, current_version: "0.1.0", latest_version: "0.2.0", notes: null, error: null }) });
  await button(page, "Check for updates").click();
  expect(await calls(page, "install_update")).toEqual([]);
  await button(page, "Install & restart").click();
  await expect.poll(async () => (await calls(page, "install_update")).length).toBe(1);
});
