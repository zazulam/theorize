// The paper pane (product design §14.4): beside the scratchpad, a paper's PDF and its
// statement map, each statement with its number, statuses and the claims citing it.
// Select text in the PDF to add a statement; click a statement to jump to it on its
// page. The statements show as a list or as the proof map (what depends on what).

import { BookOpen, Copy, FileCode, Minus, Pencil, Plus, RefreshCw, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { PDFDocumentProxy } from "pdfjs-dist";
import { engine } from "../engine/client";
import { toast } from "../engine/store";
import type { PaperInfo } from "../schema/generated/ts/PaperInfo";
import type { Statement } from "../schema/generated/ts/Statement";
import type { StatementInfo } from "../schema/generated/ts/StatementInfo";
import { Splitter } from "../app/Workspace";
import { claimGlyph } from "../editor/outputs";
import {
  closePaperPane,
  dependents,
  findPage,
  focusStatement,
  goToCitation,
  heading,
  highlightSpans,
  kindOf,
  openPapersSheet,
  rescanPaper,
  setDependency,
  setPapers,
  STATEMENT_NAMES,
  statementId,
  tally,
  usePapers,
} from "./papers";
import { loadPaperPdf, pageTexts, pdfjs } from "./pdf";
import { ProofMap } from "./ProofMap";
import { SourceSheet } from "./SourceSheet";
import "./papers.css";

export function PaperPane() {
  const papers = usePapers((s) => s.papers);
  const loaded = usePapers((s) => s.loaded);
  const slug = usePapers((s) => s.slug);
  const paper = papers.find((p) => p.slug === slug) ?? null;
  const [listH, setListH] = useState(0.38);
  const [form, setForm] = useState<FormState | null>(null);
  const [sourceSheet, setSourceSheet] = useState(false);
  return (
    <section className="view-area paper-pane" aria-label="Paper">
      <div className="tabs paper-head">
        <BookOpen size={14} className="paper-icon" />
        {papers.length > 1 ? (
          <select
            className="field paper-pick"
            aria-label="Paper"
            value={slug ?? ""}
            onChange={(e) => usePapers.setState({ slug: e.target.value, focus: null })}
          >
            {papers.map((p) => (
              <option key={p.slug} value={p.slug}>
                {p.meta.title}
              </option>
            ))}
          </select>
        ) : (
          <span className="paper-title trunc" title={paper?.meta.title}>
            {paper?.meta.title ?? "Papers"}
          </span>
        )}
        <span className="grow" />
        {paper && (
          <button className="icon-btn" title="Add a statement" aria-label="Add a statement" onClick={() => setForm({ mode: "new", draft: blank(null, "") })}>
            <Plus size={15} />
          </button>
        )}
        <button className="btn ghost" onClick={openPapersSheet}>
          Papers…
        </button>
        <button className="icon-btn" title="Close the paper" aria-label="Close the paper" onClick={closePaperPane}>
          <X size={15} />
        </button>
      </div>
      {!paper ? (
        <div className="view-pane">
          <div className="view-placeholder muted">
            {loaded ? (
              <div>
                <p>No papers in this workspace yet.</p>
                <button className="btn" onClick={openPapersSheet}>
                  Add a paper…
                </button>
              </div>
            ) : (
              "Loading…"
            )}
          </div>
        </div>
      ) : (
        <>
          <div className="paper-pdf-wrap" style={{ height: `${(1 - listH) * 100}%` }}>
            {paper.has_pdf ? (
              <PdfView key={paper.slug} paper={paper} onAdd={(text, page) => setForm({ mode: "new", draft: blank(page, text) })} />
            ) : (
              <div className="view-placeholder muted">This paper has no PDF.</div>
            )}
          </div>
          <Splitter axis="y" onDrag={(dy) => setListH((h) => Math.max(0.15, Math.min(0.8, h - dy / window.innerHeight)))} />
          <Statements paper={paper} onEdit={(s) => setForm({ mode: "edit", draft: { ...s }, original: s.id })} onSource={() => setSourceSheet(true)} />
          {form && <StatementForm paper={paper} form={form} onClose={() => setForm(null)} />}
          {sourceSheet && <SourceSheet paper={paper} onClose={() => setSourceSheet(false)} />}
        </>
      )}
    </section>
  );
}

// ── the PDF ──────────────────────────────────────────────────────────────────

function PdfView({ paper, onAdd }: { paper: PaperInfo; onAdd(text: string, page: number): void }) {
  const [doc, setDoc] = useState<PDFDocumentProxy | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const [width, setWidth] = useState(0);
  const [zoom, setZoom] = useState(1);
  const [pick, setPick] = useState<{ text: string; page: number; x: number; y: number } | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const focus = usePapers((s) => s.focus);
  const jump = usePapers((s) => s.jump);
  // The statement shown on its page: highlighted there, and scrolled to.
  const [target, setTarget] = useState<{ page: number; statement: Statement; jump: number } | null>(null);

  useEffect(() => {
    let live = true;
    setDoc(null);
    setError(null);
    loadPaperPdf(paper.slug)
      .then(async (d) => {
        const p = await d.getPage(1);
        const v = p.getViewport({ scale: 1 });
        if (!live) return;
        setSize({ w: v.width, h: v.height });
        setDoc(d);
      })
      .catch((e: Error) => live && setError(e.message));
    return () => {
      live = false;
    };
  }, [paper.slug]);

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    setWidth(el.clientWidth);
    return () => ro.disconnect();
  }, []);

  // Jump to the focused statement's page (and highlight it there).
  useEffect(() => {
    if (!doc || !focus) return setTarget(null);
    const st = paper.statements.find((s) => s.statement.id === focus)?.statement;
    if (!st) return setTarget(null);
    let live = true;
    void (async () => {
      const page = st.page ?? findPage(await pageTexts(doc), st);
      if (!live) return;
      setTarget(page ? { page, statement: st, jump } : null);
      const el = scroller.current?.querySelector(`[data-page="${page}"]`);
      if (el) el.scrollIntoView({ block: "start", behavior: "smooth" });
    })();
    return () => {
      live = false;
    };
  }, [doc, focus, jump]); // eslint-disable-line react-hooks/exhaustive-deps

  const scale = size && width ? Math.max(0.2, ((width - 24) / size.w) * zoom) : 1;

  const onMouseUp = () => {
    const sel = window.getSelection();
    const text = sel?.toString().trim() ?? "";
    if (!sel || !text || sel.rangeCount === 0 || !scroller.current) return setPick(null);
    const node = sel.anchorNode instanceof Element ? sel.anchorNode : sel.anchorNode?.parentElement;
    const pageEl = node?.closest<HTMLElement>("[data-page]");
    if (!pageEl || !scroller.current.contains(pageEl)) return setPick(null);
    const r = sel.getRangeAt(0).getBoundingClientRect();
    const box = scroller.current.getBoundingClientRect();
    setPick({ text, page: Number(pageEl.dataset.page), x: r.left - box.left + scroller.current.scrollLeft, y: r.bottom - box.top + scroller.current.scrollTop + 4 });
  };

  if (error) return <div className="view-placeholder muted">Couldn’t open the PDF: {error}</div>;
  return (
    <div className="paper-pdf">
      <div className="paper-zoom">
        <button className="icon-btn" aria-label="Zoom out" onClick={() => setZoom((z) => Math.max(0.5, z / 1.2))}>
          <Minus size={13} />
        </button>
        <button className="icon-btn" aria-label="Zoom in" onClick={() => setZoom((z) => Math.min(4, z * 1.2))}>
          <Plus size={13} />
        </button>
      </div>
      <div className="paper-scroll" ref={scroller} onMouseUp={onMouseUp} onScroll={() => pick && setPick(null)}>
        {!doc || !size ? (
          <div className="faint small pad">Opening the PDF…</div>
        ) : (
          Array.from({ length: doc.numPages }, (_, i) => (
            <PdfPage key={i} doc={doc} n={i + 1} scale={scale} guess={size} root={scroller} highlight={target?.page === i + 1 ? target : null} />
          ))
        )}
        {pick && (
          <button
            className="btn primary paper-add-pick"
            style={{ left: pick.x, top: pick.y }}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              onAdd(pick.text, pick.page);
              setPick(null);
              window.getSelection()?.removeAllRanges();
            }}
          >
            <Plus size={13} /> Add statement
          </button>
        )}
      </div>
    </div>
  );
}

