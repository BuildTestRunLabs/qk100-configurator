import AxeBuilder from "@axe-core/playwright";
import { test, type Page } from "@playwright/test";
import { button, calls, expect, fits, key, keys, open, overflow, ready } from "./app";

const start = async (page: Page) => {
  await open(page, ready);
  await expect(keys(page)).toHaveCount(99);
};
const blur = (page: Page) => page.evaluate(() => window.dispatchEvent(new Event("blur")));

for (const [press, choice] of [["a", "A"], ["Tab", "Tab"], ["Escape", "Esc"], ["Space", "Space"], ["Enter", "Enter"], ["Control", "Left Ctrl"]]) {
  test(`Record assigns ${press}`, async ({ page }) => {
    await start(page);
    await key(page, "F1, F1").click();
    await button(page, "Record").click();
    await page.keyboard.press(press);
    await expect(key(page, `F1, ${choice}, changed`)).toBeVisible();
    await expect(button(page, "Record")).toHaveAttribute("aria-pressed", "false");
  });
}

test("Record stops when clicked again or when the window loses focus", async ({ page }) => {
  await start(page);
  await key(page, "F1, F1").click();
  const record = page.getByRole("button", { name: /^(Record|Press a key)/ });
  for (const stop of [() => record.click(), () => blur(page)]) {
    await record.click();
    await expect(record).toHaveAttribute("aria-pressed", "true");
    await stop();
    await expect(record).toHaveAttribute("aria-pressed", "false");
    await page.keyboard.press("a");
  }
  await expect(page.getByText("No unsaved changes")).toBeVisible();
});

test("Record says so when a key cannot be recorded", async ({ page }) => {
  await start(page);
  await key(page, "F1, F1").click();
  await button(page, "Record").click();
  await page.evaluate(() => window.dispatchEvent(new KeyboardEvent("keydown", { code: "BrowserHome", cancelable: true })));
  await expect(page.getByText("That key cannot be recorded. Choose it from the list.")).toBeVisible();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
});

test("key test lights each key while held and keeps a mark after", async ({ page }) => {
  await start(page);
  await button(page, "Key test").click();
  await page.keyboard.down("q");
  await expect(key(page, "Q, Q, pressed")).toBeVisible();
  await page.keyboard.up("q");
  await expect(key(page, "Q, Q, tested")).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(key(page, "Tab, Tab, tested")).toBeVisible();
  await expect(page.getByText("2 of 98 keys tested")).toBeVisible();
});

test("key test names media keys and unknown keys", async ({ page }) => {
  await start(page);
  await button(page, "Key test").click();
  const send = (code: string) => page.evaluate((c) => window.dispatchEvent(new KeyboardEvent("keydown", { code: c })), code);
  await send("AudioVolumeUp");
  await expect(page.getByText("Vol+ (volume up)")).toBeVisible();
  await send("BrowserHome");
  await expect(page.getByText("BrowserHome")).toBeVisible();
});

test("key test sends nothing and changes nothing", async ({ page }) => {
  await start(page);
  const before = await calls(page);
  await button(page, "Key test").click();
  for (const k of ["a", "Delete", "Control+z", "F5", "Enter"]) await page.keyboard.press(k);
  await button(page, "Stop test").click();
  await expect(keys(page)).toHaveCount(99);
  await expect(key(page, "A, A")).toBeVisible();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  expect(await calls(page)).toEqual(before);
});

test("holding Esc ends the key test, a short press does not", async ({ page }) => {
  await start(page);
  await button(page, "Key test").click();
  await page.keyboard.press("Escape");
  await expect(key(page, "Esc, Esc, tested")).toBeVisible();
  await page.waitForTimeout(1700);
  await expect(button(page, "Stop test")).toBeVisible();
  await page.keyboard.down("Escape");
  await expect(button(page, "Stop test")).toBeHidden({ timeout: 3000 });
});

test("no key stays lit after the window loses focus", async ({ page }) => {
  await start(page);
  await button(page, "Key test").click();
  await page.keyboard.down("Alt");
  await expect(key(page, "Left Alt, Left Alt, pressed")).toBeVisible();
  await blur(page);
  await expect(key(page, "Left Alt, Left Alt, tested")).toBeVisible();
});

for (const scheme of ["light", "dark"] as const) {
  test(`the key test fits and reads well in ${scheme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 720 });
    await page.emulateMedia({ colorScheme: scheme });
    await start(page);
    await button(page, "Key test").click();
    await page.keyboard.press("q");
    await page.keyboard.down("w");
    expect(await overflow(page)).toEqual(fits);
    expect((await new AxeBuilder({ page }).analyze()).violations.map((v) => [v.id, ...v.nodes.map((n) => n.html.slice(0, 200))])).toEqual([]);
  });
}
