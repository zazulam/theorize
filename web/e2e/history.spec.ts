// P7, history and interop: the Runs panel (labels, stars, compare, reopen, restore),
// freezing a view as a figure, and exporting a scratchpad as HTML.

import fs from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7700 + info.workerIndex);
});
test.afterAll(() => eng?.stop());

const runRow = (page: Page, n: number) => page.locator(`.ex-row.run[data-run="${n}"]`);

/** Replace `from` with `to` in the scratchpad, through the editor (as typing would). */
async function edit(page: Page, from: string, to: string) {
  await page.evaluate(
    ([a, b]) => {
      const v = (window as unknown as { __editor: import("@codemirror/view").EditorView }).__editor;
      const i = v.state.doc.toString().indexOf(a);
      if (i < 0) throw new Error(`no ${a}`);
      v.dispatch({ changes: { from: i, to: i + a.length, insert: b } });
    },
    [from, to],
  );
}

/** The newest run's number. */
async function newest(page: Page): Promise<number> {
  const n = await page
    .locator(".ex-row.run")
    .first()
    .getAttribute("data-run", { timeout: 1000 })
    .catch(() => null);
  return Number(n ?? 0);
}

/** Run the scratchpad; resolves with the new run's number once it has ended. */
async function runAndWait(page: Page): Promise<number> {
  const before = await newest(page);
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect.poll(() => newest(page), { timeout: 20_000 }).toBeGreaterThan(before);
  const n = await newest(page);
  await expect(runRow(page, n)).not.toContainText("running", { timeout: 20_000 });
  return n;
}

test("runs: tally, star and label; compare two; open one read-only and restore its code", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await expect(page.getByRole("tab", { name: /first\.md/ })).toBeVisible();
  const first = await runAndWait(page);
  await expect(runRow(page, first)).toContainText("12✓");

  // Break a claim and run again: the newest run is on top with its tally.
  await edit(page, "check det(A) == -2", "check det(A) == -3");
  await page.waitForTimeout(600);
  const last = await runAndWait(page);
  await expect(runRow(page, last)).toContainText("11✓");
  await expect(runRow(page, last)).toContainText("1✗");

  // Star and label it.
  const star = runRow(page, last).getByRole("button", { name: `Star run ${last}` });
  await star.click();
  await expect(runRow(page, last).getByRole("button", { name: `Unstar run ${last}` })).toHaveAttribute("aria-pressed", "true");
  await runRow(page, last).click();
  await page.getByRole("button", { name: "Label…" }).click();
  await page.getByRole("textbox", { name: "Run label" }).fill("det broken");
  await page.keyboard.press("Enter");
  await expect(runRow(page, last)).toContainText("det broken");
  // A selected run's label can also be clicked to rename it.
  await runRow(page, last).locator(".run-label").click();
  await page.getByRole("textbox", { name: "Run label" }).press("Escape");
  await expect(runRow(page, last)).toContainText("det broken");

  // Compare the first run with the last: code diff, claim change, object facts.
  await runRow(page, first).click();
  await runRow(page, last).click({ modifiers: ["Shift"] });
  await page.getByRole("button", { name: "Compare" }).click();
  const sheet = page.getByRole("dialog", { name: "Runs" });
  await expect(sheet).toContainText(`Compare run ${first} → ${last}`);
  await expect(sheet.locator(".d-del")).toContainText("check det(A) == -2");
  await expect(sheet.locator(".d-add")).toContainText("check det(A) == -3");
  await expect(sheet.locator(".cmp-claim", { hasText: "det(A) == -3" })).toContainText("✗");
  await page.keyboard.press("Escape");
  await expect(sheet).toBeHidden();

  // Open the first run: its text, read-only, with its outputs and claims.
  await runRow(page, first).dblclick();
  const banner = page.getByRole("region", { name: `Viewing run ${first}` });
  await expect(banner).toBeVisible();
  await expect(banner).toContainText("by you");
  const old = page.locator(".run-viewer");
  await expect(old.locator(".cm-content")).toContainText("check det(A) == -2");
  await expect(old.locator(".cm-content")).toHaveAttribute("contenteditable", "false");
  await expect(old.locator(".out-claim", { hasText: "det(A) == -2" })).toBeVisible();
  await expect(page.locator(".editor-host:not(.run-viewer)")).toBeHidden();

  // Restore its code: the scratchpad gets the old text back.
  await banner.getByRole("button", { name: "Restore this code" }).click();
  await expect(banner).toBeHidden();
  await expect(page.locator(".editor-host .cm-content").first()).toContainText("check det(A) == -2");
  await expect(page.locator(".editor-host .cm-content").first()).not.toContainText("check det(A) == -3");

  // Back to current from another run.
  await runRow(page, last).dblclick();
  await expect(page.getByRole("region", { name: `Viewing run ${last}` })).toContainText("det broken");
  await page.getByRole("button", { name: "Back to current" }).click();
  await expect(page.locator(".run-banner")).toBeHidden();
  await expect(page.locator(".editor-host").first()).toBeVisible();
});

