import { X } from "lucide-react";
import { hiddenChecks, useLessons } from "../engine/lessons";
import { closeDoc, useApp } from "../engine/store";

export function EditorTabs() {
  const tabs = useApp((s) => s.tabs);
  const active = useApp((s) => s.active);
  const open = useApp((s) => s.open);
  const lessons = useLessons();
  return (
    <div className="tabs editor-tabs" role="tablist">
      {tabs.map((id) => {
        const d = open[id];
        const name = d?.doc.path.split("/").pop() ?? id;
        // (a quiz's questions aren't marked before it's submitted)
        const hidden = d ? hiddenChecks(d, lessons) : null;
        const failing = d && Object.values(d.checks).some((c) => (c.status === "fail" || c.status === "error") && !hidden!.has(c.id));
        return (
          <div key={id} role="tab" aria-selected={id === active} className={`tab ${id === active ? "on" : ""}`} onClick={() => useApp.setState({ active: id })}>
            <span>{name}</span>
            {failing && <span className="fail" title="a claim fails">●</span>}
            <button
              className="tab-x"
              aria-label={`Close ${name}`}
              onClick={(e) => {
                e.stopPropagation();
                closeDoc(id);
              }}
            >
              <X size={12} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
