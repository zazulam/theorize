// Papers: add a PDF, add statements to its map (from the form and by selecting text in
// the PDF), cite one from a claim and from prose, and follow the links both ways.
import { test, expect, type Page } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startEngine, type DevEngine } from "./engine";

let eng: DevEngine;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "theorize-paper-"));
const pdfPath = path.join(tmp, "small-things.pdf");

/** A two-page PDF with plain text (made-up statements), built by hand. */
function makePdf(pages: string[][]): Buffer {
  const objs: string[] = [];
  const pageIds = pages.map((_, i) => 4 + 2 * i);
  objs[1] = "<< /Type /Catalog /Pages 2 0 R >>";
  objs[2] = `<< /Type /Pages /Kids [${pageIds.map((p) => `${p} 0 R`).join(" ")}] /Count ${pages.length} >>`;
  objs[3] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
  pages.forEach((lines, i) => {
    const esc = (s: string) => s.replace(/[\\()]/g, (c) => `\\${c}`);
    const body = `BT /F1 12 Tf 24 260 Td 16 TL ${lines.map((l) => `(${esc(l)}) Tj T*`).join(" ")} ET`;
    objs[pageIds[i]] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 360 300] /Contents ${pageIds[i] + 1} 0 R /Resources << /Font << /F1 3 0 R >> >> >>`;
    objs[pageIds[i] + 1] = `<< /Length ${body.length} >>\nstream\n${body}\nendstream`;
  });
  let out = "%PDF-1.4\n";
  const offsets: number[] = [];
  for (let k = 1; k < objs.length; k++) {
    offsets[k] = out.length;
    out += `${k} 0 obj\n${objs[k]}\nendobj\n`;
  }
  const xref = out.length;
  out += `xref\n0 ${objs.length}\n0000000000 65535 f \n`;
  for (let k = 1; k < objs.length; k++) out += `${String(offsets[k]).padStart(10, "0")} 00000 n \n`;
  out += `trailer\n<< /Size ${objs.length} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(out, "latin1");
}

// The page is served with the app's policy through a route, which Chrome's local-network
// checks would otherwise treat as a public page reaching the test engine on 127.0.0.1.
test.use({ launchOptions: { args: ["--disable-features=LocalNetworkAccessChecks"] } });

test.beforeAll(async ({}, info) => {
  fs.writeFileSync(
    pdfPath,
    makePdf([
      ["1 Small things", "Definition 1.1. A thing is small when it fits in a box."],
      ["Lemma 1.2. Every box holds a small thing.", "Proof. Look inside."],
    ]),
  );
  eng = await startEngine(7700 + info.workerIndex);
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

test("add a PDF, map its statements, cite one and follow the links", async ({ page }) => {
  fs.writeFileSync(
    path.join(eng.dir, "scratch/reading.md"),
    ["# Reading", "", "Boxes hold small things, by {@lemma-1.2}.", "", "```th", "n = 3", 'check n + 1 > n "bigger" @lemma-1.2', "```", ""].join("\n"),
  );
  // Under the app's Content-Security-Policy, so the PDF renderer and its worker load as
  // they will in the desktop app (plus what Vite's dev server and the test engine need).
  const conf = JSON.parse(fs.readFileSync(new URL("../../crates/theorize-app/tauri.conf.json", import.meta.url), "utf8"));
  const csp = (conf.app.security.csp as string).replace("script-src 'self'", "script-src 'self' 'unsafe-inline' 'unsafe-eval'").replace("connect-src", "connect-src ws:");
  await page.route("**/*", async (route) => {
    const r = await route.fetch();
    const headers = { ...r.headers() };
    if (route.request().resourceType() === "document") headers["content-security-policy"] = csp;
    await route.fulfill({ response: r, headers });
  });
  const violations: string[] = [];
  page.on("console", (m) => m.type() === "error" && /Content Security Policy/i.test(m.text()) && violations.push(m.text()));
  await page.goto(eng.url("scratch/reading.md"));
  await expect(page.getByRole("tab", { name: /reading\.md/ })).toBeVisible();

  // Before the paper is here, the anchor is a warning, not an error.
  await expect(page.locator(".cm-diag.warning")).not.toHaveCount(0);

  // Add the PDF: it opens in the paper pane, with an empty map.
  await palette(page, "Papers: add");
  const sheet = page.getByRole("dialog", { name: "Papers" });
  await sheet.getByLabel("Paper source").fill(pdfPath);
  await sheet.getByRole("button", { name: "Add", exact: true }).click();
  const pane = page.getByRole("region", { name: "Paper" });
  await expect(pane.locator(".paper-title")).toHaveText("small things");
  await expect(pane.locator(".paper-statements")).toContainText("select text in the PDF");
  await expect(pane.locator(".paper-page canvas").first()).toBeVisible();

  // Select the lemma's text in the PDF and add it.
  const span = pane.locator(".textLayer span", { hasText: "Every box holds" });
  await expect(span).toHaveCount(1, { timeout: 15_000 });
  await span.evaluate((el) => {
    const r = document.createRange();
    r.selectNodeContents(el);
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    sel.addRange(r);
    el.closest(".paper-scroll")!.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
  });
  await pane.getByRole("button", { name: "Add statement" }).click();
  const form = page.getByRole("dialog", { name: "Add a statement" });
  await expect(form.getByLabel("Text")).toHaveValue(/Every box holds a small thing/);
  await expect(form.getByLabel("Page")).toHaveValue("2");
  await form.getByLabel("Kind").selectOption("Lemma");
  await form.getByLabel("Number").fill("1.2");
  await expect(form).toContainText("@lemma-1.2");
  await form.getByRole("button", { name: "Add", exact: true }).click();
  const lemma = pane.locator('[data-statement="lemma-1.2"]');
  await expect(lemma).toContainText("Lemma 1.2");
  // Cited from the scratchpad already: instantiated, not yet checked.
  await expect(lemma.locator(".paper-status.instantiated")).toBeVisible();
  await expect(page.locator(".cm-diag.warning")).toHaveCount(0);

  // A definition from the form, without selecting.
  await pane.getByRole("button", { name: "Add a statement" }).click();
  const form2 = page.getByRole("dialog", { name: "Add a statement" });
  await form2.getByLabel("Kind").selectOption("Definition");
  await form2.getByLabel("Number").fill("1.1");
  await form2.getByLabel("Page").fill("1");
  await form2.getByLabel("Text").fill("A thing is small when it fits in a box.");
  await form2.getByRole("button", { name: "Add", exact: true }).click();
  await expect(pane.locator('[data-statement="def-1.1"]')).toContainText("Definition 1.1");

  // Run: the claim passes, so the lemma is checked.
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const claim = page.locator(".out-claim", { hasText: "bigger" });
  await expect(claim).toHaveClass(/pass/, { timeout: 20_000 });
  await expect(lemma.locator(".paper-status.checked")).toBeVisible({ timeout: 10_000 });

  // The claim's anchor chip opens the statement; its citations lead back to the cell.
  await pane.getByRole("button", { name: "Close the paper" }).click();
  await expect(pane).toHaveCount(0);
  await claim.getByRole("button", { name: "@lemma-1.2" }).click();
  await expect(lemma.locator(".paper-source")).toContainText("Every box holds a small thing.");
  await expect(lemma.locator(".paper-cite")).toHaveCount(2);
  await lemma.locator(".paper-cite", { hasText: "bigger" }).click();
  await expect(page.locator(".cm-content")).toBeFocused();

  // In prose the anchor is a chip too.
  await page.locator(".cm-anchor").first().waitFor();
  await expect(page.locator('.cm-content span.anchor-chip[data-anchor="lemma-1.2"]')).toBeVisible();

  // Marked read.
  // (It turns on once the engine has saved it.)
  await lemma.getByLabel("Read").click();
  await expect(lemma.getByLabel("Read")).toBeChecked();
  await expect(lemma.locator(".paper-status.read")).toBeVisible();
  // Stored in the workspace, as TOML.
  const stored = fs.readFileSync(path.join(eng.dir, "papers/small-things/statements.toml"), "utf8");
  expect(stored).toContain('id = "lemma-1.2"');
  expect(stored).toContain("read = true");
  expect(violations).toEqual([]);
});

test("dependencies, the proof map, the statement on its page, and adding source", async ({ page }) => {
  const boxes = path.join(tmp, "boxes.pdf");
  fs.writeFileSync(
    boxes,
    makePdf([
      ["2 Boxes", "Lemma 2.1. Every box holds a thing."],
      ["Theorem 2.2. By Lemma 2.1, all boxes", "hold things.", "Proof. Look inside."],
    ]),
  );
  const tex = path.join(tmp, "boxes.tex");
  fs.writeFileSync(
    tex,
    [
      "\\documentclass{article}",
      "\\newtheorem{theorem}{Theorem}[section]",
      "\\newtheorem{lemma}[theorem]{Lemma}",
      "\\begin{document}",
      "\\section{Small}",
      "\\section{Boxes}",
      "\\begin{lemma}\\label{lem:box} Every box holds a thing. \\end{lemma}",
      "\\begin{theorem} All boxes hold things. \\end{theorem}",
      "\\begin{proof} Apply Lemma~\\ref{lem:box} to each. \\end{proof}",
      "\\end{document}",
      "",
    ].join("\n"),
  );
  await page.goto(eng.url());
  await palette(page, "Papers: add");
  const sheet = page.getByRole("dialog", { name: "Papers" });
  await sheet.getByLabel("Paper source").fill(boxes);
  await sheet.getByRole("button", { name: "Add", exact: true }).click();
  const pane = page.getByRole("region", { name: "Paper" });
  await expect(pane.locator(".paper-title, .paper-pick")).toBeVisible();
  await expect(pane.locator(".paper-page canvas").first()).toBeVisible();

  const add = async (kind: string, number: string, pageNo: string, text: string) => {
    await pane.getByRole("button", { name: "Add a statement" }).click();
    const form = page.getByRole("dialog", { name: "Add a statement" });
    await form.getByLabel("Kind").selectOption(kind);
    await form.getByLabel("Number").fill(number);
    await form.getByLabel("Page").fill(pageNo);
    await form.getByLabel("Text").fill(text);
    await form.getByRole("button", { name: "Add", exact: true }).click();
    await expect(form).toHaveCount(0);
  };
  // The theorem mentions the lemma: once both are in the map, it depends on it.
  await add("Theorem", "2.2", "2", "Theorem 2.2. By Lemma 2.1, all boxes hold things.");
  await add("Lemma", "2.1", "1", "Lemma 2.1. Every box holds a thing.");
  const lemma = pane.locator('[data-statement="lemma-2.1"]');
  const theorem = pane.locator('[data-statement="theorem-2.2"]');
  // Nothing has checked the lemma, and the theorem rests on it: relied on.
  await expect(lemma.locator(".paper-status.relied_on")).toHaveText("relied on");
  await expect(lemma.locator(".paper-dep", { hasText: "Theorem 2.2" })).toBeVisible();

  // Picking the theorem highlights it on its page.
  await theorem.locator(".paper-st-row").click();
  await expect(theorem.locator('[data-dep="lemma-2.1"]')).toContainText("Lemma 2.1");
  const hl = pane.locator('.paper-page[data-page="2"] .textLayer .paper-hl');
  await expect(hl.first()).toBeVisible({ timeout: 15_000 });
  await expect(hl.first()).toContainText("Theorem 2.2");
  await expect(pane.locator('.paper-page[data-page="1"] .textLayer .paper-hl')).toHaveCount(0);

  // The reader corrects it: the theorem doesn't use the lemma after all, then does.
  await theorem.getByRole("button", { name: "It doesn’t use Lemma 2.1" }).click();
  await expect(theorem.locator('[data-dep="lemma-2.1"]')).toHaveCount(0);
  await expect(lemma.locator(".paper-status.relied_on")).toHaveCount(0);
  await theorem.getByLabel("Add a statement it uses").selectOption("lemma-2.1");
  await expect(theorem.locator('.paper-dep.reader[data-dep="lemma-2.1"]')).toBeVisible();

  // The map: the lemma above the theorem, coloured as relied on; click to pick.
  await pane.getByRole("tab", { name: "Map" }).click();
  const map = pane.locator(".proof-map svg");
  await expect(map).toBeVisible();
  const lemmaNode = map.locator('[data-node="lemma-2.1"]');
  await expect(lemmaNode).toHaveClass(/relied_on/);
  await expect(map.locator('[data-edge="lemma-2.1>theorem-2.2"]')).toHaveCount(1);
  const ly = await lemmaNode.evaluate((el) => el.getBoundingClientRect().top);
  const ty = await map.locator('[data-node="theorem-2.2"]').evaluate((el) => el.getBoundingClientRect().top);
  expect(ly).toBeLessThan(ty);
  await lemmaNode.click();
  await expect(lemmaNode).toHaveClass(/picked/);
  await expect(pane.locator('.paper-page[data-page="1"] .textLayer .paper-hl').first()).toBeVisible({ timeout: 15_000 });
  await pane.getByRole("tab", { name: "List" }).click();
  await expect(lemma.locator(".paper-st-row")).toHaveAttribute("aria-expanded", "true");

  // Add the LaTeX source: the reader's statements are matched by kind and number.
  await pane.getByRole("button", { name: "Add LaTeX source…" }).click();
  const src = page.getByRole("dialog", { name: "Add LaTeX source" });
  await src.getByLabel("LaTeX source").fill(tex);
  await src.getByRole("button", { name: "Add", exact: true }).click();
  await expect(src).toHaveCount(0);
  await expect(page.locator(".toast", { hasText: "of yours matched" })).toBeVisible();
  await expect(lemma.locator(".paper-source")).toContainText("\\label{lem:box}");
  await expect(lemma.locator(".paper-dep", { hasText: "Theorem 2.2" })).toBeVisible();
  // Read again: nothing changed.
  await pane.getByRole("button", { name: "Re-read source" }).click();
  await expect(page.locator(".toast", { hasText: "up to date" })).toBeVisible();
  const stored = fs.readFileSync(path.join(eng.dir, "papers/boxes/statements.toml"), "utf8");
  expect(stored).toContain('depends_on = ["lemma-2.1"]');
});
