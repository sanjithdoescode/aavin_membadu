import { existsSync } from "node:fs";
import { defineConfig, devices } from "@playwright/test";

const e2eDbName = process.env.E2E_MONGODB_DB || `aavin_membadu_e2e_${process.pid}`;
process.env.E2E_MONGODB_DB = e2eDbName;

const backendPort = Number(process.env.E2E_BACKEND_PORT || 18190);
const frontendPort = Number(process.env.E2E_FRONTEND_PORT || 15173);
const baseURL = `http://127.0.0.1:${frontendPort}`;
const mongodbUri = process.env.MONGODB_URI || "mongodb://127.0.0.1:27017";
const adminPassword = process.env.E2E_ADMIN_PASSWORD || "Aavin@Admin2026";

const localChromePath = "/usr/bin/google-chrome";
const useSystemChrome =
  !process.env.CI && !process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH && existsSync(localChromePath);

export default defineConfig({
  testDir: "./tests/e2e",
  fullyParallel: false,
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  globalTeardown: "./tests/e2e/global-teardown.ts",
  use: {
    baseURL,
    acceptDownloads: true,
    trace: "on-first-retry",
    launchOptions: useSystemChrome ? { executablePath: localChromePath } : undefined,
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
  ],
  webServer: [
    {
      command: "cargo run --manifest-path ../backend/Cargo.toml",
      url: `http://127.0.0.1:${backendPort}/api/health`,
      reuseExistingServer: false,
      timeout: 120_000,
      env: {
        PORT: String(backendPort),
        MONGODB_URI: mongodbUri,
        MONGODB_DB: e2eDbName,
        JWT_SECRET: "e2e-test-jwt-secret-key-at-least-32-bytes",
        CORS_ORIGINS: `${baseURL},http://localhost:${frontendPort}`,
        LOGIN_MAX_ATTEMPTS: "5",
        LOGIN_WINDOW_SECS: "60",
        ADMIN_DEFAULT_PASSWORD: adminPassword,
      },
    },
    {
      command: `bun run build && bunx vite preview --port ${frontendPort} --host 127.0.0.1 --strictPort`,
      url: baseURL,
      reuseExistingServer: false,
      timeout: 60_000,
      env: {
        API_PROXY_TARGET: `http://127.0.0.1:${backendPort}`,
      },
    },
  ],
});
