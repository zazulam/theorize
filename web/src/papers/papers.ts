// Papers (product design §14.4): the workspace's papers, the paper pane's state, and
// anchors (`@lemma-2.1`, `@paper:lemma-2.1`, `{@lemma-2.1}` in prose) that lead to them.

import { create } from "zustand";
import { engine } from "../engine/client";
import { openDoc, toast, useApp } from "../engine/store";
import type { Citation } from "../schema/generated/ts/Citation";
import type { PaperInfo } from "../schema/generated/ts/PaperInfo";
import type { Statement } from "../schema/generated/ts/Statement";
import type { StatementInfo } from "../schema/generated/ts/StatementInfo";

export interface PapersState {
  papers: PaperInfo[];
  loaded: boolean;
  /** The paper pane is showing (in the view column). */
  pane: boolean;
  /** The paper shown in the pane. */
  slug: string | null;
  /** The statement picked in the pane. */
  focus: string | null;
  /** Bumped to ask the PDF to scroll to the focused statement again. */
  jump: number;
  /** The add-a-paper sheet is open. */
  sheet: boolean;
}

export const usePapers = create<PapersState>(() => ({
  papers: [],
  loaded: false,
  pane: false,
  slug: null,
  focus: null,
  jump: 0,
  sheet: false,
}));

let subscribed = false;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;

/** Keep statuses current while the pane is open: claims re-run, so statuses change. */
function subscribe() {
  if (subscribed) return;
  subscribed = true;
  engine().on((m) => {
    if (!usePapers.getState().pane) return;
    if (m.type === "check.update" || m.type === "cell.done" || m.type === "doc.changed") {
      clearTimeout(refreshTimer);
      refreshTimer = setTimeout(() => void refreshPapers(), 600);
    }
  });
}

/** Take a `papers` reply. */
export function setPapers(papers: PaperInfo[]) {
  const s = usePapers.getState();
  const slug = s.slug && papers.some((p) => p.slug === s.slug) ? s.slug : (papers[0]?.slug ?? null);
  usePapers.setState({ papers, loaded: true, slug });
}

export async function refreshPapers(): Promise<PaperInfo[]> {
  subscribe();
  const r = await engine().ask({ type: "papers.list" }, "papers");
  setPapers(r.papers);
  return r.papers;
}

export function openPapersSheet() {
  usePapers.setState({ sheet: true });
}

/** Show the paper pane (at a paper and statement, if given). */
export async function openPaperPane(slug?: string, statement?: string) {
  usePapers.setState((s) => ({
    pane: true,
    slug: slug ?? s.slug,
    focus: statement ?? (slug && slug !== s.slug ? null : s.focus),
    jump: statement ? s.jump + 1 : s.jump,
  }));
  await refreshPapers().catch((e: Error) => toast(e.message, "error"));
}

export function closePaperPane() {
  usePapers.setState({ pane: false });
}

/** Pick a statement in the pane (and scroll the PDF to it). */
export function focusStatement(id: string | null) {
  usePapers.setState((s) => ({ focus: id, jump: s.jump + 1 }));
}

/** `lemma-2.1` → (null, "lemma-2.1"); `notes:eq-4` → ("notes", "eq-4"). */
export function parseAnchor(key: string): { paper: string | null; id: string } | null {
  const m = /^(?:([A-Za-z0-9_-]+):)?([A-Za-z][A-Za-z0-9_.-]*)$/.exec(key.trim().replace(/^@/, ""));
  if (!m || m[2].endsWith(".")) return null;
  return { paper: m[1] ?? null, id: m[2] };
}

/** The paper and statement an anchor names, or why it names none (as the engine says). */
export function resolveAnchor(papers: PaperInfo[], key: string): { slug: string; id: string } | { error: string } {
  const a = parseAnchor(key);
  if (!a) return { error: `“${key}” isn't an anchor` };
  const has = (p: PaperInfo) => p.statements.some((s) => s.statement.id === a.id);
  if (a.paper) {
    const p = papers.find((x) => x.slug === a.paper);
    if (!p) return { error: `There's no paper “${a.paper}” in this workspace` };
    return has(p) ? { slug: p.slug, id: a.id } : { error: `The paper “${a.paper}” has no statement ${a.id}` };
  }
  const found = papers.filter(has);
  if (found.length === 1) return { slug: found[0].slug, id: a.id };
  if (found.length === 0) return { error: `No paper here has a statement ${a.id}` };
  return { error: `${a.id} is in several papers (${found.map((p) => p.slug).join(", ")}): write @${found[0].slug}:${a.id}` };
}

/** Open the pane at the statement an anchor names. */
export async function openAnchor(key: string) {
  let papers = usePapers.getState().papers;
  try {
    papers = await refreshPapers();
  } catch {
    /* use what we have */
  }
  const r = resolveAnchor(papers, key);
  if ("error" in r) {
    toast(r.error, "error", { label: "Papers…", run: openPapersSheet });
    return;
  }
  await openPaperPane(r.slug, r.id);
}

