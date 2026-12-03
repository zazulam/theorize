// Pictures of views (figures, export, copy as snapshot). Most views draw on <canvas>;
// some are HTML (the character table) or put HTML labels over a canvas. Canvas-only views
// are composed pixel for pixel; views with HTML are drawn whole through an SVG
// foreignObject (html-to-image, canvases inlined as images). If that fails (e.g. a
// WebView that won't draw foreignObject), the composed canvases are kept; if there's
// nothing to draw, null (the engine then draws the view natively where it can).

import { getFontEmbedCSS, toCanvas } from "html-to-image";

const SCALE = 2;

/** Controls that float over a view (tool bars, toggles): not part of its picture. */
const CHROME = ".view-tools, [role=toolbar], .dyn-legend-toggle, [data-capture=skip]";

function background(el: HTMLElement): string {
  for (let e: HTMLElement | null = el; e; e = e.parentElement) {
    const c = getComputedStyle(e).backgroundColor;
    if (c && c !== "transparent" && !/rgba\(.*,\s*0\)$/.test(c)) return c;
  }
  return "#0a0b0d";
}

function visible(el: Element): boolean {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
}

/** Text or vector content outside the canvases (labels, legends, tables). */
function hasHtml(body: HTMLElement): boolean {
  const content = (e: Element) => visible(e) && !e.closest(CHROME);
  if ([...body.querySelectorAll("svg")].some(content)) return true;
  const walker = document.createTreeWalker(body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.textContent?.trim() && n.parentElement && content(n.parentElement)) return true;
  }
  return false;
}

function withTimeout<T>(p: Promise<T>, ms: number): Promise<T> {
  return Promise.race([p, new Promise<T>((_, reject) => setTimeout(() => reject(new Error("timed out")), ms))]);
}

/** The view's drawing area (`.view-body`, without its header) as a canvas, or null. */
export async function captureCanvas(view: HTMLElement): Promise<HTMLCanvasElement | null> {
  const body = (view.querySelector(".view-body") as HTMLElement | null) ?? view;
  const box = body.getBoundingClientRect();
  const w = Math.round(box.width);
  const h = Math.round(box.height);
  if (w < 2 || h < 2) return null;
  const out = document.createElement("canvas");
  out.width = w * SCALE;
  out.height = h * SCALE;
  const ctx = out.getContext("2d");
  if (!ctx) return null;
  ctx.fillStyle = background(body);
  ctx.fillRect(0, 0, out.width, out.height);
  const canvases = [...body.querySelectorAll("canvas")].filter(visible);
  let drew = false;
  for (const c of canvases) {
    const r = c.getBoundingClientRect();
    try {
      ctx.drawImage(c, (r.left - box.left) * SCALE, (r.top - box.top) * SCALE, r.width * SCALE, r.height * SCALE);
      drew = true;
    } catch {
      /* an unreadable canvas: the HTML pass may still get it */
    }
  }
  if (!canvases.length || hasHtml(body)) {
    try {
      // Only the web fonts this view uses, inlined, so its text keeps its typeface.
      const fontCss = await getFontEmbedCSS(body).catch(() => "");
      const whole = await withTimeout(
        toCanvas(body, {
          filter: (n) => !(n instanceof Element && n.matches(CHROME)),
          pixelRatio: SCALE,
          width: w,
          height: h,
          backgroundColor: background(body),
          fontEmbedCSS: fontCss,
          skipAutoScale: true,
        }),
        8000,
      );
      ctx.drawImage(whole, 0, 0, out.width, out.height);
      drew = true;
    } catch {
      /* keep the canvases alone */
    }
  }
  return drew ? out : null;
}

/** A view as base64 PNG (no `data:` prefix), or null if it can't be drawn here. */
export async function capturePng(view: HTMLElement): Promise<string | null> {
  try {
    const c = await captureCanvas(view);
    if (!c) return null;
    const url = c.toDataURL("image/png");
    const i = url.indexOf(",");
    return i > 0 && url.length > i + 1 ? url.slice(i + 1) : null;
  } catch {
    return null;
  }
}
