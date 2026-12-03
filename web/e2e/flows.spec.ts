// The product design's core flows (§7), end to end against a real engine.

import { expect, test, type Page } from "@playwright/test";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
test.beforeAll(async ({}, info) => {
  eng = await startEngine(7400 + info.workerIndex);
});
test.afterAll(() => eng?.stop());

const claim = (page: Page, label: string) => page.locator(".ex-row.claim", { hasText: label });

async function setSlider(page: Page, name: string, pos: number) {
  await page.locator(`.param[data-param="${name}"] input[type=range]`).fill(String(pos));
}

test("F1: open, run, see the phase plane, drag μ through the bifurcation", async ({ page }) => {
  await page.goto(eng.url("scratch/hopf-python.md"));
  await expect(page.getByRole("tab", { name: /hopf-python\.md/ })).toBeVisible();
  await page.getByRole("button", { name: "Run", exact: true }).click();
  // The first object's default view opens by itself.
  await expect(page.locator('.view-area [data-view-kind="phase"] canvas').first()).toBeVisible({ timeout: 30_000 });
  await expect(claim(page, "radius = sqrt(mu)")).toContainText("✓", { timeout: 30_000 });
  await expect(page.locator(".statusbar")).toContainText("Python ready");
  // μ < 0: no limit cycle; the claim becomes an error, the native claim still passes.
  await setSlider(page, "mu", 0.3); // μ = -0.4
  await expect(claim(page, "radius = sqrt(mu)")).toContainText("⚠", { timeout: 20_000 });
  await expect(claim(page, "trace is 2 mu")).toContainText("✓");
  await setSlider(page, "mu", 0.8); // μ = 0.6
  await expect(claim(page, "radius = sqrt(mu)")).toContainText("✓", { timeout: 20_000 });
  // …and remembers it failed at some value until the next run.
  await expect(claim(page, "radius = sqrt(mu)")).toContainText("failed at");
});

test("F3: an object opens its view; selecting a fixed point fills the inspector", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const obj = page.locator(".ex-row.obj", { hasText: "A" }).first();
  await expect(obj).toBeVisible({ timeout: 20_000 });
  await obj.click();
  await expect(page.locator(".view-area .view").first()).toBeVisible();
  await expect(page.locator(".inspector")).toContainText("det");
});

test("F4: sweep a param and summarise the claims", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator('.param[data-param="mu"]')).toBeVisible({ timeout: 20_000 });
  await page.locator('.param[data-param="mu"] summary').click();
  await page.getByRole("button", { name: "Sweep…" }).click();
  await page.getByRole("dialog", { name: "Sweep" }).getByRole("button", { name: "Sweep", exact: true }).click();
  await expect(page.locator(".sweep-summary")).toContainText("passes for 11 of 11 values", { timeout: 30_000 });
});

test("F6: runs are recorded and two can be compared", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const runs = page.locator(".ex-row.run");
  await expect(runs.nth(1)).toBeVisible({ timeout: 20_000 });
  // Address runs by number: the list can grow while we click.
  const [a, b] = [await runs.nth(0).getAttribute("data-run"), await runs.nth(1).getAttribute("data-run")];
  const row = (n: string | null) => page.locator(`.ex-row.run[data-run="${n}"]`);
  await row(a).click();
  await page.getByRole("button", { name: "Open run" }).click();
  await expect(page.locator(".run-banner")).toContainText(`Viewing run ${a}`);
  await expect(page.locator(".run-viewer")).toContainText("trace at the origin");
  await page.getByRole("button", { name: "Back to current" }).click();
  await row(b).click({ modifiers: ["Shift"] });
  await page.getByRole("button", { name: "Compare" }).click();
  await expect(page.getByRole("dialog", { name: "Runs" })).toContainText("Compare run");
  await expect(page.getByRole("dialog", { name: "Runs" })).toContainText("Claims");
});

test("F7: Explore, then open as a scratchpad", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await page.getByRole("button", { name: "Explore", exact: true }).click();
  await page.getByRole("button", { name: "Van der Pol" }).click();
  await expect(page.locator('.explore [data-view-kind="phase"] canvas').first()).toBeVisible({ timeout: 20_000 });
  await page.getByRole("button", { name: "Open as scratchpad" }).click();
  await expect(page.getByRole("tab", { name: /phase-plane-.*\.md/ })).toBeVisible({ timeout: 20_000 });
  await expect(page.locator('.view-area [data-view-kind="phase"]').first()).toBeVisible({ timeout: 20_000 });
});

