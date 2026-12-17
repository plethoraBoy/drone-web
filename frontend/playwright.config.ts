import { defineConfig, devices } from "@playwright/test";

/**
 * Browser E2E suite. Expects the stack to be running:
 *
 *   docker compose up -d        # backend + frontend on :3010
 *   npx playwright test
 *
 * Override targets with E2E_BASE_URL / E2E_API_URL.
 */
export default defineConfig({
  testDir: "./e2e",
  timeout: 60_000,
  fullyParallel: false,
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["github"], ["list"]] : "list",
  use: {
    baseURL: process.env.E2E_BASE_URL ?? "http://localhost:3010",
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
});
