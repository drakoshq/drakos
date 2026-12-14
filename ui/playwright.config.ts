import { defineConfig, devices } from "@playwright/test";

const viewport = { width: 1440, height: 900 };
// PW_PORT lets parallel runs (other checkouts, other agents) each use their own
// preview server instead of silently testing whichever one holds the default port.
const port = Number(process.env.PW_PORT ?? 4173);
const ownPort = process.env.PW_PORT !== undefined;

export default defineConfig({
  testDir: "tests",
  testMatch: "*.spec.ts",
  snapshotPathTemplate: "{testDir}/__screens__/{projectName}/{arg}{ext}",
  // Baselines are rendered on Linux CI. Local runs only write screens-out/ for review.
  // CI writes any missing baseline (uploaded as the ui-screens artifact for review);
  // once committed, a mismatch fails the build.
  ignoreSnapshots: !process.env.CI,
  updateSnapshots: process.env.CI ? "missing" : "none",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002 } },
  use: { baseURL: `http://localhost:${port}`, viewport, deviceScaleFactor: 1, colorScheme: "dark" },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"], viewport, deviceScaleFactor: 1, colorScheme: "dark" } },
    { name: "webkit", use: { ...devices["Desktop Safari"], viewport, deviceScaleFactor: 1, colorScheme: "dark" } },
  ],
  webServer: {
    command: `npm run preview -- --port ${port} --strictPort`,
    url: `http://localhost:${port}`,
    reuseExistingServer: !process.env.CI && !ownPort,
  },
});
