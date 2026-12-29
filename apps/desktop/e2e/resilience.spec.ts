/**
 * A view that throws, or whose code fails to load, takes only itself down: the sidebar and the other views keep
 * working, and the failed one says what went wrong instead of leaving a blank pane.
 */
import { expect, test } from "@playwright/test";

import { enrichPhone } from "./rich";
import { calls, detailMoved, emit, openTower, pi, settled } from "./tauri";

test("a view whose code fails to load says so, and the rest of the app still works", async ({ page }) => {
  // Settings lives in the console chunk; refuse to serve it.
  await page.route(/\/src\/views\/Learning\.tsx/, (r) => r.abort());
  const { fixtures } = await openTower(page, "settings");
  await expect(page.getByText("Couldn't load this")).toBeVisible();
  await expect(page.getByText("This part of Tower didn't load.", { exact: false })).toBeVisible();
  await expect(page.getByRole("button", { name: "Retry" })).toBeVisible();
  // The board does not need that chunk: moving there clears the failure.
  await page.keyboard.press("Meta+1");
  await expect(page.getByText("Couldn't load this")).toHaveCount(0);
  const first = (fixtures.goals as Array<{ title: string }>)[0].title;
  await expect(page.locator(".content").getByText(first, { exact: false }).first()).toBeVisible();
});

// Review 16 (record only): the steer box's code comes on demand; a load that failed left the goal page without it, and
// nothing said so. It says so in its place now, the page around it stays, and Retry loads it again.
test("a steer box whose code fails to load says so in its place; the goal page stays, and Retry brings it", async ({ page }) => {
  let refuse = true;
  await page.route(/\/src\/views\/Learning\.tsx/, (r) => (refuse ? r.abort() : r.continue()));
  const { fixtures } = await openTower(page, "overview");
  const running = (fixtures.goals as Array<{ id: string; state: string; title: string }>).find((g) => g.state === "running")!;
  await openTower(page, `goal/${running.id}`);
  const failed = page.locator(".steer-failed");
  await expect(failed).toContainText("Couldn't load this");
  // What failed, in your words: never the engine's own ("Importing a module script failed.").
  await expect(failed).toContainText("This part of Tower didn't load. Retry; if it keeps failing, restart Tower.");
  await expect(failed).not.toContainText(/module/i);
  await expect(page.locator(".goal-title")).toBeVisible();
  refuse = false;
  await failed.getByRole("button", { name: "Retry" }).click();
  await expect(page.locator(".steer-console textarea")).toBeVisible();
  await expect(failed).toHaveCount(0);
});

test("in Chinese the failure is said in Chinese too", async ({ page }) => {
  await page.route(/\/src\/views\/Learning\.tsx/, (r) => r.abort());
  await openTower(page, "settings", { lang: "zh-CN" });
  await expect(page.getByText("没能加载")).toBeVisible();
  await expect(page.getByText("Tower 的这部分界面没有加载出来。请重试；一直失败的话，重启 Tower。")).toBeVisible();
  await expect(page.locator(".view")).not.toContainText(/module/i);
});

for (const where of ["peek", "review"] as const) {
  test(`a failed detail refresh in the ${where} keeps content and offers its own retry`, async ({ page }) => {
    const peek = where === "peek";
    const id = peek ? "G-0002" : "G-0003";
    await openTower(page, peek ? "overview" : `review/${id}`);
    if (peek) {
      await page.getByRole("main").getByRole("button", { name: /^Align discount rules/ }).focus();
      await page.keyboard.press("Space");
    }
    const content = page.locator(peek ? ".peek-crit-item" : ".review-diff table").first();
    await expect(content).toBeVisible();
    await settled(page, where);
    await page.evaluate(() => ((window as any).__towerFixtures.goalError = "detail is offline"));
    await detailMoved(page, id);
    const problem = page.getByText("detail is offline");
    await expect(problem).toBeVisible();
    await expect(content).toBeVisible();
    await page.evaluate(() => delete (window as any).__towerFixtures.goalError);
    const before = (await calls(page, "goal")).length;
    await page.getByRole("button", { name: "Retry" }).click();
    await expect.poll(async () => (await calls(page, "goal")).length).toBe(before + 1);
    await expect(problem).toHaveCount(0);
    await expect(content).toBeVisible();
  });
}

