// The sample page in a browser. Build the package first with
// `scripts/build_npm.sh web` (PKG_WEB names another directory).
import { expect, test } from "@playwright/test";
import { readFile } from "node:fs/promises";
import { extname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");
const pkg = resolve(process.env.PKG_WEB ?? join(root, "pkg"));
const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".wasm": "application/wasm",
};

test.beforeEach(async ({ page }) => {
  const problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.problems = problems;
  await page.route("http://sample.test/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    const file = path.startsWith("/pkg/") ? join(pkg, path.slice(5)) : join(root, path);
    try {
      await route.fulfill({ body: await readFile(file), contentType: TYPES[extname(file)] });
    } catch {
      await route.fulfill({ status: 404 });
    }
  });
  await page.goto("http://sample.test/wasm/examples/index.html");
  await expect(page.locator("#start")).toBeEnabled();
});

test.afterEach(({ page }) => {
  expect(page.problems).toEqual([]);
});

/** The records of the log on the page: [time, type, ...fields]. */
const records = async (page) =>
  (await page.locator("#log").textContent())
    .split("\n")
    .filter((line) => line !== "" && !line.startsWith("#"))
    .map((line) => line.split("\t"));

const types = async (page) => (await records(page)).map((r) => r[1]);

test("responses start a reinforcer, and the session ends by itself", async ({ page }) => {
  await page.fill("#schedule", "FR 2");
  await page.fill("#reinforcers", "2");
  await page.fill("#duration", "0.3");
  await page.click("#start");
  await expect(page.locator("#state")).toHaveText("RUNNING");
  const respond = page.getByRole("button", { name: "Respond" });

  await respond.click();
  await expect(page.locator("#reinforcer")).not.toHaveClass("on");
  await respond.click();
  await expect(page.locator("#reinforcer")).toHaveClass("on");
  await expect(page.locator("#count")).toHaveText("1");
  await expect(page.locator("#state")).toHaveText("RUNNING");
  await expect(page.locator("#reinforcer")).not.toHaveClass("on");

  await respond.click();
  await respond.click();
  await expect(page.locator("#state")).toHaveText("FINISHED");
  await expect(respond).toBeDisabled();
  expect(await types(page)).toEqual([
    "state_change",
    "response",
    "response",
    "reinforcer_start",
    "state_change",
    "reinforcer_end",
    "state_change",
    "response",
    "response",
    "reinforcer_start",
    "state_change",
    "reinforcer_end",
    "state_change",
    "state_change",
  ]);
  const all = await records(page);
  // The reinforcer starts at the response and lasts as long as the page says.
  expect(all[3][0]).toBe(all[2][0]);
  const seconds = Number(all[5][0]) - Number(all[3][0]);
  expect(seconds).toBeGreaterThanOrEqual(0.29);
  expect(seconds).toBeLessThan(1.5);
  await expect(page.locator("#log")).toContainText('clock_type = "performance.now"');

  const [download] = await Promise.all([page.waitForEvent("download"), page.click("#save")]);
  const saved = await readFile(await download.path(), "utf8");
  expect(saved).toBe(await page.locator("#log").textContent());
});

test("a time schedule delivers without a response", async ({ page }) => {
  await page.fill("#schedule", "FT 0.4-s");
  await page.fill("#reinforcers", "1");
  await page.fill("#duration", "0.1");
  await page.click("#start");
  await expect(page.locator("#state")).toHaveText("FINISHED");
  expect(await types(page)).not.toContain("response");
  expect(await types(page)).toContain("reinforcer_start");
});

test("a concurrent schedule has a button for each operandum", async ({ page }) => {
  await page.fill("#schedule", "Conc(FR 1, EXT, COD=0-s)");
  await page.fill("#reinforcers", "1");
  await page.fill("#duration", "0.1");
  await page.click("#start");
  await page.getByRole("button", { name: "Respond 1" }).click();
  await expect(page.locator("#count")).toHaveText("0");
  await page.getByRole("button", { name: "Respond 0" }).click();
  await expect(page.locator("#state")).toHaveText("FINISHED");
});

test("a wrong schedule is reported and the page still works", async ({ page }) => {
  await page.fill("#schedule", "FR(");
  await page.click("#start");
  await expect(page.locator("#error")).not.toBeEmpty();
  await expect(page.locator("#state")).toHaveText("IDLE");

  await page.fill("#schedule", "FR 1");
  await page.fill("#reinforcers", "1");
  await page.click("#start");
  await expect(page.locator("#error")).toBeEmpty();
  await expect(page.locator("#state")).toHaveText("RUNNING");
});

test("Stop leaves the log of what happened", async ({ page }) => {
  await page.click("#start");
  await page.getByRole("button", { name: "Respond" }).click();
  await page.click("#stop");
  await expect(page.locator("#save")).toBeVisible();
  expect(await types(page)).toEqual(["state_change", "response"]);
  await expect(page.getByRole("button", { name: "Respond" })).toBeDisabled();
});

test("Stop during a reinforcer, and a new start", async ({ page }) => {
  await page.fill("#schedule", "FR 1");
  await page.fill("#duration", "0.25");
  await page.click("#start");
  await page.getByRole("button", { name: "Respond" }).click();
  await expect(page.locator("#reinforcer")).toHaveClass("on");
  await page.click("#stop");
  await expect(page.locator("#state")).toHaveText("STOPPED");
  await expect(page.locator("#reinforcer")).not.toHaveClass("on");
  await page.waitForTimeout(400);
  expect((await types(page)).at(-1)).toBe("state_change");

  await page.click("#start");
  await page.getByRole("button", { name: "Respond" }).click();
  await expect(page.locator("#count")).toHaveText("1");
  await expect(page.locator("#state")).toHaveText("RUNNING");
  expect(await types(page)).toContain("reinforcer_end");
});

test("a duration that cannot be timed does not start a session", async ({ page }) => {
  for (const duration of ["", "-5", "3000000"]) {
    await page.fill("#duration", duration);
    await page.click("#start");
    await expect(page.locator("#state")).toHaveText("IDLE");
  }
});
