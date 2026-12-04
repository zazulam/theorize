// Records the animated GIFs in assets/readme/ from examples/showcase, in the real app UI
// against a real engine: `just media` (needs `cargo build -p theorize-cli` and gifski).
//
// Each recording steps a slider slowly through its range and back, holding at both ends,
// and saves one frame per step; gifski then plays them back at FPS.
import { test, expect, type Page } from "@playwright/test";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startEngine, type DevEngine } from "../e2e/engine";

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), "../..");
const OUT = path.join(ROOT, "assets/readme");
const FPS = 12;
const STEPS = 72; // frames each way: a 6 s sweep at 12 fps
const HOLD = 18; // frames held at each end: 1.5 s

let eng: DevEngine;
test.beforeAll(async () => {
  eng = await startEngine(7480, "showcase");
});
test.afterAll(() => eng?.stop());

async function settle(page: Page, ms: number) {
  await page.waitForTimeout(ms);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

/** Sweep `param` (slider positions 0..1) from `from` to `to` and back, one frame a step. */
async function record(page: Page, name: string, param: string, from: number, to: number, stepMs: number) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `theorize-media-${name}-`));
  const slider = page.locator(`.param[data-param="${param}"] input[type=range]`);
  let n = 0;
  const frame = async () => {
    await page.screenshot({ path: path.join(dir, `f${String(n++).padStart(4, "0")}.png`) });
  };
  const sweep = async (a: number, b: number) => {
    for (let k = 0; k <= STEPS; k++) {
      // Ease in and out, so the motion slows near the ends instead of bouncing.
      const t = (1 - Math.cos((Math.PI * k) / STEPS)) / 2;
      await slider.fill(String(a + (b - a) * t));
      await settle(page, stepMs);
      await frame();
    }
    for (let k = 0; k < HOLD; k++) await frame();
  };
  await slider.fill(String(from));
  await settle(page, 1500);
  for (let k = 0; k < HOLD; k++) await frame();
  await sweep(from, to);
  await sweep(to, from);
  const frames = fs.readdirSync(dir).filter((f) => f.endsWith(".png")).sort().map((f) => path.join(dir, f));
  execFileSync("gifski", ["--fps", String(FPS), "--width", "1080", "--quality", "80", "-o", path.join(OUT, `${name}.gif`), ...frames], { stdio: "inherit" });
  fs.rmSync(dir, { recursive: true, force: true });
}

async function open(page: Page, doc: string, kind: string) {
  await page.goto(eng.url(doc));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator(`.view-area [data-view-kind="${kind}"] canvas`).first()).toBeVisible({ timeout: 30_000 });
}

test("ODE: the Van der Pol limit cycle as mu grows", async ({ page }) => {
  await open(page, "scratch/van-der-pol.md", "phase");
  await expect(page.locator(".ex-row.claim", { hasText: "trace at the origin is μ" })).toContainText("✓", { timeout: 30_000 });
  // Zoom out so the cycle stays in frame as it stretches, then start three trajectories
  // (the Trajectory tool is on by default): one inside the cycle, two outside.
  const canvas = page.locator('.view-area [data-view-kind="phase"] canvas').first();
  const box = (await canvas.boundingBox())!;
  const at = (fx: number, fy: number) => [box.x + box.width * fx, box.y + box.height * fy] as const;
  await page.mouse.move(...at(0.5, 0.5));
  for (let k = 0; k < 6; k++) {
    await page.mouse.wheel(0, 120);
    await settle(page, 150);
  }
  for (const [fx, fy] of [[0.57, 0.44], [0.12, 0.12], [0.88, 0.88]] as const) {
    await page.mouse.click(...at(fx, fy));
    await settle(page, 300);
  }
  await page.mouse.move(box.x + box.width + 40, box.y + 20); // keep the cursor out of frame
  // mu = 0.1 + 3.9 * position: from about 0.5 to 3.
  await record(page, "van-der-pol", "mu", 0.1, 0.75, 220);
});

test("Complex plane: two poles move past the cube roots of unity", async ({ page }) => {
  await open(page, "scratch/complex-poles.md", "domain-colouring");
  // c = -1.2 + 2.4 * position: from about -1 to 1.
  await record(page, "complex-poles", "c", 0.08, 0.92, 120);
});
