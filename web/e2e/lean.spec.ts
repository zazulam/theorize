// The Lean add-on's L0: add it in Settings › Add-ons (nothing downloads), link a paper to
// a folder Lean companion, see statements its tags link as formalized, open a
// declaration's source beside the paper, link another by hand, then remove the add-on:
// the links stay and show as formalized (not opened). Everything is made up.
import { test, expect, type Page } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "theorize-lean-"));
const companion = path.join(tmp, "boxes-lean");
const dataDir = path.join(tmp, "appdata");

const MAIN = `import Boxes.Basic

namespace Boxes

/-- Every box holds a small thing.
paper: lemma-1.2 -/
theorem holds_small (b : Box) : ∃ t, fits t b := by
  sorry

end Boxes
`;
const BASIC = `namespace Boxes
structure Thing where
  size : Nat
structure Box where
  room : Nat
def fits (t : Thing) (b : Box) : Prop := t.size ≤ b.room
end Boxes
`;

test.beforeAll(async ({}, info) => {
  fs.mkdirSync(path.join(companion, "Boxes"), { recursive: true });
  fs.writeFileSync(path.join(companion, "Boxes/Main.lean"), MAIN);
  fs.writeFileSync(path.join(companion, "Boxes/Basic.lean"), BASIC);
  eng = await startEngine(7740 + info.workerIndex, "basics", undefined, { dataDir });
  const paper = path.join(eng.dir, "papers/small-things");
  fs.mkdirSync(paper, { recursive: true });
  fs.writeFileSync(path.join(paper, "paper.toml"), 'title = "Small things"\nadded = "2026-01-01"\n');
  fs.writeFileSync(
    path.join(paper, "statements.toml"),
    [
      '[[statement]]\nid = "def-1.1"\nkind = "def"\nname = "Definition"\nnumber = "1.1"\ntext = "A thing fits in a box when it is no larger than the room."\norigin = "reader"\n',
      '[[statement]]\nid = "lemma-1.2"\nkind = "lemma"\nname = "Lemma"\nnumber = "1.2"\ntext = "Every box holds a small thing."\norigin = "reader"\n',
    ].join("\n"),
  );
});
test.afterAll(() => {
  eng?.stop();
  fs.rmSync(tmp, { recursive: true, force: true });
});

const palette = async (page: Page, cmd: string) => {
  await page.locator(".titlebar").getByText("Search or run a command").click();
  await page.getByPlaceholder("Search or run a command…").fill(cmd);
  await page.keyboard.press("Enter");
};

test("add the Lean add-on, link a companion and statements, then remove the add-on", async ({ page }) => {
  page.on("dialog", (d) => void d.accept());
  await page.goto(eng.url());
  await palette(page, "Show the paper pane");
  const pane = page.getByRole("region", { name: "Paper" });
  await expect(pane.locator(".paper-title")).toHaveText("Small things");
  const lemma = pane.locator('[data-statement="lemma-1.2"]');
  const def = pane.locator('[data-statement="def-1.1"]');
  await expect(lemma.locator(".paper-status.formalized")).toHaveCount(0);

  // Settings › Add-ons: Lean, not added; its Checking part isn't available yet.
  await palette(page, "Settings: Add-ons");
  const settings = page.getByRole("dialog", { name: "Settings" });
  await expect(settings.getByRole("tab", { name: "Add-ons" })).toHaveAttribute("aria-selected", "true");
  const lean = settings.getByRole("region", { name: "Lean add-on" });
  await expect(lean.locator(".addon-state")).toHaveText("Not added");
  await expect(lean).toContainText("Checking");
  await expect(lean).toContainText("Not available yet");
  await lean.getByRole("button", { name: "Add", exact: true }).click();
  await expect(lean.locator(".addon-state")).toHaveText("Added");
  await expect(lean).toContainText("used");
  expect(fs.existsSync(path.join(dataDir, "addons/lean/addon.toml"))).toBe(true);
  await settings.getByRole("button", { name: "Close" }).click();

  // Link the paper to its companion: the docstring's tag links the lemma.
  await pane.getByRole("button", { name: "Lean…" }).click();
  const sheet = page.getByRole("dialog", { name: "Lean companion" });
  await sheet.getByLabel("Lean companion source").fill(companion);
  await sheet.getByRole("button", { name: "Link", exact: true }).click();
  await expect(sheet).toContainText("4 declarations in 2 files");
  await sheet.getByRole("button", { name: "Close" }).click();
  await expect(lemma.locator(".paper-status.formalized")).toHaveText("formalized");
  const toml = fs.readFileSync(path.join(eng.dir, "theorize.toml"), "utf8");
  expect(toml).toContain("[[lean.companions]]");

  // Its source opens beside the paper, read-only, at the declaration.
  await lemma.locator(".paper-st-row").click();
  await lemma.getByRole("button", { name: "Boxes.holds_small" }).click();
  const source = pane.getByRole("region", { name: "Lean source" });
  await expect(source.locator(".cm-content")).toContainText("theorem holds_small");
  await expect(source.locator(".lean-decl-line")).toHaveCount(4);
  await expect(source.locator(".cm-content")).toHaveAttribute("contenteditable", "false");
  await source.getByRole("button", { name: "Close the Lean source" }).click();
  await expect(source).toHaveCount(0);

  // The definition, linked by hand from the declarations.
  await def.locator(".paper-st-row").click();
  await def.getByRole("button", { name: "Link to a Lean declaration…" }).click();
  await def.getByLabel("Search declarations").fill("fits");
  await expect(def.getByRole("option").first()).toContainText("Boxes.fits");
  await def.getByLabel("Search declarations").press("Enter");
  await expect(def.locator(".paper-status.formalized")).toBeVisible();
  const stored = fs.readFileSync(path.join(eng.dir, "papers/small-things/statements.toml"), "utf8");
  expect(stored).toContain('lean = "Boxes.fits"');
  expect(stored).toContain('lean = "Boxes.holds_small"');

  // Removing the add-on deletes its folder only; the links stay, not opened.
  await page.keyboard.press("ControlOrMeta+,");
  await lean.getByRole("button", { name: "Remove" }).click();
  await expect(lean.locator(".addon-state")).toHaveText("Not added");
  expect(fs.existsSync(path.join(dataDir, "addons/lean"))).toBe(false);
  await settings.getByRole("button", { name: "Close" }).click();
  await expect(lemma.locator(".paper-status.formalized")).toHaveText("formalized (not opened)");
  await expect(def).toContainText("Not opened: needs the Lean add-on");
  expect(fs.readFileSync(path.join(eng.dir, "theorize.toml"), "utf8")).toContain("[[lean.companions]]");
});
