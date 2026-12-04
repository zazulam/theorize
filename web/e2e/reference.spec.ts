// Help while writing native cells: completions for built-ins (from the engine's reference
// table) and the scratchpad's own names, a tooltip on a built-in, and none of it in prose.
import { test, expect } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7480 + info.workerIndex);
});
test.afterAll(() => eng?.stop());

test("th cells complete built-ins and your names, and explain built-ins on hover", async ({ page }) => {
  fs.writeFileSync(
    path.join(eng.dir, "scratch/refs.md"),
    "# Refs\n\nSome prose.\n\n```th\nvelocity(t) = 3*t\nA = mat(1, 2; 3, 4)\nd0 = det(A)\n```\n\n```th\nx = 1\n```\n",
  );
  await page.goto(eng.url("scratch/refs.md"));
  await expect(page.getByRole("tab", { name: /refs\.md/ })).toBeVisible();
  // Run, so the scratchpad's own names are known.
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator(".cm-editor").getByText("RealFunction(1)")).toBeVisible({ timeout: 20_000 });

  // Type at the end of the second cell's line.
  const line = page.locator(".cm-line", { hasText: /^x = 1$/ });
  await line.click();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await page.keyboard.type("J = jaco");
  const list = page.locator(".cm-tooltip-autocomplete");
  await expect(list.getByRole("option", { name: /jacobian/ })).toBeVisible();
  await expect(list).toContainText("jacobian(F, p)");
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/th-complete.png` });
  await page.keyboard.press("Escape");

  // Your own names come first.
  await page.keyboard.press("Enter");
  await page.keyboard.type("v = velo");
  await expect(list.getByRole("option", { name: /velocity/ })).toBeVisible();
  await expect(list.getByRole("option").first()).toContainText("velocity");
  await page.keyboard.press("Escape");

  // Hover on a built-in call explains it.
  await page.locator(".cm-line", { hasText: "d0 = det(A)" }).getByText("det", { exact: false }).last().hover();
  await expect(page.locator(".th-hover")).toContainText("det(A)");
  await expect(page.locator(".th-hover")).toContainText("The determinant");
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/th-hover.png` });

  // Prose gets no completions.
  await page.locator(".cm-line", { hasText: "Some prose." }).click();
  await page.keyboard.press("End");
  await page.keyboard.type(" jaco");
  await page.waitForTimeout(400);
  await expect(page.locator(".cm-tooltip-autocomplete")).toHaveCount(0);
});
