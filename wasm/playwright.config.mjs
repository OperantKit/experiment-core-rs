import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "tests",
  testMatch: "*.spec.mjs",
  reporter: "list",
  use: { ...devices["Desktop Chrome"] },
});
