// The keys of docs/16 §16.3 that no other spec presses.
import { type Page, expect, test } from "@playwright/test";

import { answer, markViewed, openSelected, toNeedsYou, toQuickStart, unfold } from "./keys";
import { enrichLook, enrichReview } from "./rich";
import { calls, openTower } from "./tauri";

type World = Record<string, any>;
/** The page you are on, by its heading. */
const at = (page: Page, name: string | RegExp) => expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
const press = (page: Page, ...keys: string[]) => keys.reduce((p, key) => p.then(() => page.keyboard.press(key)), Promise.resolve());

const card = (id: string, goal: string, over: object = {}) => ({
  id, goal_id: goal, goal_title: `Goal of ${id}`, kind: "paused", title: "", subject: `Question ${id}`, body: "", options: ["Continue", "Abandon this goal"], tones: ["primary", "destructive"], allow_text: true, created_at: Date.now() - 60_000, urgency: 1, snoozed_until: null, ...over,
});
const three = (F: World) => void (F.inbox = [card("a", "G-0001"), card("b", "G-0002"), card("c", "G-0003")]);

test("keys, anywhere: N, G and ⌘⌥↓, ⌘1 to ⌘4", async ({ page }) => {
  await openTower(page, "overview", { enrich: three });
  await at(page, "Overview");
  await press(page, "n");
  await at(page, "New goal");
  await press(page, "Meta+3");
  await at(page, "Learning");
  await press(page, "Meta+4");
  await at(page, "Operations");
  await toNeedsYou(page);
  await at(page, "Needs you");
  await press(page, "Meta+1");
  await at(page, "Overview");
  // The next goal that needs you: each press goes one further.
  await press(page, "g");
  await at(page, "Fix the cart total");
  await press(page, "Meta+Alt+ArrowDown");
  await at(page, "Align discount rules with the product doc");
});

test("keys, on the board: ↓ and ↑ move, a digit answers the open card, / goes to the quick start", async ({ page }) => {
  await openTower(page, "overview", { enrich: three });
  const line = (id: string) => page.getByRole("button", { name: new RegExp(`Question ${id}`) });
  await expect(line("a")).toBeVisible();
  await press(page, "ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp");
  await expect(line("b")).toBeFocused();
  await unfold(page);
  await expect(page.getByRole("article", { name: /Question b/ })).toBeVisible();
  await answer(page);
  await expect.poll(() => calls(page, "answer")).toEqual([{ inboxId: "b", response: "Continue", note: "" }]);
  await press(page, "Escape");
  await toQuickStart(page);
  await expect(page.getByRole("textbox", { name: /^Quick-start/ })).toBeFocused();
});

test("keys, in the peek: P pauses", async ({ page }) => {
  await openTower(page, "overview");
  await page.getByRole("main").getByRole("button", { name: /^Align discount rules/ }).focus();
  await press(page, "Space");
  await expect(page.getByRole("dialog")).toBeVisible();
  await press(page, "p");
  await expect.poll(() => calls(page, "pause")).toEqual([{ id: "G-0002" }]);
});

test("keys, where cards wait: K, ↓ and ↑ move, a digit answers, H puts aside, ↩ opens the goal", async ({ page }) => {
  await openTower(page, "inbox", { enrich: three });
  const article = (id: string) => page.getByRole("article", { name: new RegExp(`Question ${id}`) });
  await expect(article("a")).toBeVisible();
  await expect(article("a")).toBeFocused();
  await press(page, "ArrowDown", "ArrowDown", "k");
  await expect(article("b")).toBeFocused();
  await press(page, "ArrowDown", "ArrowUp");
  await expect(article("b")).toBeFocused();
  await answer(page);
  await expect.poll(() => calls(page, "answer")).toEqual([{ inboxId: "b", response: "Continue", note: "" }]);
  await press(page, "h");
  await expect.poll(() => page.evaluate(() => !!(window as any).__towerMenu?.["Remind me in 1 hour"])).toBe(true);
  await page.evaluate(() => (window as any).__towerMenu["Remind me in 1 hour"].onmessage("click"));
  await expect.poll(async () => (await calls(page, "snooze")).map((c) => c.inboxId)).toEqual(["b"]);
  await openSelected(page);
  await at(page, "Align discount rules with the product doc");
});

test("keys, where cards wait: R reviews a goal that is ready", async ({ page }) => {
  await openTower(page, "inbox", { enrich: (F) => (F.inbox = F.inbox.filter((i: any) => i.goal_id === "G-0001")) });
  await expect(page.getByRole("article")).toBeVisible();
  await press(page, "r");
  await expect(page.getByRole("button", { name: /^Request changes/ })).toBeVisible();
});

