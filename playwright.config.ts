import { defineConfig, devices } from "@playwright/test";

// Not the app's dev port, so a running `tauri dev` (of this or another app) is never tested by mistake.
const port = 14230;
const baseURL = `http://localhost:${port}`;

// The UI in real engines against the in-memory backend (src/dev/mock.ts). WebKit with an iPhone
// profile is the closest a desktop machine gets to the iOS webview.
export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: 4,
  timeout: 20_000,
  expect: { timeout: 5_000 },
  reporter: "list",
  use: { baseURL, actionTimeout: 4_000, trace: "retain-on-failure" },
  projects: [
    { name: "iphone", testMatch: "mobile/**", use: devices["iPhone 15"] },
    { name: "android", testMatch: "mobile/**", use: devices["Pixel 7"] },
    { name: "desktop", testMatch: "desktop/**", use: { ...devices["Desktop Chrome"] } },
  ],
  webServer: { command: `bun run dev --port ${port}`, url: baseURL, reuseExistingServer: !process.env.CI },
});
