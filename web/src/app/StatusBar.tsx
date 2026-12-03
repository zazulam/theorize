// Status bar (product design §5.4): Python state · backends · agents · run and claims · cursor.

import { hiddenChecks, useLessons } from "../engine/lessons";
import { useApp } from "../engine/store";

export function StatusBar() {
  const doc = useApp((s) => (s.active ? s.open[s.active] : undefined));
  const cursor = useApp((s) => s.cursor);
  const proposals = useApp((s) => s.proposals.filter((p) => p.status === "open").length);
  const host = doc?.host;
  const busy = !!doc && Object.values(doc.cells).some((c) => c.status === "running");
  const hasPython = !!doc && doc.doc.blocks.some((b) => b.kind === "cell" && b.lang === "python");
  const state = !host || host.state === "dead" ? (host?.state === "dead" ? "stopped" : "not started") : busy ? "busy" : "ready";
  const dot = state === "ready" ? "var(--pass)" : state === "busy" ? "var(--warn)" : state === "stopped" ? "var(--fail)" : "var(--faint)";
  const backends = host?.backends.filter((b) => b.available && b.name !== "sympy") ?? [];
  const lessons = useLessons();
  // A quiz's questions aren't counted before it's marked.
  const hidden = doc ? hiddenChecks(doc, lessons) : null;
  const checks = doc ? Object.values(doc.checks).filter((c) => !hidden!.has(c.id)) : [];
  const pass = checks.filter((c) => c.status === "pass").length;
  const fail = checks.filter((c) => c.status === "fail" || c.status === "error").length;
  const runs = doc?.runs.length ?? 0;
  return (
    <footer className="statusbar">
      {hasPython || host ? (
        <span title={host ? `${host.executable} (pid ${host.pid})` : "Python starts on the first Python cell"}>
          <span className="dot" style={{ background: dot }} /> Python {state}
          {host && <span className="faint"> {host.version}</span>}
        </span>
      ) : (
        <span>
          <span className="dot" style={{ background: "var(--pass)" }} /> Native
        </span>
      )}
      {backends.length > 0 && <span className="faint">{backends.map((b) => `${b.name} ${b.version ?? ""}`.trim()).join(" · ")}</span>}
      {proposals > 0 && (
        <span className="agent">
          ◆ {proposals} proposal{proposals > 1 ? "s" : ""}
        </span>
      )}
      <span className="grow" />
      {doc && (
        <span>
          {runs > 0 ? `Run ${runs} · ` : ""}
          {checks.length === 0 ? (
            <span className="faint">{hidden?.size ? "quiz not marked yet" : "no claims"}</span>
          ) : (
            <>
              <span className="pass">{pass} pass</span>
              {fail > 0 && <span className="fail"> · {fail} fail</span>}
            </>
          )}
        </span>
      )}
      <span className="mono cursor-readout">{cursor ?? ""}</span>
    </footer>
  );
}
