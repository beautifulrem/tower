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
  await page.getByRole("textbox", { name: "Done when" }).fill("Half-cents round up");
  await button(page, /^Approve and start/).click();
  await expect.poll(() => calls(page, "ratify")).toEqual([{ id: "G-0002" }]);
  expect((await calls(page, "update_draft")).map((c) => [c.id, c.contract.done_when])).toEqual([["G-0002", "Half-cents round up"]]);
  const order = await page.evaluate(() => (window as any).__towerCalls.map(([c]: [string]) => c).filter((c: string) => ["update_draft", "ratify"].includes(c)));
  expect(order).toEqual(["update_draft", "ratify"]);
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

test("commands: Pause and Resume", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => (F.inbox = []) });
  await button(page, /^Pause/).click();
  await expect.poll(() => calls(page, "pause")).toEqual([{ id: "G-0002" }]);
  await openTower(page, "goal/G-0002", { enrich: (F) => ((F.inbox = []), setGoal(F, "G-0002", { state: "paused" })) });
  await button(page, /^Resume/).click();
  await expect.poll(() => calls(page, "resume")).toEqual([{ id: "G-0002" }]);
});

test("commands: Verify again", async ({ page }) => {
  await openTower(page, "goal/G-0001");
  await pickAction(page, "Verify again");
  await expect.poll(() => calls(page, "retry_verify")).toEqual([{ id: "G-0001" }]);
});

test("commands: a human criterion is ticked and unticked by you", async ({ page }) => {
  const human = { criterion: { id: "C9", title: "Looks right", kind: { type: "human" } }, verified: null, passed_on_base: null, observed: null };
  for (const checked of [true, false]) {
    await openTower(page, "goal/G-0001", { enrich: (F) => F["goal-G-0001"].criteria.push({ ...human, human_checked: !checked }) });
    await page.getByRole("checkbox", { name: /C9/ }).click();
    await expect.poll(() => calls(page, "human_check")).toEqual([{ id: "G-0001", criterion: "C9", checked }]);
  }
});

test("commands: the workspace opens in the editor, Terminal or Finder", async ({ page }) => {
  await openTower(page, "goal/G-0001");
  for (const item of ["Open workspace in editor", "Open workspace in Terminal", "Show workspace in Finder"]) await pickAction(page, item);
  await expect.poll(() => calls(page, "open_workspace")).toEqual(["editor", "terminal", "finder"].map((target) => ({ id: "G-0001", target })));
});

test("commands: leaving a goal's page says you have seen it", async ({ page }) => {
  await openTower(page, "goal/G-0001");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  expect(await calls(page, "mark_viewed")).toEqual([]);
  await page.keyboard.press("Meta+1");
  await expect.poll(() => calls(page, "mark_viewed")).toEqual([{ id: "G-0001" }]);
});

test("commands: Approve the change amends the contract as edited", async ({ page }) => {
  await openTower(page, "goal/G-0001");
  await pickAction(page, "Amend contract…");
  await page.getByRole("textbox", { name: "Done when" }).fill("Half-cents round up");
  await button(page, /^Approve the change/).click();
  await expect.poll(async () => (await calls(page, "amend_contract")).map((c) => [c.id, c.contract.done_when])).toEqual([["G-0001", "Half-cents round up"]]);
});

test("commands: Open in editor opens the file of the review", async ({ page }) => {
  await openTower(page, "review/G-0003");
  await pickAction(page, "Open in editor", "More file actions");
  await expect.poll(() => calls(page, "open_file")).toEqual([{ id: "G-0003", path: "src/cart.js", line: null }]);
});

test("commands: a sentence on the board starts a goal", async ({ page }) => {
  const { fixtures } = await openTower(page, "overview");
  await page.getByRole("textbox", { name: "Quick-start a goal in shop" }).fill("Round half-cents up");
  await page.keyboard.press("Enter");
  await expect.poll(() => calls(page, "quick_goal")).toEqual([{ projectId: fixtures.projects[0].id, intent: "Round half-cents up" }]);
});

test("commands: an assumption is approved or rejected, with your note", async ({ page }) => {
  const assumption = { id: "a1", goal_id: "G-0002", goal_title: "Align discount rules", kind: "assumption", title: "", subject: "Prices are in euros", body: "", options: ["Approve", "Reject"], tones: ["primary", "neutral"], allow_text: true, created_at: Date.now(), urgency: 3, snoozed_until: null };
  for (const [option, approved] of [["Approve", true], ["Reject", false]] as const) {
    await openTower(page, "inbox", { enrich: (F) => (F.inbox = [assumption]) });
    await page.getByRole("textbox").fill("only in the EU");
    await button(page, new RegExp(`^${option}`)).click();
    await expect.poll(() => calls(page, "answer_assumption")).toEqual([{ inboxId: "a1", approved, note: "only in the EU" }]);
  }
});

