import { readFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

const data = (name: string) => JSON.parse(readFileSync(`src-tauri/data/${name}.json`, "utf8"));
const factory = {
  revision: 0x0127,
  writable: true,
  layers: data("factory-keymap").layers,
  programmed: [false, false, false, false],
  lighting: [],
  settings: [],
  macros: [],
};
const ready = { connection: { state: "ready" }, snapshot: factory };

/** Opens the app against a stand-in for the Rust side. */
async function open(page: Page, state: unknown, delay = 0) {
  await page.addInitScript(
    ([state, keys, delay]) => {
      const w = window as any;
      const calls: string[] = (w.calls = []);
      let handler = 0;
      let next = 1;
      w.__TAURI_INTERNALS__ = {
        transformCallback(callback: unknown) {
          w[`_${next}`] = callback;
          return next++;
        },
        async invoke(command: string, args: any) {
          calls.push(command);
          if (command === "get_state") {
            await new Promise((done) => setTimeout(done, delay as number));
            return state;
          }
          if (command === "get_layout") return keys;
          if (command === "plugin:event|listen") handler = args.handler;
        },
      };
      w.push = (payload: unknown) => w[`_${handler}`]({ event: "state", id: 1, payload });
    },
    [state, data("layout").keys, delay],
  );
  await page.goto("/");
}
const push = (page: Page, state: unknown) => page.evaluate((s) => (window as any).push(s), state);
const keys = (page: Page) => page.getByRole("group", { name: "Keys" }).getByRole("button");

test("shows 99 keys and switches layer", async ({ page }) => {
  await open(page, ready);
  await expect(keys(page)).toHaveCount(99);
  await expect(page.getByRole("button", { name: "Q, Q", exact: true })).toBeVisible();
  await page.getByRole("radio", { name: "1 Fn" }).check();
  await expect(page.getByRole("button", { name: "Q, BT1", exact: true })).toBeVisible();
  await expect(page.getByText("Connected, firmware 1.27")).toBeVisible();
});

test("a change during start-up is not overwritten by the older state", async ({ page }) => {
  await open(page, { connection: { state: "reading" }, snapshot: null }, 500);
  await page.waitForFunction(() => (window as any).calls.includes("get_state"));
  await push(page, ready);
  await expect(page.getByText("Connected, firmware 1.27")).toBeVisible();
  await page.waitForTimeout(700);
  await expect(page.getByText("Connected, firmware 1.27")).toBeVisible();
});

test("key text grows with the window", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await open(page, ready);
  const size = (name: string) =>
    page.getByRole("button", { name, exact: true }).locator("span").evaluate((e) => parseFloat(getComputedStyle(e).fontSize));
  const letter = await size("Q, Q");
  expect(letter).toBeGreaterThan(20);
  expect(letter).toBeGreaterThan(await size("Space, Space"));
});

test("disconnected keeps the map, marked old, and recovers", async ({ page }) => {
  await open(page, ready);
  await expect(keys(page)).toHaveCount(99);
  await push(page, { connection: { state: "disconnected" }, snapshot: factory });
  await expect(page.getByText("Disconnected")).toBeVisible();
  await expect(page.getByText("Showing the last read")).toBeVisible();
  await expect(keys(page)).toHaveCount(99);
  await push(page, ready);
  await expect(page.getByText("Showing the last read")).toBeHidden();
});

test("says what to do when there is no keyboard yet", async ({ page }) => {
  await open(page, { connection: { state: "disconnected" }, snapshot: null });
  await expect(page.getByText("Plug in the QK100 with its USB cable")).toBeVisible();
});

test("asks to close QK Config", async ({ page }) => {
  await open(page, { connection: { state: "vendorAppRunning" }, snapshot: null });
  await expect(page.getByText("Close QK Config to continue")).toBeVisible();
});

test("a failed read shows the reason and can be retried", async ({ page }) => {
  await open(page, { connection: { state: "failed", message: "It broke." }, snapshot: null });
  await expect(page.getByText("It broke.")).toBeVisible();
  await page.getByRole("button", { name: "Read again" }).click();
  expect(await page.evaluate(() => (window as any).calls)).toContain("refresh");
});

test("other firmware is marked view only", async ({ page }) => {
  await open(page, { ...ready, snapshot: { ...factory, revision: 0x0126, writable: false } });
  await expect(page.getByText("View only: this app supports firmware 1.27")).toBeVisible();
});

test("works by keyboard alone", async ({ page }) => {
  await open(page, ready);
  await expect(keys(page)).toHaveCount(99);
  const esc = page.getByRole("button", { name: "Esc, Esc", exact: true });
  for (let i = 0; i < 12 && !(await esc.evaluate((e) => e === document.activeElement)); i++) await page.keyboard.press("Tab");
  await expect(esc).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "F1, F1", exact: true })).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(page.locator(":focus")).toHaveAccessibleName(/^(W|E|Q), /);
});

for (const scheme of ["light", "dark"] as const) {
  test(`fits and reads well in ${scheme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 720 });
    await page.emulateMedia({ colorScheme: scheme });
    await open(page, ready);
    await page.getByRole("radio", { name: "1 Fn" }).check();
    await expect(keys(page)).toHaveCount(99);
    const overflow = await page.evaluate(() => {
      const e = document.documentElement;
      const clipped = [...document.querySelectorAll("[data-key]")].filter((k) => k.scrollWidth > k.clientWidth || k.scrollHeight > k.clientHeight);
      return { x: e.scrollWidth - e.clientWidth, y: e.scrollHeight - e.clientHeight, clipped: clipped.map((k) => k.textContent) };
    });
    expect(overflow).toEqual({ x: 0, y: 0, clipped: [] });
    expect((await new AxeBuilder({ page }).analyze()).violations.map((v) => [v.id, ...v.nodes.map((n) => n.html.slice(0, 260))])).toEqual([]);
  });
}
