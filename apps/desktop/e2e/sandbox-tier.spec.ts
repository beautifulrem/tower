/**
 * Earlier builds offered a MicroVM sandbox tier that no run used: every goal runs under the OS sandbox (Seatbelt). The
 * interface therefore never offers the tier and never labels a goal with it, for settings and contracts stored with it.
 */
import { expect, test } from "@playwright/test";

import { openTower } from "./tauri";

const stored = (F: Record<string, any>) => {
  F.sandboxPosture = { backend_name: "macOS Seatbelt (S2)", warnings: [] };
  F.settings = { ...F.settings, default_sandbox_tier: "micro_vm" };
  F["goal-G-0001"].contract.sandbox_tier = "micro_vm";
  F["goal-G-0001"].summary.sandbox_tier = "micro_vm";
};

for (const [lang, name, reason] of [
  ["en", "Sandbox tier", "Every run uses the OS kernel sandbox."],
  ["zh-CN", "沙箱档位", "每次运行都在系统内核沙箱里。"],
] as const)
  test(`Settings names the sandbox every run uses and offers no MicroVM default (${lang})`, async ({ page }) => {
    await openTower(page, "settings", { lang, enrich: stored });
    const field = page.locator(".settings .field", { hasText: name });
    await expect(field).toContainText("macOS Seatbelt (S2)");
    await expect(field).toContainText(reason);
    // Nothing to choose: a stored MicroVM default is not shown as the choice, and there is no picker to make it one.
    await expect(field.locator("button, input, select")).toHaveCount(0);
  });

test("without an OS sandbox neither Settings nor the contract says every run has one", async ({ page }) => {
  const without = (F: Record<string, any>) => (F.environment.issues = [...F.environment.issues, { kind: "no_sandbox", blocking: false, text: "", fix: null }]);
  await openTower(page, "settings", { enrich: without });
  const field = page.locator(".settings .field", { hasText: "Sandbox tier" });
  await expect(field).toContainText("the agent's commands run with your permissions");
  await expect(field).not.toContainText("Every run uses");
  await openTower(page, "new", { enrich: without });
  await expect(page.locator(".clause-summary-items")).toContainText("No sandbox");
  await expect(page.locator(".clause-summary-items")).not.toContainText("OS Sandbox");
});

test("a goal stored with the MicroVM tier reads as what it ran under: the rail says the OS sandbox", async ({ page }) => {
  await openTower(page, "goal/G-0001", { enrich: stored });
  const rail = page.locator(".rail");
  await expect(rail).toContainText("S2 Seatbelt");
  await expect(rail).not.toContainText("MicroVM");
});

test("the Operations posture line names only the sandbox that runs", async ({ page }) => {
  await openTower(page, "operations", { enrich: stored });
  await expect(page.locator(".ops-posture-line")).toContainText("macOS Seatbelt (S2)");
  await expect(page.locator(".ops-posture-line")).not.toContainText("MicroVM");
});
