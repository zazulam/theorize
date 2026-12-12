// Claims over a family and assumptions: what the scratchpad shows for each.
import { test, expect } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7600 + info.workerIndex);
});
test.afterAll(() => eng?.stop());

test("a family claim shows its tally, counterexample and slack; an unmet assumption shows not an example", async ({ page }) => {
  fs.writeFileSync(
    path.join(eng.dir, "scratch/families.md"),
    [
      "# Families",
      "",
      "```th",
      'check order(center(G)) >= 1 for G in groups(12) "centre"',
      'check abelian(G) for G in groups(8) if order(G) == 8 "order 8"',
      "A = mat(1, 2; 3, 4)",
      'assume det(A) == 0 "singular"',
      'check rank(A) < 2 "rank"',
      "```",
      "",
    ].join("\n"),
  );
  await page.goto(eng.url("scratch/families.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const claim = (label: string) => page.locator(".out-claim", { hasText: label });
  await expect(claim("centre")).toHaveClass(/pass/, { timeout: 20_000 });
  await expect(claim("centre")).toContainText("Holds for all 24; tight for Z₁, D₃, D₅, A₄");
  await expect(claim("order 8")).toHaveClass(/fail/);
  await expect(claim("order 8")).toContainText("Fails for G = D₄");
  await expect(claim("assume singular")).toHaveClass(/unmet/);
  await expect(claim("assume singular").getByLabel("not an example")).toBeVisible();
  await expect(claim("rank")).toContainText("Not an example");
  await expect(page.locator('.cm-claim-mark[title$="not an example"]')).not.toHaveCount(0);
  // Only the claim that fails counts against the scratchpad.
  await expect(page.getByRole("region", { name: "Claims" }).locator(".ex-head")).toContainText("1 ✗");
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/families.png` });
});
