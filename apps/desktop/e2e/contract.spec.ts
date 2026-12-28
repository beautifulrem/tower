/**
 * A look criterion's steps before the picture are part of the contract:
 * written as numbered lines in the editor, counted and listed on the goal
 * page. Nothing a goal will do is invisible on either.
 */
import { expect, test } from "@playwright/test";

import { enrichLook } from "./rich";
import { criterion, openTower, settled } from "./tauri";

test("in the editor a look criterion takes steps line by line: Enter opens the next, ⌫ on an empty one closes it, a refused line is marked", async ({ page }) => {
  await openTower(page, "new");
  await page.getByRole("button", { name: "Look" }).click();
  const steps = page.locator(".look-steps");
  await expect(steps).toContainText("Before the picture: click, type, press, wait, wait for");
  await steps.getByRole("button", { name: "Step" }).click();
  const first = page.getByLabel(/C\d+ step 1$/);
  await expect(first).toBeFocused();
  // An example reads as one: "e.g." before it, never a step that looks already written.
  await expect(first).toHaveAttribute("placeholder", "e.g. click #buy");
  await page.keyboard.type("click #buy");
  await page.keyboard.press("Enter");
  const second = page.getByLabel(/C\d+ step 2$/);
  await expect(second).toBeFocused();
  // With lines in the list, the verbs stay in view as its head.
  await expect(steps.locator(".look-steps-verbs")).toContainText("wait for");
  await page.keyboard.type("drag #a #b");
  await expect(second).toHaveAttribute("aria-invalid", "true");
  // The line says why, under itself, and the field points at that sentence for a screen reader.
  const why = steps.locator(".look-step-why");
  await expect(why).toHaveText("Start with a verb Tower knows: click, type, press, wait or wait for");
  await expect(second).toHaveAttribute("aria-describedby", (await why.getAttribute("id"))!);
  await second.fill("click");
  await expect(why).toHaveText(/click needs what to click/);
  await second.fill("click #pay");
  await expect(why).toHaveCount(0);
  await second.fill("drag #a #b");
  await expect(steps.locator(".look-step-no")).toHaveText(["01", "02"]);
  // Mono, without ligatures: a selector reads as typed.
  expect(await second.evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(/JetBrains Mono/);
  await second.fill("");
  await page.keyboard.press("Backspace");
  await expect(page.getByLabel(/C\d+ step 2$/)).toHaveCount(0);
  await expect(first).toBeFocused();
});

test("on the goal page a look criterion with steps says how many, and lists them numbered on a click", async ({ page }) => {
  await openTower(page, "goal/G-0001", {
    enrich: (F) => {
      enrichLook(F);
      const c4 = F["goal-G-0001"].criteria.find((c: { criterion: { id: string } }) => c.criterion.id === "C4");
      c4.criterion.kind.steps = ["click #buy", "type #qty 2", "wait for .total"];
    },
  });
  // By the id cell itself: a text filter is case-insensitive and also matched a pin such as @115c435.
  const row = page.locator(".goal-page .criterion").filter({ has: page.locator(".num", { hasText: /^C4$/ }) }).first();
  const toggle = row.getByRole("button", { name: "3 steps" });
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(row.locator(".look-step-list-read .look-step")).toHaveText(["01click #buy", "02type #qty 2", "03wait for .total"]);
});

test("a slow first open of the editor shows the contract's skeleton, past 150 ms, never a blank page", async ({ page }) => {
  // Hold the editor's code back, as a cold start on a busy machine does, until the skeleton has been read.
  let arrive = () => {};
  const held = new Promise<void>((r) => (arrive = r));
  await page.route(/views\/ContractEditor/, async (route) => {
    await held;
    await route.continue();
  });
  await openTower(page, "overview");
  await page.locator(".overview").waitFor();
  await page.keyboard.press("Meta+n");
  const skeleton = page.locator(".contract-skeleton");
  await expect(skeleton).toBeVisible();
  await expect(skeleton).toHaveAttribute("role", "status");
  // Its clause heads stand where the editor's will, numbered as they are.
  await expect(skeleton.locator(".clause-no")).toHaveText(["01", "02", "03"]);
  // It waits before it is seen, and the wait is a delay, not a fade.
  expect(await skeleton.evaluate((el) => [getComputedStyle(el).animationDelay, getComputedStyle(el).animationDuration])).toEqual(["0.15s", "0s"]);
  arrive();
  await expect(page.locator(".editor .contract-mast-word")).toBeVisible();
  await expect(skeleton).toHaveCount(0);
});

test("an unsaved contract is not lost to a key or a click away: Tower asks first, and stays unless you discard it", async ({ page }) => {
  await openTower(page, "new");
  const intent = page.locator(".field-intent textarea");
  await intent.fill("Make the cart survive a double click");
  const asked = () => page.evaluate(() => (window as any).__towerCalls.filter(([c]: [string]) => c === "plugin:dialog|message").length);
  // ⌘1, ⌘[, Esc out of the field and the sidebar: each asks, and "no" keeps the editor with your words.
  await page.keyboard.press("Meta+1");
  await expect.poll(asked).toBe(1);
  await page.keyboard.press("Meta+[");
  await expect.poll(asked).toBe(2);
  await intent.blur();
  await page.keyboard.press("Escape");
  await expect.poll(asked).toBe(3);
  await page.locator(".sidebar .side-top .side-row").nth(1).click();
  await expect.poll(asked).toBe(4);
  await expect(intent).toHaveValue("Make the cart survive a double click");
  // Saying yes leaves.
  await page.evaluate(() => ((window as any).__towerAsk = true));
  await page.keyboard.press("Meta+1");
  await expect(page.locator(".view .overview")).toBeVisible();
});

test("words carried in from the board count as unsaved: leaving asks", async ({ page }) => {
  await page.addInitScript(() => sessionStorage.setItem("tower.draftIntent", "Make the cart survive a double click"));
  await openTower(page, "new");
  await expect(page.locator(".field-intent textarea")).toHaveValue("Make the cart survive a double click");
  await page.keyboard.press("Meta+1");
  await expect.poll(() => page.evaluate(() => (window as any).__towerCalls.filter(([c]: [string]) => c === "plugin:dialog|message").length)).toBe(1);
  await expect(page.locator(".field-intent textarea")).toBeVisible();
});

test("a contract left as it opened leaves without a question", async ({ page }) => {
  await openTower(page, "new");
  await expect(page.locator(".field-intent textarea")).toBeVisible();
  await page.keyboard.press("Meta+1");
  await expect(page.locator(".view .overview")).toBeVisible();
  expect(await page.evaluate(() => (window as any).__towerCalls.filter(([c]: [string]) => c === "plugin:dialog|message").length)).toBe(0);
});

// Review 7, P3-04: the clause numbers follow the reading order. Beside the form the schedule (engine, budget) is read
// alongside 01, so it goes unnumbered there; folded under the form it reads after 03 and numbers on, 04 and 05.
test("the contract's clauses are numbered in the order they are read, at both layouts", async ({ page }) => {
  for (const [w, nums] of [[1440, ["01", "02", "03"]], [1100, ["01", "02", "03", "04", "05"]]] as const) {
    await page.goto("about:blank");
    await page.setViewportSize({ width: w, height: 900 });
    await openTower(page, "new");
    await settled(page, "new");
    const shown = await page.locator(".editor .clause-no").evaluateAll((els) => els.filter((e) => e.getClientRects().length).map((e) => e.textContent!.trim()));
    expect(shown, `at ${w}`).toEqual(nums);
  }
});

// Review 7, P3-04 residue (D92): the engine clause was open on every new goal. It is folded to one line that still says
// what is set — the engine, the sandbox, the network and the autonomy — and opens on a click.
for (const w of [1440, 1100])
  test(`the engine clause opens folded to what is set, each setting whole, and unfolds on a click (${w})`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: 900 });
    await openTower(page, "new");
    await settled(page, "new");
    const fold = page.locator(".editor details.clause-fold");
    await expect(fold).not.toHaveAttribute("open");
    const summary = fold.locator("summary.clause-summary");
    await expect(summary).toBeVisible();
    const line = await summary.innerText();
    for (const said of ["Pi", "Default OS Sandbox", "No network", "Autonomy"]) expect(line).toContain(said);
    // Each setting whole, never broken inside itself; the side column (under 300 px) takes them on two lines at most,
    // a wrapped line starting under the first setting, not under the chevron.
    const items = await summary.locator(".clause-summary-items > span").evaluateAll((els) =>
      els.map((e) => ({ text: e.textContent, lines: e.getClientRects().length, left: Math.round(e.getBoundingClientRect().left), top: Math.round(e.getBoundingClientRect().top) })),
    );
    for (const i of items) expect(i.lines, `"${i.text}" whole`).toBe(1);
    expect(new Set(items.map((i) => i.top)).size).toBeLessThanOrEqual(2);
    const firstOfLines = items.filter((i, n) => n === 0 || i.top !== items[n - 1].top);
    for (const i of firstOfLines) expect(i.left, `"${i.text}" hangs under the first setting`).toBe(items[0].left);
    await expect(fold.getByText("Engine", { exact: true })).toBeHidden();
    await summary.click();
    await expect(fold).toHaveAttribute("open", "");
    await expect(fold.getByText("Engine", { exact: true })).toBeVisible();
  });

