// `from lib/dynamics import F`: imported definitions work, and the slider they use comes
// along as this scratchpad's own copy, marked with where it's from.
import { test, expect } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7490 + info.workerIndex);
});
test.afterAll(() => eng?.stop());

test("imported definitions bring their slider as a copy", async ({ page }) => {
  fs.mkdirSync(path.join(eng.dir, "lib"), { recursive: true });
  fs.writeFileSync(
    path.join(eng.dir, "lib/dynamics.md"),
    "# Dynamics\n\n```th\nmu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y, x + mu*y)\n```\n",
  );
  fs.writeFileSync(
    path.join(eng.dir, "scratch/use.md"),
    "# Use\n\n```th\nfrom lib/dynamics import F\nJ = jacobian(F, (0, 0))\ncheck tr(J) ~= 2*mu \"trace\"\n```\n",
  );
  await page.goto(eng.url("scratch/use.md"));
  await expect(page.getByRole("tab", { name: /use\.md/ })).toBeVisible();
  await page.getByRole("button", { name: "Run", exact: true }).click();

  const mu = page.locator('.param[data-param="mu"]');
  await expect(mu).toBeVisible({ timeout: 20_000 });
  await expect(mu.locator(".param-from")).toHaveText("from lib/dynamics");
  await expect(mu.getByLabel("mu value")).toHaveValue("0.3");

  // Move the copy: what was imported is re-evaluated with it.
  await mu.getByLabel("mu value").fill("-0.5");
  await mu.getByLabel("mu value").press("Enter");
  await expect(mu.getByLabel("mu value")).toHaveValue("-0.5");
  await expect(page.locator(".cm-editor").getByText(/-1/).first()).toBeVisible();

  await mu.locator(".param-menu summary").click();
  await expect(mu.getByRole("button", { name: /Reset to library value \(0\.3\)/ })).toBeVisible();
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/import-slider.png` });
  await mu.getByRole("button", { name: /Reset to library value/ }).click();
  await expect(mu.getByLabel("mu value")).toHaveValue("0.3");
  // The library file is untouched.
  expect(fs.readFileSync(path.join(eng.dir, "lib/dynamics.md"), "utf8")).toContain("param(0.3, -1, 1)");
});
