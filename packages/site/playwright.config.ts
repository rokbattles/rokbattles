import { defineConfig } from "@playwright/test";

const site = new URL("http://127.0.0.1:3100");

export default defineConfig({
  testDir: "./tests/e2e",
  forbidOnly: !!process.env.CI,
  workers: 1,
  use: {
    baseURL: site.origin,
    browserName: "chromium",
    serviceWorkers: "block",
    trace: "retain-on-failure",
  },
  webServer: {
    command: "node tests/e2e/server.mjs",
    env: {
      HOSTNAME: site.hostname,
      PORT: site.port,
      API_URL: "http://127.0.0.1:1",
      DNS_PROBE_SECRET: "",
      NEXT_PUBLIC_TURNSTILE_SITE_KEY: "",
    },
    url: `${site.origin}/docs`,
    reuseExistingServer: false,
  },
});