// Review 9, R9-P3-05: amending a contract, the engine clause summary names every setting that has been set away from
// the defaults — a thinking level, an escalation model, ports on this Mac, an open loopback — and opens expanded by
// default so amendments expose engine, sandbox, network, and autonomy settings immediately.
for (const [lang, said] of [
  ["en", ["Thinking level high", "Escalates to anthropic/claude-opus-4", "Ports 5432, 6379", "Loopback open"]],
  ["zh-CN", ["思考强度 high", "升级到 anthropic/claude-opus-4", "端口 5432, 6379", "本机回环已放开"]],
] as const)
  test(`amending a contract, the engine clause opens expanded and its summary names every setting that is not the default (${lang})`, async ({ page }) => {
    await openTower(page, "goal/G-0001", {
      lang,
      enrich: (F) => {
        Object.assign(F["goal-G-0001"].contract, { thinking: "high", escalation_model: "anthropic/claude-opus-4", network: false, ports: [5432, 6379], loopback_open: true });
      },
    });
    await settled(page, "goal/G-0001");
    await page.keyboard.press("Shift+E");
    const fold = page.locator(".editor details.clause-fold");
    const summary = fold.locator("summary.clause-summary");
    await expect(summary).toBeVisible();
    await expect(fold).toHaveAttribute("open", "");
    const items = await summary.locator(".clause-summary-items > span").evaluateAll((els) => els.map((e) => ({ text: e.textContent!.replace(/\s+/g, " ").trim(), lines: e.getClientRects().length })));
    for (const s of said) expect(items.map((i) => i.text)).toContain(s);
    for (const i of items) expect(i.lines, `"${i.text}" whole`).toBe(1);
  });

