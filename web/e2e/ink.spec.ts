// Ink blocks: insert one from the `/` menu, draw, the strokes are saved beside the
// document, undo works, and the handwriting is there again after a reload.
import { test, expect, type Page } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7460 + info.workerIndex);
});
test.afterAll(() => eng?.stop());

async function stroke(page: Page, box: { x: number; y: number; width: number; height: number }, from: [number, number], to: [number, number]) {
  await page.mouse.move(box.x + box.width * from[0], box.y + box.height * from[1]);
  await page.mouse.down();
  for (let i = 1; i <= 10; i++) {
    const t = i / 10;
    await page.mouse.move(box.x + box.width * (from[0] + (to[0] - from[0]) * t), box.y + box.height * (from[1] + (to[1] - from[1]) * t));
  }
  await page.mouse.up();
}

const inkFiles = () => {
  const dir = path.join(eng.dir, "ink");
  return fs.existsSync(dir) ? fs.readdirSync(dir).filter((f) => f.endsWith(".json")) : [];
};

test("handwriting: insert, draw, saved, undo, reload", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await expect(page.getByRole("tab", { name: /first\.md/ })).toBeVisible();
  // Put the cursor at the end of the last line (keyboard shortcuts for "end of document"
  // vary by platform), then insert a handwriting block from the / menu.
  const scroller = page.locator(".cm-scroller");
  await scroller.evaluate((e) => (e.scrollTop = e.scrollHeight));
  await page.locator(".cm-line").last().click();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await page.keyboard.type("/Handwr");
  await page.getByRole("option", { name: /Handwriting/ }).click();

  const pad = page.locator(".ink-block");
  await expect(pad).toBeVisible({ timeout: 10_000 });
  const canvas = pad.locator("canvas");
  // Wait for the scratchpad's outputs to arrive (it runs on opening) and the page to stop
  // growing, so the sheet doesn't move under the pointer mid-stroke.
  let last = -1;
  await expect
    .poll(
      async () => {
        const h = await page.locator(".cm-scroller").evaluate((e) => e.scrollHeight);
        const same = h === last;
        last = h;
        return same;
      },
      { intervals: [500], timeout: 20_000 },
    )
    .toBe(true);
  await canvas.scrollIntoViewIfNeeded();
  let box = (await canvas.boundingBox())!;
  await stroke(page, box, [0.1, 0.3], [0.4, 0.5]);
  box = (await canvas.boundingBox())!;
  await stroke(page, box, [0.5, 0.3], [0.8, 0.6]);
  await expect(canvas).toHaveAttribute("aria-label", "Handwriting, 2 strokes");
  if (process.env.SHOTS) await pad.screenshot({ path: `${process.env.SHOTS}/ink.png` });

  // Saved to ink/<id>.json, and the document holds only the block.
  await expect.poll(() => inkFiles().length, { timeout: 10_000 }).toBe(1);
  const file = path.join(eng.dir, "ink", inkFiles()[0]);
  await expect.poll(() => JSON.parse(fs.readFileSync(file, "utf8")).strokes.length, { timeout: 10_000 }).toBe(2);
  const id = inkFiles()[0].replace(/\.json$/, "");
  await expect.poll(() => fs.readFileSync(path.join(eng.dir, "scratch/first.md"), "utf8"), { timeout: 10_000 }).toContain(`::: ink {#${id} height=360}`);

  // Undo takes the last stroke away, and that's saved too.
  await pad.getByRole("button", { name: "Undo stroke" }).click();
  await expect(canvas).toHaveAttribute("aria-label", "Handwriting, 1 strokes");
  await expect.poll(() => JSON.parse(fs.readFileSync(file, "utf8")).strokes.length, { timeout: 10_000 }).toBe(1);

  // The eraser removes a stroke it touches.
  await pad.getByRole("button", { name: "Eraser" }).click();
  box = (await canvas.boundingBox())!;
  await stroke(page, box, [0.25, 0.2], [0.25, 0.6]);
  await expect(canvas).toHaveAttribute("aria-label", "Handwriting, 0 strokes");
  await pad.getByRole("button", { name: "Undo stroke" }).click();
  await expect(canvas).toHaveAttribute("aria-label", "Handwriting, 1 strokes");

  // After a reload the handwriting is back, even straight after the last change (a save
  // still waiting goes out when the page goes away).
  await page.reload();
  await expect(page.getByRole("tab", { name: /first\.md/ })).toBeVisible();
  // The editor only draws lines near the viewport: scroll to the end, where the block is.
  await expect(async () => {
    await page.locator(".cm-scroller").evaluate((e) => (e.scrollTop = e.scrollHeight));
    await expect(page.locator(".ink-block canvas")).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 15_000 });
  await expect(page.locator(".ink-block canvas")).toHaveAttribute("aria-label", "Handwriting, 1 strokes", { timeout: 15_000 });
});

