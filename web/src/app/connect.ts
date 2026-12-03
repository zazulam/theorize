// Connect to the engine: in-process through Tauri, or a dev engine over WebSocket.

import { EngineClient, setEngine } from "../engine/client";
import { handleEvent, loadWorkspace } from "../engine/store";
import { TauriTransport, WsTransport, inTauri } from "../engine/transport";

/** Connect to an engine reachable now: `?ws=…&token=…` (browser) or the Tauri bridge. */
export async function connect(): Promise<EngineClient> {
  const q = new URLSearchParams(location.search);
  let client: EngineClient;
  if (q.get("ws")) {
    const t = await WsTransport.connect(q.get("ws")!);
    client = new EngineClient(t);
    // Attached clients authenticate with the token from .theorize/engine.token.
    await client.request({ type: "hello", protocol: 1, client: "theorize-web", token: q.get("token") });
  } else if (inTauri()) {
    client = new EngineClient(await TauriTransport.connect());
  } else {
    throw new Error("No engine: open this page from the Theorize app, or run `theorize serve --http 127.0.0.1:7357` and add ?ws=ws://127.0.0.1:7357&token=… to the URL.");
  }
  client.on((m) => handleEvent(m));
  setEngine(client);
  await loadWorkspace();
  const { loadProposals, listAgents } = await import("../engine/agents");
  await Promise.allSettled([loadProposals(), listAgents()]);
  const { watchLessons } = await import("../engine/lessons");
  watchLessons();
  return client;
}