test("F2 + F5: a new idea from scratch, with a claim", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await expect(page.getByRole("tab", { name: /first\.md/ })).toBeVisible();
  page.once("dialog", (d) => void d.accept("scratch/idea.md"));
  await page.keyboard.press("Meta+n");
  await expect(page.getByRole("tab", { name: /idea\.md/ })).toBeVisible({ timeout: 10_000 });
  const editor = page.locator(".cm-content");
  await editor.click();
  await page.keyboard.press("Meta+End");
  await page.keyboard.insertText(
    "A double well: $f(x, y) = x^4 + y^4 - a(x^2 + y^2)$.\n\n```th\na = param(1, -2, 2)\nf(x, y) = x^4 + y^4 - a*(x^2 + y^2)\ncheck f(0, 0) == 0 \"origin is level 0\"\n```\n",
  );
  await page.getByRole("button", { name: "Run", exact: true }).click();
  // The chip, the auto-opened view of the first object, the param, the claim.
  await expect(page.locator(".cm-editor").getByText("RealFunction", { exact: false }).first()).toBeVisible({ timeout: 20_000 });
  await expect(page.locator('.view-area [data-view-kind="contour"]').first()).toBeVisible({ timeout: 20_000 });
  await expect(page.locator('.param[data-param="a"]')).toBeVisible();
  await expect(claim(page, "origin is level 0")).toContainText("✓");
  // The maths typesets once the cursor leaves it.
  await expect(page.locator(".cm-editor .katex").first()).toBeVisible();
  // Autosave writes the file.
  const fs = await import("node:fs");
  await expect
    .poll(() => fs.readFileSync(`${eng.dir}/scratch/idea.md`, "utf8"), { timeout: 10_000 })
    .toContain('check f(0, 0) == 0 "origin is level 0"');
  // Break the claim: it turns ✗ at once (native cells re-run on edit).
  await editor.click();
  const text = fs.readFileSync(`${eng.dir}/scratch/idea.md`, "utf8");
  void text;
  await page.locator(".cm-line", { hasText: "check f(0, 0) == 0" }).click();
  await page.keyboard.press("End");
  for (let i = 0; i < '0 "origin is level 0"'.length; i++) await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Backspace");
  await page.keyboard.insertText("1");
  await expect(claim(page, "origin is level 0")).toContainText("✗", { timeout: 10_000 });
});

