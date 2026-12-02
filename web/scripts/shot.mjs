// Screenshot a page: node scripts/shot.mjs <url-path> <out.png> [width] [height] [waitMs]
// Needs the dev server (npx vite). Prints console errors from the page.
import { chromium } from "@playwright/test";
const [path = "/?gallery", out = "shot.png", w = "1440", h = "900", wait = "1500"] = process.argv.slice(2);
const browser = await chromium.launch({ channel: "chrome" });
const page = await browser.newPage({ viewport: { width: +w, height: +h }, deviceScaleFactor: 1 });
page.on("console", (m) => { if (m.type() === "error" || m.type() === "warning") console.log(`[${m.type()}] ${m.text()}`); });
page.on("pageerror", (e) => console.log(`[pageerror] ${e.message}`));
await page.goto(`http://localhost:5173${path}`);
await page.waitForTimeout(+wait);
await page.screenshot({ path: out, fullPage: false });
await browser.close();
console.log(`wrote ${out}`);
