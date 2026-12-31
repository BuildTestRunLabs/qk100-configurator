import AxeBuilder from "@axe-core/playwright";
import { test } from "@playwright/test";
import { calls, expect, fits, keys, open, overflow, push, ready, snapshot } from "./app";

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
  await push(page, { connection: { state: "disconnected" }, snapshot });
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

test("says when the keyboard is on Bluetooth, with its battery level", async ({ page }) => {
  const bluetooth = (battery: number | null) => ({ connection: { state: "bluetooth", battery }, snapshot: null });
  await open(page, bluetooth(80));
  await expect(page.getByText("The QK100 is connected over Bluetooth. To change it, plug in its USB cable and set the keyboard to wired mode.")).toBeVisible();
  await expect(page.getByText("Keyboard connected over Bluetooth", { exact: true })).toBeVisible();
  const battery = page.getByRole("navigation").getByText("Battery 80%");
  await expect(battery).toBeVisible();
  // The icon is as full as the battery.
  const width = (selector: string) => page.locator(selector).evaluate((e) => e.getBoundingClientRect().width);
  expect((await width(".battery .level")) / (await width(".battery .room"))).toBeCloseTo(0.8, 1);
  await push(page, bluetooth(null));
  await expect(page.getByText(/^Battery/)).toHaveCount(0);
  await expect(page.getByText("Keyboard connected over Bluetooth", { exact: true })).toBeVisible();
  await push(page, ready);
  await expect(page.getByText(/^Battery/)).toHaveCount(0);
});

test("on Bluetooth the last read stays, and nothing can be sent", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 720 });
  await open(page, ready);
  await page.getByRole("button", { name: "Q, Q", exact: true }).click();
  await page.getByRole("button", { name: "Esc", exact: true }).click();
  const height = async () => (await page.locator("footer").boundingBox())!.height;
  const onCable = await height();
  await push(page, { connection: { state: "bluetooth", battery: 100 }, snapshot });
  await expect(page.getByText("Needs wired mode")).toBeVisible();
  await expect(keys(page)).toHaveCount(99);
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
  expect(await overflow(page)).toEqual(fits);
  expect(await height()).toBe(onCable);
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByText("View only until wired")).toBeVisible();
  expect(await height()).toBe(onCable);
  expect((await new AxeBuilder({ page }).analyze()).violations.map((v) => v.id)).toEqual([]);
});

test("asks to close QK Config", async ({ page }) => {
  await open(page, { connection: { state: "vendorAppRunning" }, snapshot: null });
  await expect(page.getByText("Close QK Config to continue")).toBeVisible();
});

test("a failed read shows the reason and can be retried", async ({ page }) => {
  await open(page, { connection: { state: "failed", message: "It broke." }, snapshot: null });
  await expect(page.getByText("It broke.")).toBeVisible();
  await page.getByRole("button", { name: "Read again" }).click();
  expect(await calls(page)).toContain("refresh");
});

test("other firmware is marked view only", async ({ page }) => {
  await open(page, { ...ready, snapshot: { ...snapshot, revision: 0x0126, writable: false } });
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
    expect(await overflow(page)).toEqual(fits);
    expect((await new AxeBuilder({ page }).analyze()).violations.map((v) => [v.id, ...v.nodes.map((n) => n.html.slice(0, 260))])).toEqual([]);
  });
}