test("Check again updates available models even when Pi stays healthy", async ({ page }) => {
  await openTower(page, "overview", {
    enrich: (F) => {
      F.projects = F.goals = F.inbox = [];
      F.desk.env = { ...F.desk.env, issues: [], pi_version: "1.6.2" };
      pi(F).health = "ok";
      F.models = [{ provider: "local", id: "one", name: "One" }];
    },
  });
  await expect(page.getByText("1 model available")).toBeVisible();
  await page.evaluate(() => (window as any).__towerFixtures.models.push({ provider: "local", id: "two", name: "Two" }));
  await page.getByRole("button", { name: "Check again" }).click();
  await expect(page.getByText("2 models available")).toBeVisible();
});

test("a section whose list could not be read says so instead of saying it is empty, and Retry reads it again", async ({ page }) => {
  await openTower(page, "operations", { enrich: (F) => (F.mergeQueueError = "the store is locked") });
  await expect(page.getByText("the store is locked")).toBeVisible();
  await expect(page.getByText("Couldn't load this")).toBeVisible();
  // The other sections read fine and keep their own empty states.
  await expect(page.getByText("No schedules")).toBeVisible();
  await expect(page.getByText("Queue empty")).toHaveCount(0);
  await page.evaluate(() => ((window as any).__towerCalls.length = 0));
  await page.getByRole("button", { name: "Retry" }).click();
  await expect.poll(() => page.evaluate(() => (window as any).__towerCalls.map(([c]: [string]) => c))).toContain("merge_queue");
});

test("a live update keeps your place on the board: the row you are on stays focused", async ({ page }) => {
  const { fixtures } = await openTower(page, "overview");
  await expect(page.locator(".board-rows:not(.board-queue) .g-title")).not.toHaveCount(0);
  const row = page.locator(".board-rows:not(.board-queue) .g-title").first();
  await row.focus();
  await page.evaluate(() => ((window as any).__was = document.activeElement));
  const goals = fixtures.goals as Array<Record<string, unknown>>;
  // The supervisor pushes changed goals while agents work. Another row's goal pausing regroups the board.
  const second = (await page.locator(".board-rows:not(.board-queue) .g-title").nth(1).getAttribute("title"))!.split("\n")[0];
  const other = goals.find((g) => g.title === second)!;
  await page.evaluate((g) => (window as any).__towerEmit("tower://update", { type: "goal", goal: { ...g, state: "paused", pause_reason: { kind: "human" } } }), other);
  await expect(page.locator(".board-group h2", { hasText: "Paused" })).toBeVisible();
  await expect.poll(() => page.evaluate(() => document.activeElement === (window as any).__was && document.activeElement?.isConnected)).toBe(true);

  // The same in the sidebar: the goal you are on keeps its focus when another one moves group.
  await page.locator(".side-scroll .side-goal").first().focus();
  await page.evaluate(() => ((window as any).__was = document.activeElement));
  await page.evaluate((g) => (window as any).__towerEmit("tower://update", { type: "goal", goal: { ...g, state: "running", pause_reason: null } }), other);
  await expect(page.locator(".board-group h2", { hasText: "Paused" })).toHaveCount(0);
  await expect.poll(() => page.evaluate(() => document.activeElement === (window as any).__was && document.activeElement?.isConnected)).toBe(true);
});

