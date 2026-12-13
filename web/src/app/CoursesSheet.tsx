// Courses from other places: a GitHub repository or a folder, added to this workspace's
// courses/ (the engine's course sources). Adding shows what a source holds first, and
// says when its lessons have Python cells, which run on this computer.

import { useEffect, useState } from "react";
import { create } from "zustand";
import { engine } from "../engine/client";
import { toast } from "../engine/store";
import { inTauri } from "../engine/transport";
import { loadLessons } from "../engine/lessons";
import { AddonNotice } from "./AddonNotice";
import type { SourceInfo } from "../schema/generated/ts/SourceInfo";
import type { SourcePreview } from "../schema/generated/ts/SourcePreview";
import type { InstallReport } from "../schema/generated/ts/InstallReport";

const useCourses = create<{ open: boolean }>(() => ({ open: false }));

export function openCourses() {
  useCourses.setState({ open: true });
}

const short = (c: string | null) => (c ? c.slice(0, 12) : "");

function reportText(r: InstallReport): string {
  const n = r.added.length;
  return `${r.source}: ${n} new lesson${n === 1 ? "" : "s"}${r.kept ? `, ${r.kept} kept as you left them` : ""}`;
}

export function CoursesSheet() {
  const open = useCourses((s) => s.open);
  const [sources, setSources] = useState<SourceInfo[]>([]);
  const [spec, setSpec] = useState("");
  const [preview, setPreview] = useState<SourcePreview | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const close = () => useCourses.setState({ open: false });

  const refresh = async () => {
    try {
      const r = await engine().ask({ type: "course_sources.list" }, "course_sources");
      setSources(r.sources);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  useEffect(() => {
    if (!open) return;
    setSpec("");
    setPreview(null);
    setError(null);
    void refresh();
    const h = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [open]);
  if (!open) return null;

  const run = async <T,>(label: string, f: () => Promise<T>): Promise<T | null> => {
    setBusy(label);
    setError(null);
    try {
      return await f();
    } catch (e) {
      setError((e as Error).message);
      return null;
    } finally {
      setBusy(null);
    }
  };
  const doPreview = async (s = spec) => {
    if (!s.trim()) return;
    setPreview(null);
    const r = await run("Fetching…", () => engine().ask({ type: "course_sources.preview", source: s.trim() }, "course_sources.preview"));
    if (r) setPreview(r.preview);
  };
  const install = async () => {
    const r = await run("Installing…", () => engine().ask({ type: "course_sources.add", source: spec.trim() }, "course_sources.installed"));
    if (!r) return;
    toast(r.reports.map(reportText).join("; "), "info");
    setSpec("");
    setPreview(null);
    await Promise.all([refresh(), loadLessons()]);
  };
  const update = async (key: string | null) => {
    const r = await run("Updating…", () => engine().ask({ type: "course_sources.update", key }, "course_sources.installed"));
    if (!r) return;
    toast(r.reports.map(reportText).join("; ") || "Up to date", "info");
    await Promise.all([refresh(), loadLessons()]);
  };
  const remove = async (s: SourceInfo) => {
    if (!confirm(`Stop using ${s.source}? Its courses stay in courses/ with your answers.`)) return;
    const r = await run("Removing…", () => engine().ask({ type: "course_sources.remove", key: s.key, delete_courses: false }, "course_sources"));
    if (r) setSources(r.sources);
    await loadLessons();
  };
  const chooseFolder = async () => {
    const { open: pick } = await import("@tauri-apps/plugin-dialog");
    const r = await pick({ directory: true, multiple: false, title: "A course, or a folder of courses" });
    if (typeof r === "string") {
      setSpec(r);
      void doPreview(r);
    }
  };
  const python = preview?.courses.some((c) => c.python);

  return (
    <div className="sheet-backdrop" onMouseDown={close}>
      <div className="sheet card courses-sheet" role="dialog" aria-label="Courses" onMouseDown={(e) => e.stopPropagation()}>
        <div className="sheet-head">
          <b>Courses</b>
          <span className="grow" />
          <button type="button" className="icon-btn" onClick={close} aria-label="Close">
            ×
          </button>
        </div>
        <div className="sheet-body">
          <p className="muted small">
            Add courses from a GitHub repository or a folder. They go in <span className="mono">courses/</span> next to the ones you have; updating brings new lessons and keeps your
            answers.
          </p>
          <form
            className="export-opt"
            onSubmit={(e) => {
              e.preventDefault();
              void doPreview();
            }}
          >
            <input
              className="field mono"
              value={spec}
              placeholder="github:owner/repo, a github.com link, or a folder"
              aria-label="Course source"
              onChange={(e) => {
                setSpec(e.target.value);
                setPreview(null);
              }}
            />
            {inTauri() && (
              <button type="button" className="btn ghost" onClick={() => void chooseFolder()}>
                Folder…
              </button>
            )}
            <button type="submit" className="btn" disabled={!spec.trim() || !!busy}>
              Preview
            </button>
          </form>
          {busy && <p className="faint small">{busy}</p>}
          {error && (
            <p className="small fail" role="alert">
              {error}
            </p>
          )}
          {preview && (
            <div className="courses-preview" aria-label="What this source holds">
              <div className="small">
                <b>{preview.source}</b>
                {preview.commit && <span className="faint mono"> at {short(preview.commit)}</span>}
              </div>
              <ul className="small">
                {preview.courses.map((c) => (
                  <li key={c.name}>
                    {c.title} <span className="faint">
                      · {c.lessons} lesson{c.lessons === 1 ? "" : "s"}
                      {c.python ? " · Python" : ""} → courses/{c.name}
                    </span>
                  </li>
                ))}
              </ul>
              {preview.courses.some((c) => c.packs.length) && (
                <p className="small">
                  Needs Python packs <span className="mono">{[...new Set(preview.courses.flatMap((c) => c.packs))].join(", ")}</span>, which are added to this workspace.
                </p>
              )}
              <AddonNotice ids={preview.courses.flatMap((c) => c.requires)} what={preview.courses.length === 1 ? "This course" : "A course here"} />
              {preview.skipped.length > 0 && <p className="faint small">Left out (not course files): {preview.skipped.join(", ")}</p>}
              {python && (
                <p className="small warn" role="note">
                  These lessons have Python cells, which run on this computer when you run them. Only add courses from people you trust.
                </p>
              )}
              <div className="export-actions">
                <span className="grow" />
                <button type="button" className="btn primary" disabled={!!busy} onClick={() => void install()}>
                  Install
                </button>
              </div>
            </div>
          )}
          {sources.length > 0 && (
            <div className="courses-sources">
              <div className="export-actions">
                <span className="section-label">Sources</span>
                <span className="grow" />
                <button type="button" className="btn ghost" disabled={!!busy} onClick={() => void update(null)}>
                  Update all
                </button>
              </div>
              {sources.map((s) => (
                <div key={s.key} className="courses-source">
                  <div className="trunc small">
                    <span className="mono">{s.source}</span>
                    {s.commit && <span className="faint mono"> at {short(s.commit)}</span>}
                    <div className="faint">{s.courses.length ? s.courses.join(", ") : "not installed yet"}</div>
                  </div>
                  <span className="grow" />
                  <button type="button" className="btn ghost" disabled={!!busy} onClick={() => void update(s.key)}>
                    Update
                  </button>
                  <button type="button" className="btn ghost" disabled={!!busy} onClick={() => void remove(s)}>
                    Remove
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
