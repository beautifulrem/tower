// An answer goes to the card you are looking at, once (docs/04 §4.8).
import { expect, type Page, test } from "@playwright/test";

import { openTower } from "./tauri";

/** A blocking card on a demo goal; `urgency` sorts it as the store does (the lower, the sooner). */
const card = (id: string, goal: string, urgency: number) => ({
  id,
  goal_id: goal,
  goal_title: `Goal of ${id}`,
  kind: "paused",
  title: `Card ${id}`,
  subject: `Question ${id}`,
  body: "",
  options: ["Resume", "Abandon this goal"],
  tones: ["primary", "destructive"],
  allow_text: true,
  created_at: Date.now() - 60_000,
  urgency,
  snoozed_until: null,
});
const A = card("card-a", "G-0001", 2);
const B = card("card-b", "G-0003", 1);
const C = card("card-c", "G-0003", 3);

/** The supervisor's next inbox update. */
const push = (page: Page, items: object[]) =>
  page.evaluate((items) => (window as any).__towerEmit("tower://update", { type: "inbox", items, snoozed: [] }), items);
const sent = (page: Page, command: string) =>
  page.evaluate((command) => (window as any).__towerCalls.filter(([c]: [string]) => c === command).map(([, a]: [string, unknown]) => a), command);
const answered = (page: Page) => sent(page, "answer");
/** Answers the card in front of you with its first option: the only place that knows which keys do that. */
const answer = (page: Page) => page.keyboard.press("1");
const article = (page: Page, id: string) => page.getByRole("article", { name: new RegExp(`Question ${id}`) });

test("decision-2: a more urgent card that arrives is not the one 1 and Enter answer", async ({ page }) => {
  await openTower(page, "inbox", { enrich: (F) => void (F.inbox = [A]) });
  await expect(article(page, A.id)).toBeVisible();
  await push(page, [B, A]);
  await expect(article(page, B.id)).toBeVisible();
  await answer(page);
  await page.keyboard.press("Enter");
  await expect.poll(() => answered(page)).toEqual([{ inboxId: A.id, response: "Resume", note: "" }]);
});

test("decision-2: a card that slides under a resting pointer does not take the keys", async ({ page }) => {
  await openTower(page, "inbox", { enrich: (F) => void (F.inbox = [A, C, card("card-d", "G-0003", 4)]) });
  const slot = (await article(page, C.id).boundingBox())!;
  await page.mouse.move(slot.x + slot.width / 2, slot.y + slot.height - 10, { steps: 2 });
  await expect(article(page, C.id)).toHaveClass(/focused/);
  // A goes: the cards move up, and the next one comes to lie under the pointer, which has not moved.
  await push(page, [C, card("card-d", "G-0003", 4)]);
  await expect(article(page, A.id)).toHaveCount(0);
  await expect.poll(() => page.locator('[data-decision="card-d"]').evaluate((el) => el.matches(":hover"))).toBe(true);
  await answer(page);
  await expect.poll(() => answered(page)).toEqual([{ inboxId: C.id, response: "Resume", note: "" }]);
});

const many = Array.from({ length: 8 }, (_, i) => card(`card-${i}`, "G-0001", i));

test("decision-2: J shows the card it goes to, and 1 answers that one", async ({ page }) => {
  await openTower(page, "inbox", { enrich: (F) => void (F.inbox = many) });
  const slot = (await article(page, "card-0").boundingBox())!;
  await page.mouse.move(slot.x + slot.width / 2, slot.y + 10, { steps: 2 });
  for (let i = 1; i < many.length; i++) await page.keyboard.press("j");
  await expect(article(page, "card-7")).toBeInViewport({ ratio: 1 });
  // The list went up under the pointer, which has not moved: the card there now is not the one that was picked.
  await expect.poll(() => page.locator("[data-decision]:hover").getAttribute("data-decision")).not.toBe("card-0");
  await answer(page);
  await expect.poll(() => answered(page)).toEqual([{ inboxId: "card-7", response: "Resume", note: "" }]);
});

test("decision-2: 1 shows a card that was scrolled out of sight, and answers it only then", async ({ page }) => {
  await openTower(page, "inbox", { enrich: (F) => void (F.inbox = many) });
  await expect(article(page, "card-0")).toBeInViewport();
  await page.locator(".view").evaluate((el) => el.scrollTo(0, el.scrollHeight));
  await expect(article(page, "card-0")).not.toBeInViewport();
  await page.keyboard.press("1");
  await expect(article(page, "card-0")).toBeInViewport({ ratio: 1 });
  expect(await answered(page)).toEqual([]);
  await answer(page);
  await expect.poll(() => answered(page)).toEqual([{ inboxId: "card-0", response: "Resume", note: "" }]);
});

test("decision-2: H on a goal's page puts off the card at its top, not a more urgent one that arrived", async ({ page }) => {
  await openTower(page, "goal/G-0001", { enrich: (F) => void (F.inbox = [A]) });
  await expect(article(page, A.id)).toBeVisible();
  const urgent = card("card-e", A.goal_id, 1);
  await push(page, [urgent, A]);
  await expect(article(page, urgent.id)).toBeVisible();
  await page.keyboard.press("h");
  await page.waitForFunction(() => (window as any).__towerMenu?.["Remind me in 1 hour"]);
  await page.evaluate(() => (window as any).__towerMenu["Remind me in 1 hour"].onmessage("click"));
  await expect.poll(() => sent(page, "snooze")).toEqual([{ inboxId: A.id, until: expect.any(Number) }]);
});

test("decision-3: Enter twice answers once, and the next card is not answered", async ({ page }) => {
  // A paused clock: the next card's 600 ms are stepped through, not waited out on a busy machine.
  await page.clock.install();
  await openTower(page, "inbox", { enrich: (F) => void (F.inbox = [A, C]) });
  const resume = article(page, A.id).getByRole("button", { name: /^Resume/ });
  await resume.focus();
  await page.clock.pauseAt(Date.now() + 1000);
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await expect.poll(() => answered(page)).toEqual([{ inboxId: A.id, response: "Resume", note: "" }]);
  // The supervisor takes A away: C is under the keys now, and was not looked at yet.
  await push(page, [C]);
  await page.keyboard.press("1");
  await page.keyboard.press("Enter");
  expect(await answered(page)).toHaveLength(1);
  await page.clock.runFor(600);
  await answer(page);
  await expect.poll(() => answered(page)).toHaveLength(2);
});

test("decision-4: what you wrote goes with the option you press", async ({ page }) => {
  const ci = { ...card("card-ci", "G-0001", 2), kind: "ci_failed", options: ["Send the failures to the agent", "Leave it"], tones: ["primary", "neutral"] };
  await openTower(page, "inbox", { enrich: (F) => void (F.inbox = [ci]) });
  await article(page, ci.id).locator("textarea").fill("Only the lint job matters");
  await article(page, ci.id).getByRole("button", { name: "Send the failures to the agent" }).click();
  await expect.poll(() => answered(page)).toEqual([{ inboxId: ci.id, response: "Send the failures to the agent", note: "Only the lint job matters" }]);
});
