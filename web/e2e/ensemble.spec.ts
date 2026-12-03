// The tree-ensemble views (Ensemble from python/theorize/boost.py) on examples/ml's
// boosting scratchpad: the overview with its round scrubber, one tree, partial dependence
// and attribution. Needs a Python with xgboost: THEORIZE_ML_PYTHON, else the test Python,
// else one of the app's managed environments that has it.
import { expect, test, type Locator, type Page } from "@playwright/test";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

function mlPython(): string | null {
  const managed = path.join(os.homedir(), "Library/Application Support/theorize/envs");
  const candidates = [
    process.env.THEORIZE_ML_PYTHON,
    process.env.THEORIZE_TEST_PYTHON ?? path.resolve(path.dirname(new URL(import.meta.url).pathname), "../../target/test-python/bin/python"),
    ...(fs.existsSync(managed) ? fs.readdirSync(managed).map((d) => path.join(managed, d, "bin/python")) : []),
  ];
  for (const py of candidates) {
    if (!py || !fs.existsSync(py)) continue;
    try {
      execFileSync(py, ["-c", "import numpy, xgboost"], { stdio: "ignore" });
      return py;
    } catch {
      // not this one
    }
  }
  return null;
}
const PY = mlPython();
const ready = PY !== null;
const SHOTS = process.env.THEORIZE_SHOTS;

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  if (PY) eng = await startEngine(7800 + info.workerIndex, "ml", PY);
});
test.afterAll(() => eng?.stop());

const embed = (page: Page, kind: string): Locator => page.locator(".cm-embed .embed", { has: page.locator(`[data-view-kind="${kind}"]`) }).first();
const label = (v: Locator) => v.locator("canvas").first();

async function show(v: Locator) {
  await v.scrollIntoViewIfNeeded();
  await expect(v.locator(".dyn-view canvas").first()).toBeVisible({ timeout: 60_000 });
}