test("plot overlays: other functions of the scratchpad on the same plot, native and Python", async ({ page }) => {
  await page.goto(eng.url("scratch/first.md"));
  await expect(page.getByRole("tab", { name: /first\.md/ })).toBeVisible();
  page.once("dialog", (d) => void d.accept("scratch/overlays.md"));
  await page.keyboard.press("Meta+n");
  await expect(page.getByRole("tab", { name: /overlays\.md/ })).toBeVisible({ timeout: 10_000 });
  await page.locator(".cm-content").click();
  await page.keyboard.press("Meta+End");
  await page.keyboard.insertText(
    "```th\nf(x) = sin(x)\ng(x) = cos(x)\nh(x) = x^2/8\n```\n\n```python\nk = th.Function(lambda x: 0.5*x - 1)\n```\n\n::: view {of=\"f\" kind=\"plot\" height=300}\noverlay: [g]\n:::\n\nEnd.\n",
  );
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const embed = page.locator(".embed", { has: page.locator('[data-view-kind="plot"]') }).first();
  const legend = embed.locator(".dyn-legend");
  await expect(legend.locator('[data-overlay="g"]')).toContainText("g(x)", { timeout: 30_000 });
  await expect(legend.locator('[data-overlay="g"]')).not.toContainText("not defined");
  // The ⋯ menu lists the other 1-D functions (native and Python); picking one adds it.
  await embed.getByRole("button", { name: "More" }).click();
  await expect(embed.getByRole("menuitemcheckbox", { name: "g" })).toHaveAttribute("aria-checked", "true");
  await expect(embed.getByRole("menuitemcheckbox", { name: "k" })).toBeVisible({ timeout: 30_000 });
  await embed.getByRole("menuitemcheckbox", { name: "h" }).click();
  // (the menu stays open, to add several)
  await embed.getByRole("menuitemcheckbox", { name: "k" }).click();
  await expect(embed.getByRole("menuitemcheckbox", { name: "k" })).toHaveAttribute("aria-checked", "true");
  await embed.getByRole("button", { name: "More" }).click(); // close the menu
  await expect(legend.locator('[data-overlay="h"]')).toContainText("h(x)");
  await expect(legend.locator('[data-overlay="k"]')).toContainText("k(x)");
  await expect(legend.locator('[data-overlay="k"]')).not.toContainText(/not defined|couldn't|not a function/);
  const fs = await import("node:fs");
  await expect.poll(() => fs.readFileSync(`${eng.dir}/scratch/overlays.md`, "utf8"), { timeout: 10_000 }).toContain("overlay: [g, h, k]");
  if (process.env.THEORIZE_SHOTS) await embed.screenshot({ path: `${process.env.THEORIZE_SHOTS}/plot-overlays.png` });
});

test("F10: an agent in the panel proposes; one hunk is accepted; its run is recorded", async ({ page }) => {
  await page.goto(eng.url("scratch/hopf-python.md"));
  await expect(page.getByRole("tab", { name: /hopf-python\.md/ })).toBeVisible();
  await page.keyboard.press("Meta+i");
  await page.locator(".ag-agent", { hasText: "Mock" }).click();
  await page.locator(".composer textarea").fill("Check F, doc=scratch/hopf-python.md");
  await page.keyboard.press("Enter");
  // Running new Python asks first.
  const perm = page.locator(".perm", { hasText: "wants to run" });
  await expect(perm).toBeVisible({ timeout: 30_000 });
  await perm.getByRole("button", { name: /once/i }).click();
  // The proposal appears as a card in the transcript and as a diff in the scratchpad.
  await expect(page.locator(".ag-panel")).toContainText("2 changes", { timeout: 30_000 });
  const claimHunk = page.locator(".cm-prop-ins.block", { hasText: "agent: trace is" });
  await expect(claimHunk).toBeVisible();
  await claimHunk.getByRole("button", { name: "Accept", exact: true }).click();
  // Only that hunk lands; the claim holds.
  const fs = await import("node:fs");
  await expect.poll(() => fs.readFileSync(`${eng.dir}/scratch/hopf-python.md`, "utf8"), { timeout: 10_000 }).toContain("agent: trace is 2μ");
  expect(fs.readFileSync(`${eng.dir}/scratch/hopf-python.md`, "utf8")).not.toContain("Note from the agent");
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(claim(page, "agent: trace is 2μ")).toContainText("✓", { timeout: 30_000 });
  // The agent's run is recorded with it as the actor.
  const runs = page.locator(".ex-row.run");
  let found = false;
  for (let i = 0; i < Math.min(4, await runs.count()) && !found; i++) {
    await runs.nth(i).dblclick();
    await expect(page.locator(".run-banner")).toContainText("by ");
    found = (await page.locator(".run-banner").innerText()).includes("Mock (agent)");
    await page.getByRole("button", { name: "Back to current" }).click();
  }
  expect(found).toBe(true);
});

test("the app's Content-Security-Policy lets Explore load its WebAssembly", async ({ page }) => {
  const fs = await import("node:fs");
  const conf = JSON.parse(fs.readFileSync(new URL("../../crates/theorize-app/tauri.conf.json", import.meta.url), "utf8"));
  const csp: string = conf.app.security.csp;
  // Serve the page with the app's policy (Vite's dev server needs inline/eval for HMR,
  // so allow just that on top), and check the engine-in-the-page runs.
  const devCsp = csp.replace("script-src 'self'", "script-src 'self' 'unsafe-inline' 'unsafe-eval'").replace("connect-src", "connect-src ws:");
  await page.route("**/*", async (route) => {
    const r = await route.fetch();
    const headers = { ...r.headers() };
    if (route.request().resourceType() === "document") headers["content-security-policy"] = devCsp;
    await route.fulfill({ response: r, headers });
  });
  await page.goto("/?explore");
  await expect(page.locator('.explore [data-view-kind="phase"] canvas').first()).toBeVisible({ timeout: 20_000 });
  await page.locator(".explore-formula textarea").fill("G = S(7)");
  await expect(page.locator(".explore-formula .fail")).toContainText("order 5040");
});
