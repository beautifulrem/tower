import { type Page, expect, test } from "@playwright/test";

import { openTower } from "./tauri";

/** Calls the fake backend from the page, as the interface does. */
const invoke = (page: Page, cmd: string, args: unknown = {}) => page.evaluate(([cmd, args]) => (window as any).__TAURI_INTERNALS__.invoke(cmd, args), [cmd, args] as const);

test("fake-backend: a command it does not know is refused by name", async ({ page }) => {
  await openTower(page, "overview", { expected: /does not know the command make_tea/ });
  await expect(invoke(page, "make_tea")).rejects.toThrow("make_tea");
});

test("fake-backend: an unknown command fails the test, though the interface swallows the refusal", async ({ page }) => {
  test.fail();
  await openTower(page, "overview");
  await invoke(page, "make_tea").catch(() => null);
});

for (const [what, does] of [
  ["an error the page throws", () => setTimeout(() => { throw new Error("broken"); })],
  ["a warning in the console", () => console.warn("careful")],
  ["an error in the console", () => console.error("broken")],
] as const)
  test(`fake-backend: ${what} fails the test`, async ({ page }) => {
    test.fail();
    await openTower(page, "overview");
    await page.evaluate(does);
    await page.evaluate(() => new Promise((r) => setTimeout(r)));
  });

test("fake-backend: neither side can change what the other holds", async ({ page }) => {
  await openTower(page, "overview");
  const seen = await page.evaluate(async () => {
    const { invoke } = (window as any).__TAURI_INTERNALS__;
    const goals = async () => (await invoke("snapshot")).goals;
    const [first, second] = [await goals(), await goals()];
    const title = first[0].title;
    first[0].title = "changed by the page";
    const settings = { ...(await invoke("snapshot")).settings, max_concurrent: 7 };
    await invoke("save_settings", { settings });
    settings.max_concurrent = 99;
    const call = (window as any).__towerCalls.findLast(([cmd]: [string]) => cmd === "save_settings");
    return { apart: first !== second, kept: (await goals())[0].title === title, saved: (await invoke("snapshot")).settings.max_concurrent, sent: call[1].settings.max_concurrent };
  });
  expect(seen).toEqual({ apart: true, kept: true, saved: 7, sent: 7 });
});

test("fake-backend: everyone who listens hears an event, until they stop", async ({ page }) => {
  await openTower(page, "overview");
  const heard = await page.evaluate(async () => {
    const w = window as any, tauri = w.__TAURI_INTERNALS__, heard: string[] = [];
    const listen = (who: string) => tauri.invoke("plugin:event|listen", { event: "tower://test", target: { kind: "Any" }, handler: tauri.transformCallback((e: any) => heard.push(`${who} ${e.payload}`)) });
    const first = await listen("first");
    await listen("second");
    w.__towerEmit("tower://test", 1);
    // As `unlisten` of `@tauri-apps/api/event` does it.
    w.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener("tower://test", first);
    await tauri.invoke("plugin:event|unlisten", { event: "tower://test", eventId: first });
    w.__towerEmit("tower://test", 2);
    return heard;
  });
  expect(heard).toEqual(["first 1", "second 1", "second 2"]);
});
