// Lean companions in the paper pane (product design §14.6, L0): a paper's formalization,
// its declarations (read as text by the engine), links from statements, and a
// declaration's source opened beside the paper.

import { create } from "zustand";
import { engine } from "../engine/client";
import { toast } from "../engine/store";
import type { LeanDecl } from "../schema/generated/ts/LeanDecl";
import type { LeanSource } from "../schema/generated/ts/LeanSource";
import type { PaperInfo } from "../schema/generated/ts/PaperInfo";
import { openSettings } from "../app/SettingsSheet";
import { setPapers } from "./papers";

export interface LeanState {
  /** The declaration open beside the paper, and the paper it belongs to. */
  source: LeanSource | null;
  slug: string | null;
  /** The companion sheet is open. */
  sheet: boolean;
  /** Declarations by paper, once asked for. */
  decls: Record<string, LeanDecl[]>;
}

export const useLean = create<LeanState>(() => ({ source: null, slug: null, sheet: false, decls: {} }));

export function openCompanionSheet() {
  useLean.setState({ sheet: true });
}

export function closeLeanSource() {
  useLean.setState({ source: null, slug: null });
}

/** Open a declaration's source beside the paper. */
export async function openLeanSource(slug: string, name: string) {
  try {
    const r = await engine().ask({ type: "lean.source", paper: slug, name }, "lean.source");
    useLean.setState({ source: r.source, slug });
  } catch (e) {
    const msg = (e as Error).message;
    toast(msg, "error", msg.includes("add-on") ? { label: "Settings…", run: () => openSettings("addons") } : undefined);
  }
}

/** A paper's declarations (asked for once; [] if they can't be read). */
export async function loadDeclarations(slug: string, fresh = false): Promise<LeanDecl[]> {
  const have = useLean.getState().decls[slug];
  if (have && !fresh) return have;
  const r = await engine().ask({ type: "lean.declarations", paper: slug }, "lean.declarations");
  useLean.setState((s) => ({ decls: { ...s.decls, [slug]: r.declarations } }));
  return r.declarations;
}

/** Forget a paper's declarations (its companion changed). */
export function forgetDeclarations(slug: string) {
  useLean.setState((s) => {
    const decls = { ...s.decls };
    delete decls[slug];
    return { decls, ...(s.slug === slug ? { source: null, slug: null } : {}) };
  });
}

/** Take a `lean.companion` reply: the papers, and what the companion's tags linked. */
export function companionChanged(slug: string, papers: PaperInfo[], linked: string[]) {
  setPapers(papers);
  forgetDeclarations(slug);
  if (linked.length) toast(`Linked ${linked.length} statement${linked.length === 1 ? "" : "s"} from the companion: ${linked.join(", ")}`, "info");
}

/** Link a statement to a declaration (or unlink it, with `null`). */
export async function linkStatement(slug: string, statement: string, name: string | null) {
  try {
    const r = await engine().ask({ type: "lean.link", paper: slug, statement, name }, "papers");
    setPapers(r.papers);
  } catch (e) {
    toast((e as Error).message, "error");
  }
}

/** Declarations matching a search: every word of it in the name (or its file), best
 *  first: the last name component starting with the query, then shorter names. */
export function searchDecls(decls: LeanDecl[], query: string, limit = 40): LeanDecl[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return decls.slice(0, limit);
  const scored: { d: LeanDecl; score: number }[] = [];
  for (const d of decls) {
    const name = d.name.toLowerCase();
    const hay = `${name} ${d.file.toLowerCase()} ${d.paper.join(" ").toLowerCase()}`;
    if (!words.every((w) => hay.includes(w))) continue;
    const last = name.slice(name.lastIndexOf(".") + 1);
    const q = words.join(" ");
    let score = name.length;
    if (name === q || last === q) score -= 1000;
    else if (last.startsWith(q)) score -= 500;
    else if (name.includes(q)) score -= 200;
    scored.push({ d, score });
  }
  scored.sort((a, b) => a.score - b.score || a.d.name.localeCompare(b.d.name));
  return scored.slice(0, limit).map((x) => x.d);
}

/** `abcdef123456…` → `abcdef1`. */
export const shortCommit = (c: string | null) => (c ? c.slice(0, 7) : "");