// Updates carry numbers: one that never arrives leaves a hole in them, and the window makes up for it by itself.
test("lost-update: made up for when the next one comes; the lists and the goal page say what is true, without a reload", async ({ page }) => {
  await openTower(page, "goal/G-0001");
  const title = page.locator(".goal-title");
  await expect(page.locator(".goal-identity")).toContainText(/Contract v\d/);
  const before = await title.textContent();
  await page.evaluate(() => {
    const F = (window as any).__towerFixtures;
    F.goals = F.goals.map((g: { id: string; detail_rev: string }) => (g.id === "G-0001" ? { ...g, title: "Renamed, and nobody said so", detail_rev: `${g.detail_rev}+` } : g));
    const detail = F["goal-G-0001"];
    F["goal-G-0001"] = { ...detail, contract: { ...detail.contract, version: 7 } };
    (window as any).__towerLose();
  });
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  await expect(title).toHaveText(before!);
  await emit(page, "tower://update", { type: "stream", goal_id: "G-0002", text: "next" });
  await expect(title).toHaveText("Renamed, and nobody said so");
  await expect(page.locator(".side-scroll").getByText("Renamed, and nobody said so")).toBeVisible();
  await expect(page.locator(".goal-identity")).toContainText("Contract v7");
});

test("lost-update: an open review reads the goal and its diff again: the work may have been pinned anew", async ({ page }) => {
  await openTower(page, "review/G-0003");
  await settled(page, "review/G-0003");
  await page.evaluate(() => {
    const w = window as any;
    const review = structuredClone(w.__towerFixtures["review-G-0003"]);
    review.files[0].hunks[0].lines[0].text = "// in the new pin";
    w.__towerFixtures["review-G-0003"] = review;
    w.__towerFixtures.goals.find((g: { id: string }) => g.id === "G-0003").detail_rev += "+";
    w.__towerLose();
    w.__towerCalls.length = 0;
    w.__towerEmit("tower://update", { type: "traces", entries: [{ seq: 1, goal_id: "G-0003", at: Date.now(), source: "tower", event: { kind: "sentinel_hit" } }] });
  });
  const reads = (cmd: string) => page.evaluate((cmd) => (window as any).__towerCalls.filter(([c]: [string]) => c === cmd).length, cmd);
  await expect.poll(() => reads("review")).toBe(1);
  expect(await reads("goal")).toBe(1);
  await expect(page.locator(".file").getByText("// in the new pin")).toBeVisible();
});

test("lost-update: an open trace gets the entries that never arrived", async ({ page }) => {
  await openTower(page, "goal/G-0002");
  await settled(page, "goal/G-0002");
  await page.keyboard.press("w");
  await expect(page.locator(".trace-row").last()).toBeVisible();
  await page.evaluate(() => {
    const w = window as any, trace = w.__towerFixtures["trace-G-0002"];
    trace.unshift({ seq: trace[0].seq + 1, goal_id: "G-0002", at: Date.now(), source: "tower", event: { kind: "note", text: "nobody heard this", tower: false } });
    w.__towerLose();
  });
  await expect(page.getByText("nobody heard this")).toHaveCount(0);
  await emit(page, "tower://update", { type: "toast", level: "info", text: "next", goal_id: null });
  await expect(page.locator(".trace-row").last()).toContainText("nobody heard this");
});

test("desk-updates: the phone page stops and the queue finds a conflict: the title bar and the sidebar say so by themselves", async ({ page }) => {
  await openTower(page, "overview", { enrich: enrichPhone });
  const operations = page.locator(".side-row", { hasText: "Operations" });
  await expect(page.locator(".gauge-phone-ok")).toBeVisible();
  await expect(operations.locator(".side-count")).toHaveCount(0);
  await page.evaluate(() => {
    const w = window as any, F = w.__towerFixtures;
    w.__towerCalls.length = 0;
    w.__towerEmit("tower://update", { type: "desk", desk: { ...F.desk, phone: "Tailscale is not connected." } });
    w.__towerEmit("tower://update", { type: "counts", counts: { rev: 1, proposals: 0, conflicts: 2, missed: 0 } });
  });
  await expect(page.getByRole("button", { name: "Phone page off" })).toHaveAttribute("title", "Tailscale is not connected.");
  await expect(operations.getByRole("img", { name: "Merge conflict" })).toBeVisible();
  await expect(operations.locator(".side-count")).toHaveText("2");
  // Told, not asked for.
  expect(await page.evaluate(() => (window as any).__towerCalls)).toEqual([]);
});

