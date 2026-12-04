// Courses from a folder: the Courses dialog previews a course source, says what it holds,
// installs it, and the course shows in the Lessons panel.
import { test, expect } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
let src: string;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7440 + info.workerIndex);
  src = fs.mkdtempSync(path.join(os.tmpdir(), "theorize-course-"));
  const c = path.join(src, "arith");
  fs.mkdirSync(c);
  fs.writeFileSync(path.join(c, "course.toml"), 'title = "Arithmetic"\nlessons = ["01-sums.md"]\n');
  fs.writeFileSync(
    path.join(c, "01-sums.md"),
    '# Sums\n\n::: exercise {#sum title="Add"}\nWhat is 1 + 1?\n:::\n\n```th {answer=sum}\ns = ???\n```\n\n```th {check=sum hide=code}\ncheck s == 2 "s = 1 + 1"\n```\n',
  );
});
test.afterAll(() => {
  eng?.stop();
  fs.rmSync(src, { recursive: true, force: true });
});

test("add a course from a folder, then open its lesson", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await page.locator(".titlebar").getByText("Search or run a command").click().catch(() => page.keyboard.press("ControlOrMeta+p"));
  await page.getByPlaceholder("Search or run a command…").fill("Add courses");
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Courses" });
  await dialog.getByLabel("Course source").fill(src);
  await dialog.getByRole("button", { name: "Preview" }).click();
  const preview = dialog.getByLabel("What this source holds");
  await expect(preview).toContainText("Arithmetic");
  await expect(preview).toContainText("courses/arith");
  await dialog.getByRole("button", { name: "Install" }).click();
  await expect(dialog.locator(".courses-source")).toContainText("arith");
  await dialog.getByRole("button", { name: "Close" }).click();
  const lesson = page.locator('[data-lesson="courses/arith/01-sums.md"]');
  await expect(lesson).toBeVisible();
  await lesson.click();
  await expect(page.getByRole("tab", { name: /01-sums\.md/ })).toBeVisible();
  expect(fs.existsSync(path.join(eng.dir, "courses/arith/01-sums.md"))).toBe(true);
});
