// Libraries: add one from a folder, see what it offers, import from it; and your own
// library, filled from the current scratchpad and imported as my/….
import { test, expect } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
const src = fs.mkdtempSync(path.join(os.tmpdir(), "theorize-lib-src-"));
const mine = fs.mkdtempSync(path.join(os.tmpdir(), "theorize-my-lib-"));
test.beforeAll(async ({}, info) => {
  fs.writeFileSync(path.join(src, "hopf.md"), "# Hopf\n\n```th\nmu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y, x + mu*y)\n```\n");
  process.env.THEORIZE_LIBRARY = path.join(mine, "lib");
  eng = await startEngine(7500 + info.workerIndex);
});
test.afterAll(() => {
  eng?.stop();
  fs.rmSync(src, { recursive: true, force: true });
  fs.rmSync(mine, { recursive: true, force: true });
});

const palette = async (page: import("@playwright/test").Page, cmd: string) => {
  await page.locator(".titlebar").getByText("Search or run a command").click().catch(() => page.keyboard.press("ControlOrMeta+p"));
  await page.getByPlaceholder("Search or run a command…").fill(cmd);
  await page.keyboard.press("Enter");
};

test("add a library from a folder, import from it, and fill your own library", async ({ page }) => {
  fs.writeFileSync(path.join(eng.dir, "scratch/tools.md"), "# Tools\n\n```th\nsq(x) = x^2\n```\n");
  await page.goto(eng.url("scratch/tools.md"));
  await expect(page.getByRole("tab", { name: /tools\.md/ })).toBeVisible();

  await palette(page, "Libraries");
  const dialog = page.getByRole("dialog", { name: "Libraries" });
  await dialog.getByLabel("Library source").fill(src);
  await dialog.getByLabel("Library name").fill("dyn");
  await dialog.getByRole("button", { name: "Add", exact: true }).click();
  await expect(dialog.locator(".library")).toContainText("from dyn/hopf import F, mu");

  await dialog.getByRole("button", { name: "Add this scratchpad to your library" }).click();
  await expect(dialog).toContainText("from my/tools import sq");
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/libraries.png` });
  await dialog.getByRole("button", { name: "Close" }).click();
  expect(fs.existsSync(path.join(mine, "lib/tools.md"))).toBe(true);

  // Import from both.
  fs.writeFileSync(
    path.join(eng.dir, "scratch/use.md"),
    "# Use\n\n```th\nfrom dyn/hopf import F\nfrom my/tools import sq\nJ = jacobian(F, (0, 0))\ncheck tr(J) ~= 2*mu \"trace\"\ncheck sq(3) == 9 \"square\"\n```\n",
  );
  await page.goto(eng.url("scratch/use.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator('.param[data-param="mu"] .param-from')).toHaveText("from dyn/hopf", { timeout: 20_000 });
  await expect(page.locator(".cm-editor")).toContainText("trace");
  await expect(page.locator(".cm-editor")).toContainText("square");
  await expect(page.locator(".cm-editor .fail, .cm-editor [data-status=fail]")).toHaveCount(0);
});