test("freeze a view as a figure: a framed picture with a caption, kept in the text", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const embed = page.locator(".cm-embed .embed[data-view-block]").first();
  await embed.scrollIntoViewIfNeeded();
  await expect(embed.locator("canvas").first()).toBeVisible({ timeout: 20_000 });
  await page.waitForTimeout(500);
  await embed.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "Copy as snapshot" }).isVisible();
  await page.getByRole("menuitem", { name: "Freeze as figure" }).click();
  const fig = page.locator("figure.figure").first();
  await expect(fig).toBeVisible({ timeout: 15_000 });
  await expect(fig.locator(".figure-tag")).toHaveText("frozen");
  await expect(fig.locator("figcaption")).toContainText("Phase plane of");
  const img = fig.locator(".figure-body img");
  await expect(img).toBeVisible({ timeout: 15_000 });
  expect(await img.evaluate((el: HTMLImageElement) => el.naturalWidth)).toBeGreaterThan(100);
  // The block is in the text, below the view.
  const text = await page.evaluate(() => (window as unknown as { __editor: import("@codemirror/view").EditorView }).__editor.state.doc.toString());
  expect(text).toMatch(/::: view \{#v_[^\n]*\n[\s\S]*?:::\n\n::: figure \{#f_\S+ from="v_\S+" snap="snap_\S+"\}\nPhase plane of \$F\$/);

  // After a reload the picture comes from the engine's stored snapshot.
  await page.reload();
  const again = page.locator("figure.figure").first();
  await again.scrollIntoViewIfNeeded({ timeout: 20_000 });
  await expect(again.locator(".figure-body img")).toBeVisible({ timeout: 15_000 });
  await expect(again.locator(".figure-head")).toContainText("Phase plane");
});

test("export as HTML, with the code and the live views as pictures", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const embed = page.locator(".cm-embed .embed[data-view-block]").first();
  await embed.scrollIntoViewIfNeeded();
  await expect(embed.locator("canvas").first()).toBeVisible({ timeout: 20_000 });
  await page.keyboard.press("Meta+Shift+E");
  const dialog = page.getByRole("dialog", { name: "Export as HTML" });
  await expect(dialog).toBeVisible();
  await dialog.getByLabel("Include code").check();
  await dialog.getByRole("button", { name: "Export", exact: true }).click();
  await expect(page.locator(".toast", { hasText: "Exported export/first.html" })).toBeVisible({ timeout: 30_000 });
  const html = fs.readFileSync(`${eng.dir}/export/first.html`, "utf8");
  expect(html).toContain("First native scratchpad");
  expect(html).toContain("jacobian(F, (0, 0))"); // the code
  expect(html).toMatch(/<figure class="view"><img src="data:image\/png;base64,/);

  // Also from the command palette.
  await page.keyboard.press("Meta+k");
  await page.getByPlaceholder("Search or run a command…").fill("export as html");
  await page.keyboard.press("Enter");
  await expect(dialog).toBeVisible();
  await dialog.getByLabel("Include code").uncheck();
  await dialog.getByLabel("Path in the workspace").fill("export/no-code.html");
  await dialog.getByRole("button", { name: "Export", exact: true }).click();
  await expect(page.locator(".toast", { hasText: "Exported export/no-code.html" })).toBeVisible({ timeout: 30_000 });
  expect(fs.readFileSync(`${eng.dir}/export/no-code.html`, "utf8")).not.toContain("jacobian(F, (0, 0))");
});
