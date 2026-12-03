// Quizzes (help/lessons/quizzes.md): nothing is marked while you work; Submit scores the
// quiz, marks each question and unlocks the solutions; the Lessons panel shows the best
// score; Quiz me sends the quiz skill to the agent, shown as a short message and a chip.

import { expect, test, type Page } from "@playwright/test";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7600 + info.workerIndex, "lessons");
});
test.afterAll(() => eng?.stop());

const LESSON = "courses/linear-algebra/01-vectors.md";
const QUIZ = "quizzes/linear-algebra/01-vectors-1.md";
const SHOTS = process.env.THEORIZE_SHOTS;

/** Replace the `???` of an exercise's answer cell with `text`. */
async function answer(page: Page, n: number, text: string) {
  const hole = page.locator(".cm-answer-hole").nth(n);
  await hole.click();
  await page.keyboard.press("End");
  for (let i = 0; i < 3; i++) await page.keyboard.press("Backspace");
  await page.keyboard.type(text);
}

test("a quiz: unmarked while answering; Submit scores, marks and unlocks; the panel shows the best", async ({ page }) => {
  await page.goto(eng.url(QUIZ));
  await expect(page.getByRole("tab", { name: /01-vectors-1\.md/ })).toBeVisible();
  const card = page.getByRole("region", { name: "Quiz", exact: true });
  await expect(card).toContainText("Quiz on Vectors");
  await expect(card).toContainText("2 questions");
  await expect(card).toContainText("not submitted yet");
  await page.getByRole("button", { name: "Run", exact: true }).click();

  const q1 = page.locator('.exercise[data-exercise="q1"]');
  const q2 = page.locator('.exercise[data-exercise="q2"]');
  await expect(q1).toContainText("Question 1");
  await expect(q1.locator(".ex-status")).toHaveAttribute("data-status", "unanswered");
  // Solutions are locked until the quiz is submitted; hints aren't.
  await expect(page.getByRole("button", { name: "Show solution" })).toHaveCount(0);
  await expect(page.getByText("The solution unlocks when you submit the quiz").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Show hint" })).toHaveCount(1);

  // One right, one wrong: both just "answered", and the checks show no ✓ or ✗.
  await answer(page, 0, "(0, -15)");
  await answer(page, 0, '"c"');
  await expect(q1.locator(".ex-status")).toHaveAttribute("data-status", "answered");
  await expect(q2.locator(".ex-status")).toHaveAttribute("data-status", "answered");
  const check1 = page.locator('.check-cell[data-check="q1"]');
  const check2 = page.locator('.check-cell[data-check="q2"]');
  await expect(check1.locator(".out-claim.masked")).toContainText("a − 2b", { timeout: 20_000 });
  await expect(check2.locator(".out-claim.masked")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator(".check-cell .out-claim.pass, .check-cell .out-claim.fail")).toHaveCount(0);
  await expect(page.locator(".exercise .ex-status.done, .exercise .ex-status.wrong")).toHaveCount(0);
  // Nor does the explorer's Claims list.
  const claims = page.getByRole("region", { name: "Claims" });
  await expect(claims.locator(".ex-row.claim", { hasText: "a − 2b" })).toHaveClass(/masked/);
  await expect(claims.locator(".ex-row.claim", { hasText: "a − 2b" })).not.toContainText("✓");
  // Nor do its runs' tallies.
  await expect(page.locator(".ex-row.run").first()).toBeVisible();
  await expect(page.locator(".ex-row.run .run-tally")).toHaveCount(0);
  if (SHOTS) {
    await page.screenshot({ path: `${SHOTS}/quiz-before-submit.png` });
    await page.locator(".cm-scroller").evaluate((e) => (e.scrollTop = 0));
    await page.screenshot({ path: `${SHOTS}/quiz-before-submit-top.png` });
  }

  // Submit: the score, each question marked, solutions unlocked.
  await card.getByRole("button", { name: "Submit", exact: true }).click();
  await expect(card.getByLabel("Score")).toContainText("1 / 2", { timeout: 20_000 });
  await expect(q1.locator(".ex-status")).toHaveAttribute("data-status", "done");
  await expect(q1.locator(".ex-status")).toContainText("right");
  await expect(q2.locator(".ex-status")).toHaveAttribute("data-status", "wrong");
  await expect(check2.locator(".out-claim.fail")).toBeVisible();
  await expect(card.getByRole("button", { name: /Review with the agent/ })).toBeVisible();
  await expect(card.getByRole("button", { name: "Next quiz" })).toBeVisible();
  await page.getByRole("button", { name: "Show solution" }).nth(1).click();
  await expect(page.getByRole("complementary", { name: "Solution" }).first()).toContainText("(b)");
  if (SHOTS) {
    await page.screenshot({ path: `${SHOTS}/quiz-submitted.png` });
    await page.locator(".cm-scroller").evaluate((e) => (e.scrollTop = 0));
    await page.screenshot({ path: `${SHOTS}/quiz-submitted-top.png` });
  }

  // The Lessons panel: the quiz under its lesson, and the lesson's best score.
  const quizRow = page.locator(`.lesson-quiz[data-quiz="${QUIZ}"]`);
  await expect(quizRow).toContainText("Quiz 1");
  await expect(quizRow).toContainText("best 1/2", { timeout: 20_000 });
  await expect(page.locator(`.lesson-row[data-lesson="${LESSON}"] .lesson-best`)).toHaveText("1/2");

  // Change an answer: the marks are no longer current until submitted again.
  await page.locator(".cm-line", { hasText: 'q2 = "c"' }).click();
  await page.keyboard.press("End");
  for (let i = 0; i < 3; i++) await page.keyboard.press("Backspace");
  await page.keyboard.type('"b"');
  await expect(card).toContainText("changed since you submitted — submit again", { timeout: 20_000 });
  if (SHOTS) await card.screenshot({ path: `${SHOTS}/quiz-changed-card.png` });
  await expect(q2.locator(".ex-status")).toHaveAttribute("data-status", "answered");
  await card.getByRole("button", { name: "Submit again" }).click();
  await expect(card.getByLabel("Score")).toContainText("2 / 2", { timeout: 20_000 });
  await expect(q2.locator(".ex-status")).toHaveAttribute("data-status", "done");
  await expect(quizRow).toContainText("best 2/2", { timeout: 20_000 });
  if (SHOTS) {
    await page.locator(".cm-scroller").evaluate((e) => (e.scrollTop = 0));
    await page.screenshot({ path: `${SHOTS}/quiz-resubmitted-top.png` });
  }
});

test("Quiz me sends the quiz skill to the agent; the transcript shows the short request", async ({ page }) => {
  // The mock agent, not one that happens to be installed on this machine.
  await page.addInitScript(() => localStorage.setItem("theorize.agent.default", "custom:Mock"));
  await page.goto(eng.url(LESSON));
  await expect(page.getByRole("tab", { name: /01-vectors\.md/ })).toBeVisible();
  await page.getByRole("region", { name: "Lesson", exact: true }).getByRole("button", { name: "Quiz me" }).click();

  const panel = page.locator(".ag-panel");
  const msg = panel.locator(".tx-user").first();
  await expect(msg).toContainText(`Quiz me on Vectors (${LESSON})`, { timeout: 30_000 });
  await expect(msg.locator(".skill-chip")).toHaveText("quiz skill");
  await expect(msg).not.toContainText("You are examining");
  // It reached the agent: the mock answers (it only acts on doc=… prompts).
  await expect(panel).toContainText("Tell me which scratchpad", { timeout: 30_000 });
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/quiz-me.png` });

  // Next quiz, from a submitted quiz, goes to the same session (the skill isn't sent again).
  await page.locator(`.lesson-quiz[data-quiz="${QUIZ}"]`).click();
  await expect(page.getByRole("tab", { name: /01-vectors-1\.md/ })).toBeVisible();
  await page.getByRole("region", { name: "Quiz", exact: true }).getByRole("button", { name: "Next quiz" }).click();
  const next = panel.locator(".tx-user", { hasText: `I submitted ${QUIZ}` });
  await expect(next).toBeVisible({ timeout: 30_000 });
  await expect(next.locator(".skill-chip")).toHaveCount(0);
  await expect(panel.locator(".tx-user")).toHaveCount(2);
});
