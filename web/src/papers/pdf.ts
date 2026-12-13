// pdf.js, loaded when a paper is first shown. The legacy build carries the polyfills the
// desktop app's webviews may need (WKWebView on older macOS, WebKitGTK on Linux; WebView2
// on Windows is current Chromium). Its worker is bundled as a file of the app, so the
// app's content security policy ('self') allows it, and nothing is fetched from the web.

import type { PDFDocumentProxy } from "pdfjs-dist";
import { engine } from "../engine/client";

type PdfJs = typeof import("pdfjs-dist");
let lib: Promise<PdfJs> | null = null;

export function pdfjs(): Promise<PdfJs> {
  lib ??= (async () => {
    const [m, worker] = await Promise.all([import("pdfjs-dist/legacy/build/pdf.mjs"), import("pdfjs-dist/legacy/build/pdf.worker.min.mjs?worker&url")]);
    const mod = m as unknown as PdfJs;
    mod.GlobalWorkerOptions.workerSrc = worker.default;
    return mod;
  })();
  return lib;
}

const docs = new Map<string, Promise<PDFDocumentProxy>>();

/** A paper's PDF, fetched from the engine once per session (and again when `fresh`). */
export function loadPaperPdf(slug: string, fresh = false): Promise<PDFDocumentProxy> {
  if (fresh) docs.delete(slug);
  let d = docs.get(slug);
  if (!d) {
    d = (async () => {
      const r = await engine().request({ type: "papers.pdf", slug });
      const data = new Uint8Array(r.frames[0] ?? new ArrayBuffer(0));
      const pdf = await pdfjs();
      return pdf.getDocument({ data, useSystemFonts: true }).promise;
    })();
    d.catch(() => docs.delete(slug));
    docs.set(slug, d);
  }
  return d;
}

const texts = new WeakMap<PDFDocumentProxy, Promise<string[]>>();

/** Each page's text, for finding statements in the PDF. */
export function pageTexts(doc: PDFDocumentProxy): Promise<string[]> {
  let t = texts.get(doc);
  if (!t) {
    t = (async () => {
      const out: string[] = [];
      for (let p = 1; p <= doc.numPages; p++) {
        const page = await doc.getPage(p);
        const c = await page.getTextContent();
        out.push(c.items.map((i) => ("str" in i ? i.str + (i.hasEOL ? "\n" : "") : "")).join(" "));
      }
      return out;
    })();
    texts.set(doc, t);
  }
  return t;
}
