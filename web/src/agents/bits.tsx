// Small shared pieces for the agent panel: the agent glyph, tool-kind icons, formatting.

import {
  BookOpen,
  Camera,
  Eye,
  FilePen,
  FolderInput,
  Globe,
  GitPullRequestArrow,
  Lightbulb,
  Play,
  Search,
  ShieldX,
  SlidersHorizontal,
  Trash2,
  Wrench,
  Plug,
  Check,
  Pencil,
  type LucideIcon,
} from "lucide-react";
import { useApp } from "../engine/store";

/** The agent glyph (product design §9.5): a four-point spark. */
export function AgentGlyph({ size = 16, className }: { size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
      <path d="M8 1.5v3M8 11.5v3M1.5 8h3M11.5 8h3" />
      <path d="M8 5l1 2 2 1-2 1-1 2-1-2-2-1 2-1z" />
    </svg>
  );
}

/** The proposal glyph (§9.5). */
export function ProposalGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="4" cy="3.5" r="1.5" />
      <circle cx="4" cy="12.5" r="1.5" />
      <circle cx="12" cy="6" r="1.5" />
      <path d="M4 5v6M12 7.5c0 3-8 2-8 3.5" />
    </svg>
  );
}

const TOOL_ICONS: Record<string, LucideIcon> = {
  read: BookOpen,
  edit: FilePen,
  delete: Trash2,
  move: FolderInput,
  search: Search,
  execute: Play,
  think: Lightbulb,
  fetch: Globe,
  other: Wrench,
};
export const toolIcon = (kind: string) => TOOL_ICONS[kind] ?? Wrench;

const ACTION_ICONS: Record<string, LucideIcon> = {
  session: Plug,
  read: Eye,
  query: Search,
  "param.set": SlidersHorizontal,
  proposal: GitPullRequestArrow,
  edit: Pencil,
  run: Play,
  check: Check,
  snapshot: Camera,
  denied: ShieldX,
};
export const actionIcon = (a: string) => ACTION_ICONS[a] ?? Wrench;

export const ACTION_LABEL: Record<string, string> = {
  session: "session",
  read: "read",
  query: "query",
  "param.set": "param",
  proposal: "proposal",
  edit: "decision",
  run: "run",
  check: "claim",
  snapshot: "snapshot",
  denied: "denied",
};

export function fmtDuration(ms: number): string {
  if (ms < 1000) return `${Math.max(1, Math.round(ms / 10) * 10)} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)} s`;
  return `${Math.floor(ms / 60_000)} m ${Math.round((ms % 60_000) / 1000)} s`;
}

export function fmtTime(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" });
}

export function fmtDay(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return `Today ${d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" })}`;
  return d.toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

/** A document's path for display (from the doc list or the open docs). */
export function useDocPath(doc: string | null | undefined): string {
  return useApp((s) => (doc ? (s.docs.find((d) => d.id === doc)?.path ?? s.open[doc]?.doc.path ?? doc) : ""));
}

export function basename(path: string) {
  return path.split("/").pop() ?? path;
}