test("a new contract at its defaults names no thinking level, escalation, ports or loopback on its folded line", async ({ page }) => {
  await openTower(page, "new");
  await settled(page, "new");
  const line = await page.locator(".editor summary.clause-summary").innerText();
  for (const s of ["Thinking", "Escalates", "Ports", "Loopback"]) expect(line).not.toContain(s);
});

// Review 9, R9-P3-07: the budget's "$" stood on its digits. The field's unit borrowed the review sidebar's `.unit` row
// class, whose 8px padding pushed every unit inward. A unit sits in the field's padding, clear of the text, on either side.
// (Review 10: the English settings page has no field with a unit, so that case checked nothing; the Chinese one has "个".
// Each case now has to find a unit to check.)
for (const [route, lang] of [["new", "en"], ["new", "zh-CN"], ["settings", "zh-CN"]] as const)
  test(`a field's unit stays clear of the value it measures (${route}, ${lang})`, async ({ page }) => {
    await openTower(page, route, { lang });
    await settled(page, route);
    const shown = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>(".unit-wrap")].filter((w) => w.offsetParent).length);
    expect(shown, "fields with a unit on the page").toBeGreaterThan(0);
    const clash = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>(".unit-wrap")]
        .filter((w) => w.offsetParent)
        .flatMap((w) => {
          const input = w.querySelector("input")!;
          const unit = w.querySelector<HTMLElement>(".field-unit");
          if (!unit) return [`${w.className}: no unit`];
          const cs = getComputedStyle(input);
          const r = input.getBoundingClientRect();
          // Where the text may run: inside the border and the padding.
          const textL = r.left + parseFloat(cs.borderLeftWidth) + parseFloat(cs.paddingLeft);
          const textR = r.right - parseFloat(cs.borderRightWidth) - parseFloat(cs.paddingRight);
          const range = document.createRange();
          range.selectNodeContents(unit);
          const u = range.getBoundingClientRect();
          return u.right <= textL + 0.5 || u.left >= textR - 0.5 ? [] : [`"${unit.textContent}" ${Math.round(u.left)}..${Math.round(u.right)} over text ${Math.round(textL)}..${Math.round(textR)}`];
        }),
    );
    expect(clash).toEqual([]);
  });

// A box with one entry per line threw away each space and new line as it was typed.
test("contract-2: a list takes spaces and new lines, and ⌘↩ from inside it sends its last line", async ({ page }) => {
  await openTower(page, "new");
  await page.getByRole("textbox").first().fill("Tidy the notes");
  const box = page.getByLabel("May change");
  await box.click();
  await page.keyboard.type("src/**\nmy notes/** ");
  await expect(box).toHaveValue("src/**\nmy notes/** ");
  await page.keyboard.press("Meta+Enter");
  const sent = () => page.evaluate(() => (window as any).__towerCalls.filter(([c]: [string]) => c === "create_goal").map(([, a]: [string, any]) => a.input.contract.scope.include));
  await expect.poll(sent).toEqual([["src/**", "my notes/**"]]);
});
