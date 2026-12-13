// A fresh engine per test file: a copy of examples/basics (or another example, or the
// e2e Lessons workspace, a fixed copy of the first sample lesson) served on a free port.
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), "../..");
const BIN = path.join(ROOT, "target/debug/theorize");
const PY = process.env.THEORIZE_TEST_PYTHON ?? path.join(ROOT, "target/test-python/bin/python");

export interface DevEngine {
  dir: string;
  url(doc?: string): string;
  stop(): void;
}

/** `example` names a folder of `examples/`, or `lessons` for `e2e/fixtures/lessons`.
 *  `dataDir`: the engine's app data folder (add-ons live there), instead of the real one. */
export async function startEngine(port: number, example = "basics", python = PY, opts: { dataDir?: string } = {}): Promise<DevEngine> {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "theorize-e2e-"));
  const src = example === "lessons" ? path.join(ROOT, "web/e2e/fixtures/lessons") : path.join(ROOT, "examples", example);
  fs.cpSync(src, dir, { recursive: true, filter: (p) => !p.includes(".theorize") });
  // A scripted ACP agent for the agent panel (never a real one in tests).
  const mock = path.join(ROOT, "crates/theorize-agents/tests/mock_acp_agent.py");
  fs.appendFileSync(path.join(dir, "theorize.toml"), `\n[[acp]]\nname = "Mock"\ncommand = "python3"\nargs = [${JSON.stringify(mock)}]\n`);
  const child: ChildProcess = spawn(BIN, ["serve", "--http", `127.0.0.1:${port}`], {
    cwd: dir,
    env: { ...process.env, THEORIZE_PYTHON: python, ...(opts.dataDir ? { THEORIZE_DATA_DIR: opts.dataDir } : {}) },
    stdio: "ignore",
  });
  const tokenFile = path.join(dir, ".theorize/engine.token");
  for (let i = 0; i < 100 && !fs.existsSync(tokenFile); i++) await new Promise((r) => setTimeout(r, 100));
  await new Promise((r) => setTimeout(r, 300));
  const token = fs.readFileSync(tokenFile, "utf8").trim();
  return {
    dir,
    url: (doc) => `/?ws=ws://127.0.0.1:${port}&token=${token}${doc ? `&doc=${encodeURIComponent(doc)}` : ""}`,
    stop: () => {
      child.kill();
      fs.rmSync(dir, { recursive: true, force: true });
    },
  };
}
