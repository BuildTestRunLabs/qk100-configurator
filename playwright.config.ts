import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "e2e",
  // Edge ships with Windows and is the engine WebView2 uses.
  use: { baseURL: "http://127.0.0.1:1420", channel: "msedge", viewport: { width: 1240, height: 800 } },
  webServer: { command: "npm run dev", url: "http://127.0.0.1:1420", reuseExistingServer: true },
});
