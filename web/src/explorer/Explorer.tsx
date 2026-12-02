// Explorer (product design §6.7): Scratchpads · Objects · Claims · Runs.

import { ChevronDown, ChevronRight, FilePlus, FileText, Star } from "lucide-react";
import { useMemo, useState, type ReactNode } from "react";
import type { Run } from "../schema/generated/ts/Run";
import { openDoc, openView, select, useApp } from "../engine/store";
import { newScratchpad } from "../app/Palette";
import { RunsSheet } from "./RunsSheet";
import { FAMILY_GLYPH } from "./glyphs";
import "./explorer.css";

export function Explorer({ collapsed, onExpand }: { collapsed: boolean; onExpand(): void }) {
  if (collapsed)
    return (
      <nav className="explorer rail" aria-label="Explorer">
        <button className="icon-btn" title="Explorer" onClick={onExpand}>
          <FileText size={16} />
        </button>
      </nav>
    );
  return (
    <nav className="explorer" aria-label="Explorer">
      <Files />
      <Objects />
      <Claims />
      <Runs />
    </nav>
  );
}

function Section({ title, extra, children, defaultOpen = true }: { title: string; extra?: ReactNode; children: ReactNode; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <section className="ex-section">
      <button className="ex-head" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
        {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        <span className="section-label">{title}</span>
        <span className="grow" />
        {extra}
      </button>
      {open && <div className="ex-body">{children}</div>}
    </section>
  );
}

function Files() {
  const docs = useApp((s) => s.docs);
  const active = useApp((s) => s.active);
  const open = useApp((s) => s.open);
  const tree = useMemo(() => {
    const dirs = new Map<string, typeof docs>();
    for (const d of docs) {
      const i = d.path.lastIndexOf("/");
      const dir = i < 0 ? "" : d.path.slice(0, i);
      dirs.set(dir, [...(dirs.get(dir) ?? []), d]);
    }
    return [...dirs.entries()].sort();
  }, [docs]);
  return (
    <Section
      title="Scratchpads"
      extra={
        <span
          className="icon-btn"
          role="button"
          title="New scratchpad (⌘N)"
          onClick={(e) => {
            e.stopPropagation();
            void newScratchpad();
          }}
        >
          <FilePlus size={13} />
        </span>
      }
    >
      {tree.map(([dir, list]) => (
        <div key={dir}>
          {dir && <div className="ex-dir faint">▾ {dir}</div>}
          {list.map((d) => {
            const st = open[d.id];
            const failing = st && Object.values(st.checks).some((c) => c.status === "fail" || c.status === "error");
            const py = st?.host && st.host.state !== "dead";
            return (
              <button key={d.id} className={`ex-row ${d.id === active ? "on" : ""} ${dir ? "indent" : ""}`} onClick={() => void openDoc(d.id)} title={d.title}>
                <span>{d.path.split("/").pop()}</span>
                <span className="grow" />
                {py && <span className="faint" title="Python running">py</span>}
                {failing && <span className="fail" title="a claim fails">●</span>}
              </button>
            );
          })}
        </div>
      ))}
    </Section>
  );
}

function Objects() {
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const objs = doc ? Object.values(doc.objects).filter((o) => !o.names[0].startsWith("_")) : [];
  return (
    <Section title="Objects" extra={doc && <span className="faint small">{doc.doc.path.split("/").pop()}</span>}>
      {objs.length === 0 && <div className="faint small pad">Objects your code creates appear here.</div>}
      {objs.map((o) => (
        <button
          key={o.id}
          className={`ex-row obj ${o.status !== "ok" ? "stale" : ""}`}
          title={o.summary}
          draggable
          onDragStart={(e) => e.dataTransfer.setData("application/x-theorize-object", JSON.stringify({ doc: doc!.doc.id, name: o.names[0], kind: o.views[0] }))}
          onClick={() => {
            select({ oid: o.id, doc: doc!.doc.id });
            if (o.views[0]) openView(doc!.doc.id, o.names[0], o.views[0]);
          }}
        >
          <span className="glyph">{FAMILY_GLYPH(o.type.name)}</span>
          <i className="math">{o.names[0]}</i>
          <span className="faint small trunc">{o.type.name}</span>
        </button>
      ))}
    </Section>
  );
}

function Claims() {
  const open = useApp((s) => s.open);
  const all = Object.values(open).flatMap((d) => Object.values(d.checks).map((c) => ({ c, d })));
  const pass = all.filter(({ c }) => c.status === "pass").length;
  return (
    <Section title="Claims" extra={all.length > 0 && <span className={pass === all.length ? "pass small" : "fail small"}>{pass === all.length ? `${pass} ✓` : `${all.length - pass} ✗`}</span>}>
      {all.length === 0 && <div className="faint small pad">Write th.check(...) or `check …` to track a claim.</div>}
      {all.map(({ c, d }) => {
        const glyph = c.status === "pass" ? "✓" : c.status === "fail" ? "✗" : c.status === "error" ? "⚠" : "○";
        const cls = c.status === "pass" ? "pass" : c.status === "fail" ? "fail" : c.status === "error" ? "warn" : "faint";
        const failedAt = d.failedAt[c.id];
        return (
          <button key={c.id} className="ex-row claim" title={c.message ?? c.expr} onClick={() => useApp.setState({ active: d.doc.id })}>
            <span className={cls}>{glyph}</span>
            <span className="claim-text">
              <span>{c.label}</span>
              {c.status !== "pass" && c.message && <span className="faint small trunc">{c.message}</span>}
              {failedAt && c.status === "pass" && <span className="warn small">failed at {failedAt}</span>}
            </span>
            <span className="faint small">{d.doc.path.split("/").pop()?.replace(".md", "")}</span>
          </button>
        );
      })}
    </Section>
  );
}

function Runs() {
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const [picked, setPicked] = useState<Run[]>([]);
  const [sheet, setSheet] = useState(false);
  const runs = doc?.runs ?? [];
  const n = runs.length;
  return (
    <Section title="Runs">
      {runs.length === 0 && <div className="faint small pad">Runs are recorded when you run cells.</div>}
      {runs.slice(0, 30).map((r, i) => {
        const on = picked.some((p) => p.id === r.id);
        return (
          <button
            key={r.id}
            className={`ex-row run ${on ? "on" : ""}`}
            onClick={(e) => {
              const next = e.shiftKey || e.metaKey ? (on ? picked.filter((p) => p.id !== r.id) : [...picked, r].slice(-2)) : on && picked.length === 1 ? [] : [r];
              setPicked(next);
            }}
            onDoubleClick={() => {
              setPicked([r]);
              setSheet(true);
            }}
            title="Click to select, ⇧-click a second run to compare; double-click to open"
          >
            {r.pinned ? <Star size={11} className="warn" /> : <span style={{ width: 11 }} />}
            <span>Run {n - i}</span>
            <span className={`small ${r.status === "ok" ? "pass" : r.status === "error" ? "fail" : "faint"}`}>{r.status === "ok" ? "✓" : r.status === "error" ? "✗" : "…"}</span>
            <span className="grow" />
            <span className="faint small mono">{new Date(r.started).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</span>
          </button>
        );
      })}
      {picked.length > 0 && (
        <div className="runs-actions">
          <button className="btn" onClick={() => setSheet(true)}>
            {picked.length === 2 ? "Compare" : "Open run"}
          </button>
          <span className="faint small">{picked.length === 1 ? "⇧-click another to compare" : ""}</span>
        </div>
      )}
      {sheet && doc && picked.length > 0 && <RunsSheet doc={doc.doc.id} runs={picked} numberOf={(id) => n - runs.findIndex((r) => r.id === id)} onClose={() => setSheet(false)} />}
    </Section>
  );
}
