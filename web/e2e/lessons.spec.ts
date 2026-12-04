// Lessons (help/lessons/learning.md): an exercise waits, an answer turns it ✓, hints
// unfold, checks don't give the answer away, and the Lessons panel shows progress.

import { expect, test } from "@playwright/test";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7500 + info.workerIndex, "lessons");
});
test.afterAll(() => eng?.stop());

const LESSON = "courses/linear-algebra/01-vectors.md";

test("an exercise: to do, answer it, ✓; a hint; the panel's progress", async ({ page }) => {
  await page.goto(eng.url(LESSON));
  await expect(page.getByRole("tab", { name: /01-vectors\.md/ })).toBeVisible();
  // Run once, so the explanation's claims pass and the checks wait for an answer.
  await page.getByRole("button", { name: "Run", exact: true }).click();

  const sum = page.locator('.exercise[data-exercise="sum"]');
  await expect(sum).toContainText("Exercise 1");
  await expect(sum).toContainText("Adding vectors");
  await expect(sum.locator(".ex-status")).toHaveAttribute("data-status", "todo");
  await expect(sum.locator(".ex-status")).toContainText("to do");
  // The prompt is prose with maths, and the check shows no code.
  await expect(sum.locator(".katex").first()).toBeVisible();
  const check = page.locator('.check-cell[data-check="sum"]');
  await expect(check).toBeVisible();
  await expect(check).toContainText("waiting for your answer", { timeout: 20_000 });
  await expect(page.locator(".cm-content")).not.toContainText("check s == (1, 8)");

  // The Lessons panel lists the course with nothing done yet.
  const row = page.locator(`.lesson-row[data-lesson="${LESSON}"]`);
  await expect(row).toContainText("Vectors");
  await expect(row.locator(".lesson-count")).toHaveText("0/2");

  // A hint unfolds.
  const hint = page.getByRole("button", { name: "Show hint" }).first();
  await hint.click();
  await expect(page.getByRole("complementary", { name: "Hint" }).first()).toContainText("Add the first components");

  // Answer wrongly: ✗, and the check names what's tested without the expected value.
  await expect(page.locator(".cm-answer-label").first()).toHaveText("your answer");
  const placeholder = page.locator(".cm-answer-hole").first();
  await placeholder.click();
  await page.keyboard.press("End");
  for (let i = 0; i < 3; i++) await page.keyboard.press("Backspace");
  await page.keyboard.type("(1, 9");
  await expect(sum.locator(".ex-status")).toHaveAttribute("data-status", "wrong", { timeout: 20_000 });
  await expect(check).toContainText("s = a + b");
  await expect(check).not.toContainText("(1, 8)");

  // Put it right: ✓.
  await page.keyboard.press("Backspace");
  await page.keyboard.type("8");
  await expect(sum.locator(".ex-status")).toHaveAttribute("data-status", "done", { timeout: 20_000 });
  await expect(sum.locator(".ex-status")).toContainText("done");
  await expect(row.locator(".lesson-count")).toHaveText("1/2", { timeout: 20_000 });

  // Comparing the wrong run with the right one: the check's values stay hidden there too.
  const runs = page.locator(".ex-row.run");
  await runs.nth(0).click();
  await runs.nth(1).click({ modifiers: ["Shift"] });
  await page.getByRole("button", { name: "Compare" }).click();
  const sheet = page.getByRole("dialog", { name: "Runs" });
  const claimRow = sheet.locator(".cmp-claim", { hasText: "s = a + b" }).first();
  await expect(claimRow).toContainText("✓", { timeout: 20_000 });
  await expect(claimRow).not.toContainText("(1, 8)");
  await sheet.getByRole("button", { name: "Close" }).click();

  // The solution unfolds on request; then the check's values show.
  await page.getByRole("button", { name: "Show solution" }).first().click();
  await expect(page.getByRole("complementary", { name: "Solution" }).first()).toContainText("s = (1, 8)");
});

test("the command palette opens the Lessons panel", async ({ page }) => {
  await page.goto(eng.url(LESSON));
  await expect(page.getByRole("tab", { name: /01-vectors\.md/ })).toBeVisible();
  await page.getByRole("region", { name: "Lessons" }).getByRole("button", { name: "Lessons" }).click(); // fold it
  await expect(page.locator(".lesson-row")).toHaveCount(0);
  await page.keyboard.press("Meta+k");
  await page.getByPlaceholder("Search or run a command…").fill("open lessons");
  await page.keyboard.press("Enter");
  await expect(page.locator(`.lesson-row[data-lesson="${LESSON}"]`)).toBeVisible();
});

test("Help on an exercise asks the agent to tutor it, with the tutor skill", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("theorize.agent.default", "custom:Mock"));
  await page.goto(eng.url(LESSON));
  await expect(page.getByRole("tab", { name: /01-vectors\.md/ })).toBeVisible();
  // (The first test solves `sum`; Help shows only on exercises not done yet.)
  const ex = page.locator('.exercise[data-exercise="length"]');
  await ex.getByRole("button", { name: "Help" }).click();
  const msg = page.locator(".ag-panel .tx-user").first();
  await expect(msg).toContainText(`Help me with exercise 2, “A length” (#length) in ${LESSON}`, { timeout: 30_000 });
  await expect(msg).toContainText("don't give me the answer");
  await expect(msg.locator(".skill-chip")).toHaveText("tutor skill");
});