/** Go to where a scratchpad cites a statement. */
export async function goToCitation(c: Citation) {
  try {
    await openDoc(c.doc);
    useApp.setState({ active: c.doc });
    window.dispatchEvent(new CustomEvent("theorize:reveal-at", { detail: { doc: c.doc, at: c.at } }));
  } catch (e) {
    toast((e as Error).message, "error");
  }
}

/** The short kind used in ids, as the engine makes it: `Definition` → `def`. */
export function kindOf(name: string): string {
  const lower = name.trim().toLowerCase();
  if (lower === "definition") return "def";
  if (lower === "equation") return "eq";
  const k = lower.replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
  return k || "statement";
}

/** `<kind>-<number>`, lowercased, as anchors write it. */
export function statementId(kind: string, number: string): string {
  const n = number
    .toLowerCase()
    .replace(/\s+/g, "-")
    .replace(/[^a-z0-9_.-]/g, "")
    .replace(/^[.-]+|[.-]+$/g, "");
  return `${kind}-${n}`;
}

/** The names a reader picks from when adding a statement. */
export const STATEMENT_NAMES = ["Theorem", "Lemma", "Proposition", "Corollary", "Definition", "Remark", "Example", "Conjecture", "Equation", "Section"];

/** How a statement is headed: `Lemma 2.1`, `Equation (4)`, `Section 2 Setup`. */
export function heading(s: Statement): string {
  const num = s.number ? (s.kind === "eq" ? `(${s.number})` : s.number) : "";
  return [s.name, num].filter(Boolean).join(" ");
}

/** A statement's claims: how many pass, fail, and haven't run. */
export function tally(st: StatementInfo) {
  const claims = st.citations.filter((c) => c.kind !== "prose");
  return {
    pass: claims.filter((c) => c.status === "pass").length,
    fail: claims.filter((c) => c.status === "fail" || c.status === "error").length,
    total: claims.length,
  };
}

const squash = (s: string) => s.replace(/\s+/g, "").toLowerCase();

/** The PDF page (1-based) a statement is on, from each page's text: where its heading
 *  (`Lemma 2.1.`, a section's number and title, an equation's `(4)`) appears, preferring
 *  a heading over a mention ("by Lemma 2.1"). `null` when it can't be found. */
export function findPage(pages: string[], s: Statement): number | null {
  if (s.page) return s.page;
  if (!s.number) return null;
  const flat = pages.map(squash);
  const needles: string[] = [];
  if (s.kind === "eq") needles.push(`(${squash(s.number)})`);
  else if (s.kind === "section" || s.kind === "chapter") {
    if (s.title) needles.push(squash(`${s.number}${s.title}`).slice(0, 40));
    needles.push(squash(`${s.name}${s.number}`));
  } else needles.push(squash(`${s.name}${s.number}`));
  for (const needle of needles) {
    let first: number | null = null;
    for (let p = 0; p < flat.length; p++) {
      const t = flat[p];
      for (let i = t.indexOf(needle); i >= 0; i = t.indexOf(needle, i + 1)) {
        const next = t[i + needle.length] ?? "";
        const after = t[i + needle.length + 1] ?? "";
        // `Lemma 2.1` isn't `Lemma 2.10` or `Lemma 2.1.3`.
        if (s.kind !== "eq" && (/[0-9]/.test(next) || (next === "." && /[0-9]/.test(after)))) continue;
        first ??= p + 1;
        if (s.kind === "eq" || s.kind === "section" || /^[.:(]/.test(next)) return p + 1;
      }
    }
    if (first !== null) return first;
  }
  return null;
}

/** The anchors written in a line of a th cell: `@id` words outside strings and comments. */
export function codeAnchors(line: string): { from: number; to: number; key: string }[] {
  let code = line;
  let inStr = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (inStr && c === "\\") i++;
    else if (c === '"') inStr = !inStr;
    else if (c === "#" && !inStr) {
      code = line.slice(0, i);
      break;
    }
  }
  const out: { from: number; to: number; key: string }[] = [];
  const re = /(^|\s)@((?:[A-Za-z0-9_-]+:)?[A-Za-z][A-Za-z0-9_.-]*)(?=\s|$)/g;
  for (let m = re.exec(code); m; m = re.exec(code)) {
    const key = m[2];
    if (key.endsWith(".")) continue;
    // Only inside a string's quotes would it be text: count quotes before it.
    const before = code.slice(0, m.index);
    if ((before.split('"').length - 1) % 2 === 1) continue;
    const from = m.index + m[1].length;
    out.push({ from, to: from + 1 + key.length, key });
  }
  return out;
}

/** `{@id}` anchors in prose text. */
export function proseAnchors(text: string): { from: number; to: number; key: string }[] {
  const out: { from: number; to: number; key: string }[] = [];
  const re = /\{@((?:[A-Za-z0-9_-]+:)?[A-Za-z][A-Za-z0-9_.-]*)\}/g;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m[1].endsWith(".")) continue;
    out.push({ from: m.index, to: m.index + m[0].length, key: m[1] });
  }
  return out;
}