function PdfPage({
  doc,
  n,
  scale,
  guess,
  root,
  highlight,
}: {
  doc: PDFDocumentProxy;
  n: number;
  scale: number;
  guess: { w: number; h: number };
  root: React.RefObject<HTMLDivElement | null>;
  highlight: { statement: Statement; jump: number } | null;
}) {
  const el = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const text = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);
  const [dims, setDims] = useState(guess);
  // Bumped each time the text layer is drawn, so the highlight is drawn again.
  const [drawn, setDrawn] = useState(0);
  const scrolledFor = useRef(-1);

  // Mark the text layer's spans that show the statement, and bring them into view once.
  useEffect(() => {
    const layer = text.current;
    if (!layer) return;
    for (const s of layer.querySelectorAll(".paper-hl")) s.classList.remove("paper-hl");
    if (!highlight || !drawn) return;
    const spans = Array.from(layer.querySelectorAll<HTMLElement>("span")).filter((s) => s.childElementCount === 0);
    const r = highlightSpans(
      spans.map((s) => s.textContent ?? ""),
      highlight.statement,
    );
    if (!r) return;
    for (let i = r[0]; i <= r[1]; i++) spans[i].classList.add("paper-hl");
    if (scrolledFor.current !== highlight.jump) {
      scrolledFor.current = highlight.jump;
      spans[r[0]].scrollIntoView({ block: "center", behavior: "smooth" });
    }
  }, [highlight, drawn]);

  useEffect(() => {
    const target = el.current;
    if (!target) return;
    const io = new IntersectionObserver((es) => es.some((e) => e.isIntersecting) && setVisible(true), { root: root.current, rootMargin: "600px 0px" });
    io.observe(target);
    return () => io.disconnect();
  }, [root]);

  useEffect(() => {
    if (!visible) return;
    let cancelled = false;
    let task: { cancel(): void } | null = null;
    void (async () => {
      const { TextLayer } = await pdfjs();
      const page = await doc.getPage(n);
      if (cancelled || !canvas.current || !text.current) return;
      const vp = page.getViewport({ scale });
      setDims({ w: vp.width / scale, h: vp.height / scale });
      const ratio = window.devicePixelRatio || 1;
      const c = canvas.current;
      c.width = Math.floor(vp.width * ratio);
      c.height = Math.floor(vp.height * ratio);
      const render = page.render({ canvas: c, viewport: vp, transform: ratio !== 1 ? [ratio, 0, 0, ratio, 0, 0] : undefined });
      task = render;
      try {
        await render.promise;
      } catch {
        return; // cancelled
      }
      if (cancelled) return;
      text.current.replaceChildren();
      const tl = new TextLayer({ textContentSource: page.streamTextContent(), container: text.current, viewport: vp });
      task = tl;
      await tl.render().catch(() => undefined);
      if (!cancelled) setDrawn((d) => d + 1);
    })();
    return () => {
      cancelled = true;
      task?.cancel();
    };
  }, [visible, doc, n, scale]);

  const w = dims.w * scale;
  const h = dims.h * scale;
  return (
    <div className="paper-page" data-page={n} ref={el} style={{ width: w, height: h, ["--total-scale-factor" as string]: scale }}>
      <canvas ref={canvas} style={{ width: w, height: h }} />
      <div className="textLayer" ref={text} />
      <span className="paper-page-n faint">{n}</span>
    </div>
  );
}

