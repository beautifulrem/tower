// What reaches the page without being asked for: updates from the supervisor, a notification you opened, the menu bar.
import { type Page, expect, test } from "@playwright/test";

import { calls, emit, openTower } from "./tauri";

const update = (page: Page, u: object) => emit(page, "tower://update", u);
const heading = (page: Page, name: string | RegExp) => page.getByRole("heading", { level: 1, name });

// The sentinel: were the fake backend's events to reach nobody, the cases that push one would prove nothing.
test("update-reaches-screen: a goal the supervisor renames is renamed on the page", async ({ page }) => {
  const { fixtures } = await openTower(page, "goal/G-0002");
  await expect(heading(page, "Align discount rules with the product doc")).toBeVisible();
  await update(page, { type: "goal", goal: { ...fixtures["goal-G-0002"].summary, title: "Renamed by the supervisor" } });
  await expect(heading(page, "Renamed by the supervisor")).toBeVisible();
});

test("pushes: a card that arrives and one that was put aside show where cards wait", async ({ page }) => {
  const { fixtures } = await openTower(page, "inbox", { enrich: (F) => (F.inbox = F.inbox.filter((i: any) => i.goal_id === "G-0004")) });
  const paused = fixtures.inbox[0];
  await expect(page.getByRole("article")).toHaveCount(1);
  await update(page, { type: "inbox", items: [paused, { ...paused, id: "new", goal_id: "G-0002", subject: "Which rounding rule?" }], snoozed: [] });
  await expect(page.getByRole("article", { name: /Which rounding rule/ })).toBeVisible();
  await update(page, { type: "inbox", items: [], snoozed: [{ ...paused, snoozed_until: Date.now() + 3_600_000 }] });
  await expect(page.getByRole("article")).toHaveCount(0);
  await expect(page.getByText(/^Put aside|^1 put aside/).first()).toBeVisible();
});

test("pushes: what the agent is writing appears as it comes", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => (F.inbox = []) });
  await expect(heading(page, /^Align discount rules/)).toBeVisible();
  await emit(page, "tower://menu", "goal:watch");
  await expect(page.getByRole("button", { name: /^Back to status/ })).toBeVisible();
  await update(page, { type: "stream", goal_id: "G-0002", text: "Reading the discount table" });
  await expect(page.getByText("Reading the discount table")).toBeVisible();
});

test("pushes: a project that is added or renamed shows in Settings", async ({ page }) => {
  const { fixtures } = await openTower(page, "settings");
  const [shop] = fixtures.projects;
  await expect(page.getByText(shop.root, { exact: true })).toBeVisible();
  await update(page, { type: "projects", projects: [{ ...shop, name: "corner shop" }, { ...shop, id: "p2", name: "till", root: "/Users/you/till" }] });
  await expect(page.getByText("/Users/you/till", { exact: true })).toBeVisible();
  await expect(page.getByText("corner shop", { exact: true })).toBeVisible();
});

test("pushes: a message about a goal says so, and is not repeated on that goal's page", async ({ page }) => {
  await openTower(page, "overview");
  await expect(heading(page, "Overview")).toBeVisible();
  const say = (level: string, text: string) => update(page, { type: "toast", level, text, goal_id: "G-0002" });
  await say("info", "Verification started");
  await page.getByRole("status").filter({ hasText: "Verification started" }).getByRole("button", { name: /Open|View|G-0002/ }).click();
  await expect(heading(page, /^Align discount rules/)).toBeVisible();
  await say("error", "The engine stopped");
  await update(page, { type: "toast", level: "error", text: "Another goal's engine stopped", goal_id: "G-0004" });
  await expect(page.getByRole("alert")).toHaveText(/Another goal's engine stopped/);
});

test("pushes: a notification you open takes you to what it was about", async ({ page }) => {
  await openTower(page, "overview");
  await expect(heading(page, "Overview")).toBeVisible();
  await emit(page, "tower://open", "goal/G-0002");
  await expect(heading(page, /^Align discount rules/)).toBeVisible();
  await emit(page, "tower://open", "inbox");
  await expect(heading(page, "Needs you")).toBeVisible();
  await emit(page, "tower://open", "review/G-0003");
  await expect(page.getByRole("button", { name: /^Request changes/ })).toBeVisible();
});

test("pushes: the menu bar's items that work anywhere", async ({ page }) => {
  await openTower(page, "overview", { enrich: (F) => (F.pickedFolder = "/Users/you/shop") });
  await expect(heading(page, "Overview")).toBeVisible();
  const menu = (item: string) => emit(page, "tower://menu", item);
  for (const [item, name] of [["nav:settings", "Settings"], ["nav:inbox", "Needs you"], ["nav:new", "New goal"], ["nav:back", "Needs you"], ["nav:overview", "Overview"]]) {
    await menu(item);
    await expect(heading(page, name), item).toBeVisible();
  }
  await menu("app:palette");
  await expect(page.getByRole("combobox")).toBeFocused();
  await page.keyboard.press("Escape");
  await menu("project:add");
  await expect.poll(() => calls(page, "add_project")).toEqual([{ path: "/Users/you/shop" }]);
  await menu("goal:check-integration");
  await expect.poll(async () => (await calls(page, "check_integration")).length).toBe(1);
  await menu("help:docs");
  await menu("help:issues");
  await expect.poll(async () => (await calls(page, "plugin:opener|open_url")).map((c) => c.url)).toEqual([expect.stringMatching(/\/docs$/), expect.stringMatching(/\/issues\/new$/)]);
});

test("pushes: the menu bar's items for the goal you are on", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => (F.inbox = []) });
  await expect(page.getByRole("button", { name: /^Pause/ })).toBeVisible();
  const menu = (item: string) => emit(page, "tower://menu", item);
  await menu("goal:pause");
  await expect.poll(() => calls(page, "pause")).toEqual([{ id: "G-0002" }]);
  await menu("goal:watch");
  await expect(page.getByRole("button", { name: /^Back to status/ })).toBeVisible();
  await menu("goal:amend");
  await expect(heading(page, "Amend contract G-0002")).toBeVisible();
  await openTower(page, "goal/G-0001");
  await expect(heading(page, "Fix the cart total")).toBeVisible();
  await menu("goal:review");
  await expect(page.getByRole("button", { name: /^Request changes/ })).toBeVisible();
});
