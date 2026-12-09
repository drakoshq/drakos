import { defineConfig, devices } from "@playwright/test";

const viewport = { width: 1440, height: 900 };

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
  use: { baseURL: "http://localhost:4173", viewport, deviceScaleFactor: 1, colorScheme: "dark" },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"], viewport, deviceScaleFactor: 1, colorScheme: "dark" } },
    { name: "webkit", use: { ...devices["Desktop Safari"], viewport, deviceScaleFactor: 1, colorScheme: "dark" } },
  ],
  webServer: { command: "npm run preview", url: "http://localhost:4173", reuseExistingServer: !process.env.CI },
});