// ── the statement map ────────────────────────────────────────────────────────

const STATUS_WORDS: Record<string, string> = { read: "read", instantiated: "instantiated", checked: "checked", relied_on: "relied on" };
const STATUS_HINTS: Record<string, string> = {
  relied_on: "Another statement depends on it, and nothing here has checked or instantiated it: you are taking it on trust",
};

/** The statements, as a list or as the proof map, with the source's actions. */
function Statements({ paper, onEdit, onSource }: { paper: PaperInfo; onEdit(s: Statement): void; onSource(): void }) {
  const view = usePapers((s) => s.view);
  const [busy, setBusy] = useState(false);
  const count = paper.statements.length;
  return (
    <div className="paper-statements side-panels">
      <div className="paper-list-head">
        <div className="seg small" role="tablist" aria-label="Show the statements as">
          {(["list", "map"] as const).map((v) => (
            <button key={v} role="tab" aria-selected={view === v} className={view === v ? "on" : ""} onClick={() => usePapers.setState({ view: v })}>
              {v === "list" ? "List" : "Map"}
            </button>
          ))}
        </div>
        <span className="faint small">
          {count} statement{count === 1 ? "" : "s"}
        </span>
        <span className="grow" />
        {paper.has_source ? (
          <button
            className="btn ghost small"
            disabled={busy}
            title="Read the LaTeX source again (after it changed), keeping anchors, read marks and your edits"
            onClick={() => {
              setBusy(true);
              void rescanPaper(paper.slug).finally(() => setBusy(false));
            }}
          >
            <RefreshCw size={12} /> {busy ? "Reading…" : "Re-read source"}
          </button>
        ) : (
          <>
            <span className="faint small">select text in the PDF to add one</span>
            <button className="btn ghost small" title="Add the paper’s LaTeX source, to list its statements from it" onClick={onSource}>
              <FileCode size={12} /> Add LaTeX source…
            </button>
          </>
        )}
      </div>
      {view === "map" ? <ProofMap paper={paper} /> : <StatementList paper={paper} onEdit={onEdit} />}
    </div>
  );
}