test("Recognise sends the handwriting to the agent with the handwriting skill", async ({ page }) => {
  // The mock agent (it doesn't take images, so the image stays out and it uses read_ink).
  await page.addInitScript(() => localStorage.setItem("theorize.agent.default", "custom:Mock"));
  const id = "ink_01JZ0000000000000000000009";
  fs.writeFileSync(path.join(eng.dir, "scratch/hand.md"), `# Hand\n\n::: ink {#${id} height=300}\n:::\n`);
  fs.mkdirSync(path.join(eng.dir, "ink"), { recursive: true });
  fs.writeFileSync(
    path.join(eng.dir, "ink", `${id}.json`),
    JSON.stringify({ v: 1, strokes: [{ color: "#1f2937", width: 2.6, points: [[100, 100, 0.5], [300, 160, 0.5]] }] }),
  );
  await page.goto(eng.url("scratch/hand.md"));
  const pad = page.locator(`.ink-block[data-ink="${id}"]`);
  await expect(pad.locator("canvas")).toHaveAttribute("aria-label", "Handwriting, 1 strokes", { timeout: 15_000 });
  await pad.getByRole("button", { name: /Recognise/ }).click();

  const panel = page.locator(".ag-panel");
  const msg = panel.locator(".tx-user").first();
  await expect(msg).toContainText(`Transcribe my handwriting in ink block ${id} of scratch/hand.md`, { timeout: 30_000 });
  await expect(msg.locator(".skill-chip")).toHaveText("handwriting skill");
  await expect(msg).not.toContainText("Transcribe what is written");
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/recognise.png` });
});

test("handwriting written elsewhere: opening the scratchpad offers to review it", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("theorize.agent.default", "custom:Mock"));
  // As if synced from an iPad: the scratchpad and its handwriting, never reviewed.
  const a = "ink_01JZ0000000000000000000011";
  const b = "ink_01JZ0000000000000000000012";
  fs.writeFileSync(path.join(eng.dir, "scratch/ipad.md"), `# From the iPad\n\n::: ink {#${a} height=300}\n:::\n\n::: ink {#${b} height=300}\n:::\n`);
  fs.mkdirSync(path.join(eng.dir, "ink"), { recursive: true });
  const strokes = (x: number) => JSON.stringify({ v: 1, strokes: [{ color: "#1f2937", width: 2.6, points: [[x, 100, 0.5], [x + 200, 160, 0.5]] }] });
  fs.writeFileSync(path.join(eng.dir, "ink", `${a}.json`), strokes(100));
  fs.writeFileSync(path.join(eng.dir, "ink", `${b}.json`), strokes(300));

  await page.goto(eng.url("scratch/ipad.md"));
  const bar = page.getByRole("status", { name: "Handwriting to review" });
  await expect(bar).toContainText("2 handwriting sheets haven't been reviewed as text", { timeout: 15_000 });
  await expect(bar).toContainText("Check what your agent proposes before accepting it");
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/ink-review.png` });

  // Review with agent sends both sheets in one request.
  await bar.getByRole("button", { name: /Review with agent/ }).click();
  const msg = page.locator(".ag-panel .tx-user", { hasText: `ink blocks ${a}, ${b} (in that order) of scratch/ipad.md` });
  await expect(msg).toBeVisible({ timeout: 30_000 });
  // (The handwriting skill went with the earlier request in this agent session.)

  // Not needed: reviewed as they are; the bar stays gone after a reload.
  await bar.getByRole("button", { name: "Not needed" }).click();
  await expect(bar).toHaveCount(0);
  expect(JSON.parse(fs.readFileSync(path.join(eng.dir, "ink", `${a}.json`), "utf8")).reviewed).toBeTruthy();
  await page.reload();
  await expect(page.getByRole("tab", { name: /ipad\.md/ })).toBeVisible();
  await expect(page.locator(".ink-block").first()).toBeVisible({ timeout: 15_000 });
  await expect(page.getByRole("status", { name: "Handwriting to review" })).toHaveCount(0);

  // More writing on the iPad later: it asks again, as changed.
  fs.writeFileSync(path.join(eng.dir, "ink", `${a}.json`), JSON.stringify({ ...JSON.parse(strokes(100)), strokes: [...JSON.parse(strokes(100)).strokes, ...JSON.parse(strokes(500)).strokes], reviewed: JSON.parse(fs.readFileSync(path.join(eng.dir, "ink", `${a}.json`), "utf8")).reviewed }));
  await page.reload();
  await expect(page.getByRole("status", { name: "Handwriting to review" })).toContainText("1 handwriting sheet changed since you last reviewed it", { timeout: 15_000 });
});