test("commands: Reject drops a proposal", async ({ page }) => {
  await openTower(page, "learning", { enrich: enrichConsole });
  await button(page, "Reject").first().click();
  await expect.poll(() => calls(page, "reject_proposal")).toEqual([{ id: "mp-1", reason: "" }]);
});

test("commands: the palette checks whether accepted goals are merged", async ({ page }) => {
  await openTower(page, "overview");
  await expect(page.getByRole("textbox", { name: /^Quick-start/ })).toBeVisible();
  await page.keyboard.press("Meta+k");
  await expect(page.getByRole("dialog").getByRole("combobox")).toBeFocused();
  await page.keyboard.type("accepted goals are merged");
  await page.getByRole("option", { name: "Check whether accepted goals are merged" }).click();
  await expect.poll(async () => (await calls(page, "check_integration")).length).toBe(1);
});

test("commands: a scheduled goal is added, and switched off", async ({ page }) => {
  const { fixtures } = await openTower(page, "operations", { enrich: enrichConsole });
  await page.getByRole("textbox", { name: "Scheduled goals" }).fill("Nightly audit");
  await page.getByRole("textbox", { name: "Cron (UTC)" }).fill("0 2 * * *");
  await button(page, "Add").click();
  await expect.poll(async () => (await calls(page, "create_scheduled_goal")).map(({ input: { contract_template, ...input } }) => ({ ...input, intent: contract_template.intent }))).toEqual([
    { project_id: fixtures.projects[0].id, title: "Nightly audit", cron_expr: "0 2 * * *", enabled: true, unattended_strict: true, intent: "Nightly audit" },
  ]);
  await row(page, /Weekly flaky test hunt/).getByRole("switch").click();
  await expect.poll(() => calls(page, "toggle_scheduled_goal")).toEqual([{ id: "sc-2", enabled: false }]);
});

test("commands: the merge queue is checked for conflicts, and one of its goals verified again", async ({ page }) => {
  const { fixtures } = await openTower(page, "operations", { enrich: enrichConsole });
  await button(page, "Check conflicts").click();
  await expect.poll(() => calls(page, "check_merge_queue")).toEqual([{ projectId: fixtures.projects[0].id }]);
  await row(page, /#2 G-0003/).getByRole("button", { name: "Verify again" }).click();
  await expect.poll(() => calls(page, "reverify_merge_queue_entry")).toEqual([{ goalId: "G-0003" }]);
});

test("commands: a repository is added from its folder, and its tests tried when you say so", async ({ page }) => {
  const { fixtures } = await openTower(page, "settings", { enrich: (F) => (F.pickedFolder = "/Users/you/shop") });
  await button(page, "Add repository").click();
  await expect.poll(() => calls(page, "add_project")).toEqual([{ path: "/Users/you/shop" }]);
  expect(await calls(page, "check_project")).toEqual([]);
  await page.getByRole("status").getByRole("button", { name: "Check tests on main" }).click();
  await expect.poll(() => calls(page, "check_project")).toEqual([{ id: fixtures.projects[0].id }]);
});

test("commands: the welcome page opens Pi to log in, and starts the demo", async ({ page }) => {
  await openTower(page, "overview", {
    enrich: (F) => {
      F.projects = F.goals = F.inbox = [];
      F.environment = { ...F.environment, issues: [], pi_version: "1.6.2", demo_missing: [] };
    },
  });
  await button(page, "Open Pi to log in").first().click();
  await expect.poll(async () => (await calls(page, "open_pi_login")).length).toBe(1);
  await button(page, "Try a demo goal").click();
  await expect.poll(async () => (await calls(page, "start_demo")).length).toBe(1);
});

test("commands: a project's tests are let use loopback", async ({ page }) => {
  const { fixtures } = await openTower(page, "settings");
  await page.getByRole("switch", { name: /^Open loopback for this project's tests/ }).click();
  await expect.poll(() => calls(page, "set_project_loopback")).toEqual([{ id: fixtures.projects[0].id, open: true }]);
});

test("commands: held-out drafts are asked for with the intent as written", async ({ page }) => {
  const { fixtures } = await openTower(page, "new");
  await page.getByRole("textbox", { name: "Purpose" }).fill("Round half-cents up");
  await button(page, "Generate synthetic holdout drafts").click();
  await expect.poll(() => calls(page, "generate_holdout_drafts")).toEqual([{ projectId: fixtures.projects[0].id, intent: "Round half-cents up" }]);
});