function StatementList({ paper, onEdit }: { paper: PaperInfo; onEdit(s: Statement): void }) {
  const focus = usePapers((s) => s.focus);
  const papers = usePapers((s) => s.papers);
  const listRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!focus) return;
    listRef.current?.querySelector(`[data-statement="${CSS.escape(focus)}"]`)?.scrollIntoView({ block: "nearest" });
  }, [focus]);
  const count = paper.statements.length;
  return (
    <div className="paper-list" ref={listRef} role="list" aria-label="Statements">
      {count === 0 && (
        <p className="faint small pad">
          {paper.has_source ? "The source has no theorem-like environments we could read." : "This paper has no LaTeX source, so its map starts empty. Select a statement’s text in the PDF and choose Add statement."}
        </p>
      )}
      {paper.statements.map((st) => (
        <StatementRow key={st.statement.id} paper={paper} st={st} open={focus === st.statement.id} ambiguous={papers.filter((p) => p.statements.some((s) => s.statement.id === st.statement.id)).length > 1} onEdit={onEdit} />
      ))}
    </div>
  );
}

function StatementRow({ paper, st, open, ambiguous, onEdit }: { paper: PaperInfo; st: StatementInfo; open: boolean; ambiguous: boolean; onEdit(s: Statement): void }) {
  const s = st.statement;
  const t = tally(st);
  const anchor = ambiguous ? `@${paper.slug}:${s.id}` : `@${s.id}`;
  const ask = async (msg: Parameters<ReturnType<typeof engine>["ask"]>[0]) => {
    try {
      const r = await engine().ask(msg, "papers");
      setPapers(r.papers);
    } catch (e) {
      toast((e as Error).message, "error");
    }
  };
  return (
    <div className={`paper-st ${open ? "open" : ""} ${s.kind === "section" || s.kind === "chapter" ? "is-section" : ""}`} role="listitem" data-statement={s.id}>
      <button className="paper-st-row" aria-expanded={open} onClick={() => focusStatement(open ? null : s.id)}>
        <span className="paper-st-head">{heading(s)}</span>
        {s.title && <span className="paper-st-title trunc">{s.title}</span>}
        <span className="grow" />
        {t.fail > 0 && <span className="fail small">{t.fail} ✗</span>}
        {st.statuses.map((x) => (
          <span key={x} className={`paper-status ${x}`} title={STATUS_HINTS[x]}>
            {STATUS_WORDS[x] ?? x.replace(/_/g, " ")}
          </span>
        ))}
      </button>
      {open && (
        <div className="paper-st-body">
          <div className="paper-st-actions">
            <button
              className="chip anchor-chip"
              title="Copy the anchor that cites this statement"
              onClick={() => {
                void navigator.clipboard?.writeText(anchor);
                toast(`Copied ${anchor}: write it after a claim (check … ${anchor})`, "info");
              }}
            >
              <Copy size={11} /> {anchor}
            </button>
            <span className="grow" />
            <label className="small paper-read">
              <input type="checkbox" checked={s.read} onChange={(e) => void ask({ type: "papers.read", slug: paper.slug, statement: s.id, read: e.target.checked })} />
              Read
            </label>
            <button className="icon-btn" title="Edit" aria-label="Edit the statement" onClick={() => onEdit(s)}>
              <Pencil size={13} />
            </button>
            <button
              className="icon-btn"
              title="Remove"
              aria-label="Remove the statement"
              onClick={() => {
                const cited = st.citations.length ? ` ${st.citations.length} citation${st.citations.length === 1 ? "" : "s"} will name nothing.` : "";
                if (confirm(`Remove ${heading(s)} from the map?${cited}`)) void ask({ type: "papers.statement_remove", slug: paper.slug, statement: s.id });
              }}
            >
              <Trash2 size={13} />
            </button>
          </div>
          <pre className="paper-source mono" aria-label="Source text">
            {s.text || "(no text)"}
          </pre>
          <div className="faint small">{s.origin === "latex" ? "From the LaTeX source" : "Added by you"}{s.label ? ` · \\label{${s.label}}` : ""}{s.page ? ` · page ${s.page}` : ""}</div>
          <Dependencies paper={paper} st={st} />
          <div className="section-label paper-cites-label">Cited by</div>
          {st.citations.length === 0 ? (
            <div className="faint small">
              Nothing yet. Cite it from a claim: <span className="mono">check … {anchor}</span>
            </div>
          ) : (
            <ul className="paper-cites">
              {st.citations.map((c, i) => (
                <li key={i}>
                  <button className="paper-cite" onClick={() => void goToCitation(c)} title="Go to the cell">
                    {c.kind === "prose" ? <span className="faint">¶</span> : c.status ? claimGlyph(c.status, 12) : <span className="claim-stale">○</span>}
                    <span className="trunc">{c.kind === "assumption" && !c.label.startsWith("assume") ? `assume ${c.label}` : c.label}</span>
                    <span className="faint small">{c.path.split("/").pop()?.replace(/\.md$/, "")}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {t.total > 0 && (
            <div className="faint small">
              {t.pass} of {t.total} claim{t.total === 1 ? "" : "s"} pass{t.fail ? `, ${t.fail} fail` : ""}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** What a statement uses (the reader adds and removes these) and what uses it. */
function Dependencies({ paper, st }: { paper: PaperInfo; st: StatementInfo }) {
  const s = st.statement;
  const byId = new Map(paper.statements.map((x) => [x.statement.id, x.statement]));
  const users = dependents(paper, s.id);
  const candidates = paper.statements.filter((x) => x.statement.id !== s.id && !s.depends_on.includes(x.statement.id) && x.statement.kind !== "section" && x.statement.kind !== "chapter");
  const chip = (id: string) => {
    const d = byId.get(id);
    return d ? heading(d) : id;
  };
  return (
    <div className="paper-deps">
      <div className="paper-deps-row">
        <span className="section-label">Uses</span>
        {s.depends_on.length === 0 && <span className="faint small">nothing found</span>}
        {s.depends_on.map((id) => (
          <span key={id} className={`chip paper-dep ${s.depends_added.includes(id) ? "reader" : ""}`} data-dep={id}>
            <button className="paper-dep-go" title={s.depends_added.includes(id) ? "Added by you" : "Found in the paper’s text"} onClick={() => focusStatement(id)}>
              {chip(id)}
            </button>
            <button className="paper-dep-x" aria-label={`It doesn’t use ${chip(id)}`} title="Remove: it doesn’t use this" onClick={() => void setDependency(paper.slug, s.id, id, false)}>
              ×
            </button>
          </span>
        ))}
        {candidates.length > 0 && (
          <select
            className="field paper-dep-add"
            aria-label="Add a statement it uses"
            value=""
            onChange={(e) => {
              if (e.target.value) void setDependency(paper.slug, s.id, e.target.value, true);
            }}
          >
            <option value="">+ uses…</option>
            {candidates.map((x) => (
              <option key={x.statement.id} value={x.statement.id}>
                {heading(x.statement)}
                {x.statement.title ? ` · ${x.statement.title}` : ""}
              </option>
            ))}
          </select>
        )}
      </div>
      {users.length > 0 && (
        <div className="paper-deps-row">
          <span className="section-label">Used by</span>
          {users.map((u) => (
            <button key={u.statement.id} className="chip paper-dep" onClick={() => focusStatement(u.statement.id)}>
              {heading(u.statement)}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// ── adding and editing a statement ───────────────────────────────────────────

interface FormState {
  mode: "new" | "edit";
  draft: Statement;
  original?: string;
}

function blank(page: number | null, text: string): Statement {
  return { id: "", kind: "theorem", name: "Theorem", number: "", title: null, label: null, text, page, origin: "reader", read: false, depends_on: [], depends_added: [], depends_removed: [] };
}

function StatementForm({ paper, form, onClose }: { paper: PaperInfo; form: FormState; onClose(): void }) {
  const [d, setD] = useState<Statement>(form.draft);
  const [error, setError] = useState<string | null>(null);
  const names = useMemo(() => (STATEMENT_NAMES.includes(d.name) ? STATEMENT_NAMES : [...STATEMENT_NAMES, d.name]), [d.name]);
  const preview = form.mode === "new" && d.number.trim() ? `${statementId(kindOf(d.name), d.number)}` : null;
  const save = async () => {
    const statement: Statement = { ...d, kind: kindOf(d.name), number: d.number.trim(), title: d.title?.trim() || null, origin: "reader" };
    if (!statement.number && !statement.id) return setError("Give it the paper’s number (2.1, 4, A.3) so anchors can name it.");
    try {
      const r = await engine().ask({ type: "papers.statement", slug: paper.slug, statement, replaces: form.original ?? null }, "papers");
      setPapers(r.papers);
      onClose();
      focusStatement(statement.id || statementId(statement.kind, statement.number));
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return (
    <div className="sheet-backdrop" onMouseDown={onClose}>
      <form
        className="sheet card paper-form"
        role="dialog"
        aria-label={form.mode === "new" ? "Add a statement" : "Edit the statement"}
        onMouseDown={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div className="sheet-head">
          <b>{form.mode === "new" ? "Add a statement" : `Edit ${heading(form.draft)}`}</b>
          <span className="grow" />
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close">
            ×
          </button>
        </div>
        <div className="sheet-body">
          <div className="paper-form-row">
            <label className="small">
              Kind
              <select className="field" value={d.name} onChange={(e) => setD({ ...d, name: e.target.value })} aria-label="Kind">
                {names.map((n) => (
                  <option key={n}>{n}</option>
                ))}
              </select>
            </label>
            <label className="small">
              Number
              <input className="field mono" value={d.number} placeholder="2.1" onChange={(e) => setD({ ...d, number: e.target.value })} aria-label="Number" autoFocus />
            </label>
            <label className="small">
              Page
              <input className="field mono paper-form-page" value={d.page ?? ""} inputMode="numeric" onChange={(e) => setD({ ...d, page: Number.parseInt(e.target.value, 10) || null })} aria-label="Page" />
            </label>
          </div>
          <label className="small paper-form-wide">
            Title (optional)
            <input className="field" value={d.title ?? ""} onChange={(e) => setD({ ...d, title: e.target.value })} aria-label="Title" />
          </label>
          {form.mode === "edit" && (
            <label className="small paper-form-wide">
              Anchor id (citations use it: change it only to fix it)
              <input className="field mono" value={d.id} onChange={(e) => setD({ ...d, id: e.target.value })} aria-label="Anchor id" />
            </label>
          )}
          <label className="small paper-form-wide">
            Text, as the paper has it
            <textarea className="field mono paper-form-text" value={d.text} onChange={(e) => setD({ ...d, text: e.target.value })} aria-label="Text" />
          </label>
          {preview && (
            <p className="faint small">
              Cite it as <span className="mono">@{preview}</span>
            </p>
          )}
          {error && (
            <p className="small fail" role="alert">
              {error}
            </p>
          )}
          <div className="export-actions">
            <span className="grow" />
            <button type="button" className="btn ghost" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="btn primary">
              {form.mode === "new" ? "Add" : "Save"}
            </button>
          </div>
        </div>
      </form>
    </div>
  );
}
