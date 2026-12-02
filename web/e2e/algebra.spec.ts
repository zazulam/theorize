// P6: character tables, representations and the equivariance tester (needs Sage and torch
// in the test Python: target/test-sage, or THEORIZE_TEST_SAGE).
import { expect, test } from "@playwright/test";
import { execFileSync } from "node:child_process";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

const SAGE = process.env.THEORIZE_TEST_SAGE ?? path.resolve(path.dirname(new URL(import.meta.url).pathname), "../../target/test-sage/bin/python");
let ready = true;
try {
  execFileSync(SAGE, ["-c", "import torch, sage.all__sagemath_gap"], { stdio: "ignore" });
} catch {
  ready = false;
}

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  if (ready) eng = await startEngine(7600 + info.workerIndex, "algebra", SAGE);
});
test.afterAll(() => eng?.stop());

const obj = (page: import("@playwright/test").Page, name: string) =>
  page.locator(".ex-row.obj").filter({ has: page.locator("i.math", { hasText: new RegExp(`^${name}$`) }) }).first();

test("S₄'s character table and a representation's decomposition", async ({ page }) => {
  test.skip(!ready, "no Python with Sage and torch");
  test.setTimeout(120_000);
  await page.goto(eng.url("scratch/characters.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator(".ex-row.claim", { hasText: "trivial ⊕ standard" })).toContainText("✓", { timeout: 90_000 });
  await obj(page, "G").click();
  await page.locator(".view-area .show-as").first().selectOption("character-table");
  const table = page.locator('.view-area [data-view-kind="character-table"]');
  await expect(table).toContainText("Σ", { timeout: 30_000 });
  await expect(table.locator("tbody tr")).toHaveCount(5);
  await obj(page, "P").click();
  await expect(page.locator('.view-area [data-view-kind="representation"]')).toContainText("⊕", { timeout: 30_000 });
});

test("the equivariance tester on a plain CNN", async ({ page }) => {
  test.skip(!ready, "no Python with Sage and torch");
  test.setTimeout(120_000);
  await page.goto(eng.url("scratch/equivariance.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator(".ex-row.claim", { hasText: "not rotation-equivariant" })).toContainText("✓", { timeout: 90_000 });
  await obj(page, "plain").click();
  const v = page.locator('.view-area [data-view-kind="equivariance"]');
  await expect(v).toContainText("not equivariant", { timeout: 30_000 });
  await expect(v.locator("canvas").first()).toBeVisible();
});