test("desk-updates: before the first look at this Mac nothing is said to be missing", async ({ page }) => {
  await openTower(page, "settings", { enrich: (F) => (F.desk = { env: null, sandbox: null, engines: [], phone: null, push: null }) });
  await settled(page, "settings");
  await expect(page.getByText("Checking…").first()).toBeVisible();
  await expect(page.getByText(/not found|not ready|no sandbox/i)).toHaveCount(0);
});

test("the review of a goal that no longer exists says so and offers the overview, not a Retry that cannot work", async ({ page }) => {
  await openTower(page, "review/G-9999");
  await expect(page.getByText("G-9999 was not found")).toBeVisible();
  await expect(page.getByRole("button", { name: "Retry" })).toHaveCount(0);
  await page.getByRole("button", { name: "Open overview" }).click();
  await expect(page.locator(".view .overview")).toBeVisible();
});

test("acting on a console row reloads its list in place: no page spinner, and the control you used keeps its focus", async ({ page }) => {
  await openTower(page, "operations", {
    enrich: (F) => {
      const pid = F.projects[0].id;
      F.scheduledGoals = [
        { id: "sc-1", project_id: pid, title: "Nightly audit", cron_expr: "0 2 * * 1-5", enabled: true, unattended_strict: true, next_run_at: null, last_goal_id: null },
        { id: "sc-2", project_id: pid, title: "Weekly hunt", cron_expr: "0 4 * * 0", enabled: false, unattended_strict: true, next_run_at: null, last_goal_id: null },
      ];
    },
  });
  const toggle = page.getByRole("switch").nth(1);
  await toggle.focus();
  await page.evaluate(() => {
    (window as any).__spun = false;
    new MutationObserver(() => document.querySelector(".page-loading") && ((window as any).__spun = true)).observe(document.body, { childList: true, subtree: true });
    (window as any).__was = document.activeElement;
    (window as any).__towerCalls.length = 0;
  });
  await page.keyboard.press("Space");
  await expect.poll(() => page.evaluate(() => (window as any).__towerCalls.filter(([c]: [string]) => c === "scheduled_goals").length)).toBeGreaterThan(0);
  await expect.poll(() => page.evaluate(() => document.activeElement === (window as any).__was && document.activeElement?.isConnected)).toBe(true);
  expect(await page.evaluate(() => (window as any).__spun)).toBe(false);
});

// A Run now can fail after it made a goal (a draft that would not start): the row's last run changed all the same, so
// the list is read again whether the run started or not.
test("a Run now that fails reloads the schedules: it may have made a draft", async ({ page }) => {
  await openTower(page, "operations", {
    enrich: (F) => {
      F.scheduledGoals = [
        { id: "sc-1", project_id: F.projects[0].id, title: "Nightly audit", cron_expr: "0 2 * * 1-5", enabled: true, unattended_strict: true, next_run_at: null, last_goal_id: null },
      ];
      F.runNowError = "Created draft G-0042 but could not start it: the intent cannot be empty";
    },
  });
  await expect(page.getByText("Nightly audit")).toBeVisible();
  await page.evaluate(() => ((window as any).__towerCalls.length = 0));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.getByText("Created draft G-0042", { exact: false })).toBeVisible();
  await expect.poll(() => page.evaluate(() => (window as any).__towerCalls.filter(([c]: [string]) => c === "scheduled_goals").length)).toBeGreaterThan(0);
});
