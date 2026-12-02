// P5: the ML views on the bundled ML examples (needs torch in the test Python).
import { expect, test } from "@playwright/test";
import { execFileSync } from "node:child_process";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

const PY = process.env.THEORIZE_TEST_PYTHON ?? path.resolve(path.dirname(new URL(import.meta.url).pathname), "../../target/test-python/bin/python");
let hasTorch = true;
try {
  execFileSync(PY, ["-c", "import torch"], { stdio: "ignore" });
} catch {
  hasTorch = false;
}

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  if (hasTorch) eng = await startEngine(7500 + info.workerIndex, "ml");
});
test.afterAll(() => eng?.stop());

test("edge of stability: the optimizer lab, the model and its Hessian", async ({ page }) => {
  test.skip(!hasTorch, "torch is not installed in the test Python");
  test.setTimeout(120_000);
  await page.goto(eng.url("scratch/edge-of-stability.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator(".ex-row.claim", { hasText: "sharpness ≈ 2/η" })).toContainText("✓", { timeout: 90_000 });
  // The optimizer lab for the run, with the 2/η line.
  await page.locator(".ex-row.obj", { hasText: "run" }).first().click();
  await expect(page.locator('.view-area [data-view-kind="optimizer"] canvas').first()).toBeVisible({ timeout: 30_000 });
  await expect(page.locator('.view-area [data-view-kind="optimizer"]')).toContainText("2/η", { timeout: 30_000 });
  // The model, then its Hessian through "Show as".
  await page.locator(".ex-row.obj").filter({ has: page.locator("i.math", { hasText: /^M$/ }) }).first().click();
  await expect(page.locator('.view-area [data-view-kind="model"]').first()).toBeVisible({ timeout: 30_000 });
  await page.locator(".view-area .show-as").first().selectOption("hessian");
  await expect(page.locator('.view-area [data-view-kind="hessian"]')).toContainText("λ", { timeout: 60_000 });
});
