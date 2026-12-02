import { defineConfig } from "@playwright/test";

// Uses the installed Google Chrome (no browser download).
export default defineConfig({
  testDir: "e2e",
  timeout: 60_000,
  use: { screenshot: "only-on-failure", channel: "chrome", baseURL: "http://localhost:5173", viewport: { width: 1440, height: 900 } },
  webServer: { command: "npx vite --port 5173 --strictPort", url: "http://localhost:5173", reuseExistingServer: true, timeout: 60_000 },
});