test("keys, on a goal's page: P pauses a goal that runs and resumes one that is paused", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => (F.inbox = []) });
  await expect(page.getByRole("button", { name: /^Pause/ })).toBeVisible();
  await press(page, "p");
  await expect.poll(() => calls(page, "pause")).toEqual([{ id: "G-0002" }]);
  await openTower(page, "goal/G-0004", { enrich: (F) => (F.inbox = []) });
  await expect(page.getByRole("button", { name: /^Resume/ })).toBeVisible();
  await press(page, "p");
  await expect.poll(() => calls(page, "resume")).toEqual([{ id: "G-0004" }]);
});

test("keys, in a review: J and K go through the units, V marks one viewed and goes on", async ({ page }) => {
  await openTower(page, "review/G-0003", { enrich: enrichReview });
  const unit = (name: RegExp) => page.getByRole("treeitem", { name });
  const [first, second] = [unit(/^test\/ 1 file/), unit(/^src\/ 2 files/)];
  await expect(first).toHaveAttribute("aria-current", "true");
  await press(page, "j");
  await expect(second).toHaveAttribute("aria-current", "true");
  await press(page, "k");
  await expect(first).toHaveAttribute("aria-current", "true");
  await markViewed(page);
  await expect(second).toHaveAttribute("aria-current", "true");
  await expect(first.getByRole("img", { name: "Viewed" })).toBeVisible();
  await expect(second.getByRole("img", { name: "Viewed" })).toHaveCount(0);
});

test("keys, in a review: ⌘↩ sends what you wrote back to the agent", async ({ page }) => {
  await openTower(page, "review/G-0003");
  await page.getByRole("button", { name: /^Request changes/ }).click();
  await page.getByRole("textbox", { name: /^Overall comments/ }).fill("Round half-cents up");
  await press(page, "Meta+Enter");
  await expect.poll(() => calls(page, "request_changes")).toEqual([{ id: "G-0003", summary: "Round half-cents up", comments: [] }]);
});

test("keys, between two pictures: 2 lays one over the other, ← shows less of it, 1 puts them side by side", async ({ page }) => {
  await openTower(page, "goal/G-0001", { enrich: enrichLook });
  await page.getByRole("button", { name: /After/ }).click();
  const mode = (name: string) => page.getByRole("tab", { name, exact: true });
  await expect(mode("Overlay")).toBeEnabled();
  await press(page, "2");
  await expect(mode("Overlay")).toHaveAttribute("aria-selected", "true");
  await press(page, "ArrowLeft");
  await expect(page.getByRole("slider", { name: "Overlay" })).toHaveValue("45");
  await press(page, "1");
  await expect(mode("Side by side")).toHaveAttribute("aria-selected", "true");
});

test("keys, in the palette and the file jump: ↓ and ↑ choose, ↩ takes", async ({ page }) => {
  const chosen = () => page.getByRole("option", { selected: true });
  await openTower(page, "review/G-0003", { enrich: enrichReview });
  await expect(page.getByRole("treeitem").first()).toBeVisible();
  for (const open of ["Meta+k", "Meta+p"]) {
    await press(page, open);
    await expect(page.getByRole("option").nth(2)).toBeVisible();
    const names = await page.getByRole("option").allTextContents();
    await press(page, "ArrowDown", "ArrowDown", "ArrowUp");
    await expect(chosen()).toHaveText(names[1]);
    if (open === "Meta+k") await press(page, "Escape");
  }
  const file = /[^/]+\.js/.exec((await chosen().textContent())!)![0];
  await press(page, "Enter");
  await expect(page.getByRole("option")).toHaveCount(0);
  await expect(page.getByRole("region", { name: new RegExp(`${file}$`) })).toBeInViewport();
});

test("keys, steering: ⌘↩ sends now, ⌘⌥↩ after this turn", async ({ page }) => {
  await openTower(page, "goal/G-0002", { enrich: (F) => (F.inbox = []) });
  const box = page.getByRole("textbox", { name: "Steering directive" });
  await box.fill("Look at the cart first");
  await press(page, "Meta+Enter");
  await expect.poll(() => calls(page, "steer")).toEqual([{ id: "G-0002", text: "Look at the cart first" }]);
  await box.fill("Then the discounts");
  await press(page, "Meta+Alt+Enter");
  await expect.poll(async () => (await calls(page, "steer")).slice(1)).toEqual([{ id: "G-0002", text: "Then the discounts", queue: true }]);
});