test("ensemble views: overview, scrubbing rounds, trees, partial dependence, attribution", async ({ page }) => {
  test.skip(!ready, "xgboost is not installed in the test Python");
  test.setTimeout(180_000);
  await page.goto(eng.url("scratch/boosting.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();

  // The overview: header facts, the best validation round, round 40 from the block's state.
  const ens = embed(page, "ensemble");
  await show(ens);
  await expect(ens.locator(".ens-chips")).toContainText("gradient boosting", { timeout: 60_000 });
  await expect(ens.locator(".ens-chips")).toContainText("xgboost");
  await expect(ens.locator(".ens-chips")).toContainText("200");
  await expect(ens.locator(".ens-chips")).toContainText("regression");
  await expect(label(ens)).toHaveAttribute("aria-label", /Validation mean squared error is lowest at round \d+/, { timeout: 60_000 });
  await expect(label(ens)).toHaveAttribute("aria-label", /Round 40 selected/);
  if (SHOTS) await ens.screenshot({ path: `${SHOTS}/ensemble.png` });

  // Permutation importance.
  await ens.getByRole("radio", { name: "Permutation" }).click();
  await expect(ens.locator(".ml-method")).toContainText("shuffled", { timeout: 30_000 });
  if (SHOTS) await ens.screenshot({ path: `${SHOTS}/ensemble-permutation.png` });

  // The tree: tree 0 from the block's state, the row's path, stepping.
  const tree = embed(page, "tree");
  await show(tree);
  await expect(label(tree)).toHaveAttribute("aria-label", /^Tree 0 of 200 in E: \d+ nodes/, { timeout: 60_000 });
  await expect(label(tree)).toHaveAttribute("aria-label", /row 5 ends in a leaf of value/, { timeout: 30_000 });
  await expect(tree.locator(".ens-path")).toContainText("row 5");
  if (SHOTS) await tree.screenshot({ path: `${SHOTS}/tree.png` });
  await tree.getByRole("button", { name: "Next tree" }).click();
  await expect(label(tree)).toHaveAttribute("aria-label", /^Tree 1 of 200/, { timeout: 30_000 });
  await tree.getByRole("button", { name: "Next tree" }).click();
  await expect(label(tree)).toHaveAttribute("aria-label", /^Tree 2 of 200/, { timeout: 30_000 });
  await tree.getByRole("button", { name: "Previous tree" }).click();
  await expect(label(tree)).toHaveAttribute("aria-label", /^Tree 1 of 200/, { timeout: 30_000 });
  const treeField = tree.locator("label", { hasText: "tree" }).locator("input");
  await treeField.fill("17");
  await treeField.press("Enter");
  await expect(label(tree)).toHaveAttribute("aria-label", /^Tree 17 of 200/, { timeout: 30_000 });
  // Deeper: more nodes shown.
  const depthField = tree.locator("label", { hasText: "depth" }).locator("input");
  await depthField.fill("6");
  await depthField.press("Enter");
  if (SHOTS) await tree.screenshot({ path: `${SHOTS}/tree-depth6.png` });

  // Scrubbing the round moves the marker, and the tree follows (linked selection).
  await ens.scrollIntoViewIfNeeded();
  const slider = ens.getByRole("slider", { name: "Round" });
  await slider.fill("120");
  await expect(label(ens)).toHaveAttribute("aria-label", /Round 120 selected/, { timeout: 10_000 });
  await expect(ens.locator("label", { hasText: "round" }).locator("input")).toHaveValue("120");
  await ens.getByRole("button", { name: "Next round" }).click();
  await expect(label(ens)).toHaveAttribute("aria-label", /Round 121 selected/, { timeout: 10_000 });
  // Dragging on the curve scrubs too.
  const box = (await ens.locator(".dyn-hit").boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.6);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.6, { steps: 4 });
  await page.mouse.up();
  const after = await label(ens).getAttribute("aria-label");
  const scrubbed = Number(/Round (\d+) selected/.exec(after ?? "")?.[1]);
  expect(scrubbed).toBeGreaterThan(1);
  expect(scrubbed).toBeLessThan(121);
  if (SHOTS) await ens.screenshot({ path: `${SHOTS}/ensemble-scrubbed.png` });
  await tree.scrollIntoViewIfNeeded();
  await expect(label(tree)).toHaveAttribute("aria-label", new RegExp(`^Tree ${scrubbed - 1} of 200`), { timeout: 30_000 });

  // Partial dependence: the feature picker.
  const pdp = embed(page, "partial-dependence");
  await show(pdp);
  await expect(label(pdp)).toHaveAttribute("aria-label", /^Partial dependence of E on wave/, { timeout: 60_000 });
  if (SHOTS) await pdp.screenshot({ path: `${SHOTS}/partial-dependence.png` });
  await pdp.getByRole("combobox", { name: "Feature" }).selectOption({ label: "bowl" });
  await expect(label(pdp)).toHaveAttribute("aria-label", /^Partial dependence of E on bowl/, { timeout: 30_000 });
  if (SHOTS) await pdp.screenshot({ path: `${SHOTS}/partial-dependence-bowl.png` });

  // Attribution: TreeSHAP for XGBoost, the row picker.
  const att = embed(page, "attribution");
  await show(att);
  await expect(att.locator(".ens-chips")).toContainText("TreeSHAP (XGBoost)", { timeout: 60_000 });
  await expect(att.locator(".ens-chips")).toContainText("prediction");
  await expect(label(att)).toHaveAttribute("aria-label", /validation row 5/);
  if (SHOTS) await att.screenshot({ path: `${SHOTS}/attribution.png` });
  const before = await label(att).getAttribute("aria-label");
  await att.getByRole("button", { name: "Next row" }).click();
  await expect(label(att)).toHaveAttribute("aria-label", /validation row 6/, { timeout: 30_000 });
  expect(await label(att).getAttribute("aria-label")).not.toBe(before);
  const rowField = att.locator("label", { hasText: "row" }).first().locator("input");
  await rowField.fill("12");
  await rowField.press("Enter");
  await expect(label(att)).toHaveAttribute("aria-label", /validation row 12/, { timeout: 30_000 });
  if (SHOTS) await att.screenshot({ path: `${SHOTS}/attribution-row12.png` });

  // The fitted model itself, wrapped without data: structure only, and a note on the curve.
  await page.locator(".ex-row.obj").filter({ has: page.locator("i.math", { hasText: /^model$/ }) }).first().click();
  const bare = page.locator('.view-area [data-view-kind="ensemble"]').first();
  await expect(bare.locator(".ens-note")).toContainText("No loss curve", { timeout: 60_000 });
  await expect(bare.locator(".ens-chips")).toContainText("xgboost");
  if (SHOTS) await bare.screenshot({ path: `${SHOTS}/ensemble-no-data.png` });
});

test("ensemble views in a narrow panel: tools and chips wrap, nothing overlaps", async ({ page }) => {
  test.skip(!ready, "xgboost is not installed in the test Python");
  test.setTimeout(180_000);
  await page.goto(eng.url("scratch/boosting.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const ens = embed(page, "ensemble");
  await show(ens);
  await expect(label(ens)).toHaveAttribute("aria-label", /lowest at round/, { timeout: 60_000 });
  // Every view kind of E, popped out into the view area and squeezed.
  for (const kind of ["ensemble", "tree", "partial-dependence", "attribution"]) {
    const v = embed(page, kind);
    await v.scrollIntoViewIfNeeded();
    await v.getByRole("button", { name: "Pop out" }).click();
    const tab = page.locator(`.view-area [data-view-kind="${kind}"]`).first();
    await expect(tab.locator(".dyn-view canvas").first()).toBeVisible({ timeout: 60_000 });
    await expect(tab.locator(".ens-top")).toBeVisible({ timeout: 60_000 });
    await expect(tab.locator("canvas").first()).not.toHaveAttribute("aria-label", /loading|computing/, { timeout: 60_000 });
    for (const width of [380, 900]) {
      await tab.evaluate((el, wd) => {
        const box = el as HTMLElement;
        box.style.width = `${wd}px`;
        box.style.maxWidth = `${wd}px`;
      }, width);
      await page.waitForTimeout(400);
      // The tool strip and the chips stay inside the view and don't overlap each other.
      const vb = (await tab.boundingBox())!;
      const tb = (await tab.locator(".ens-tools").boundingBox())!;
      expect(tb.x + tb.width).toBeLessThanOrEqual(vb.x + vb.width + 1);
      const chips = tab.locator(".ens-chips");
      if (await chips.count()) {
        const cb = (await chips.boundingBox())!;
        expect(cb.y).toBeGreaterThanOrEqual(tb.y + tb.height - 1);
        expect(cb.x + cb.width).toBeLessThanOrEqual(vb.x + vb.width + 1);
      }
      if (SHOTS) await tab.screenshot({ path: `${SHOTS}/${kind}-${width}.png` });
    }
  }
});
