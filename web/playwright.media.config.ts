import { defineConfig } from "@playwright/test";

// Records the README and website GIFs (web/media/), apart from the e2e tests: `just media`.
export default defineConfig({
  testDir: "media",
  timeout: 10 * 60_000,
  workers: 1,
  use: { channel: "chrome", baseURL: "http://localhost:5173", viewport: { width: 1440, height: 900 } },
  webServer: { command: "npx vite --port 5173 --strictPort", url: "http://localhost:5173", reuseExistingServer: true, timeout: 60_000 },
});
