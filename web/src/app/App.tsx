// Routes: `?gallery` (view gallery), `?explore` (Explore mode), the desktop app
// (launcher, then a workspace), or a browser attached to `theorize serve --http`
// (`?ws=ws://127.0.0.1:7357&token=…`).

import { lazy, Suspense, useEffect, useState } from "react";
import { inTauri } from "../engine/transport";
import { Gallery } from "../views/Gallery";
import { Launcher } from "./Launcher";

const Workspace = lazy(() => import("./Workspace").then((m) => ({ default: m.Workspace })));
const Explore = lazy(() => import("../explore/Explore").then((m) => ({ default: m.Explore })));

type Route = { kind: "launcher" } | { kind: "workspace" } | { kind: "explore" } | { kind: "loading" };

export function App() {
  const q = new URLSearchParams(location.search);
  const [route, setRoute] = useState<Route>(() =>
    q.has("gallery") ? { kind: "loading" } : q.has("explore") ? { kind: "explore" } : q.has("ws") ? { kind: "workspace" } : inTauri() ? { kind: "loading" } : { kind: "workspace" },
  );
  useEffect(() => {
    if (route.kind !== "loading" || q.has("gallery")) return;
    // In the app: reopen the window's workspace after a reload, else show the launcher.
    void import("@tauri-apps/api/core").then(({ invoke }) =>
      invoke<{ name: string } | null>("engine_current").then((cur) => setRoute(cur ? { kind: "workspace" } : { kind: "launcher" })),
    );
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  if (q.has("gallery")) return <Gallery />;
  // Leave the workspace: the app forgets it (and stops its agents), so a reload shows
  // the launcher rather than the workspace again.
  const leave = async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("engine_close").catch(() => {});
    setRoute({ kind: "launcher" });
  };
  const open = async (root: string) => {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("engine_open", { path: root });
    setRoute({ kind: "workspace" });
  };
  return (
    <Suspense fallback={null}>
      {route.kind === "launcher" && <Launcher onOpen={open} onExplore={() => setRoute({ kind: "explore" })} />}
      {route.kind === "workspace" && <Workspace onDisconnect={inTauri() ? () => void leave() : undefined} />}
      {route.kind === "explore" && <Explore onBack={inTauri() ? () => setRoute({ kind: "launcher" }) : undefined} />}
    </Suspense>
  );
}
