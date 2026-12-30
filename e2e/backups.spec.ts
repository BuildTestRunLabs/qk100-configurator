import AxeBuilder from "@axe-core/playwright";
import { test, type Page } from "@playwright/test";
import { assign, button, calls, expect, fits, keys, open, overflow, ready, setSave } from "./app";

const options = { keepClock: false, closeToTray: true, minimiseToTray: false, keepBackups: null, startWithWindows: false, tray: true };
const backups = Array.from({ length: 31 }, (_, i) => ({ file: `qk100-${i}-0.json`, created: 1e12 + i, bytes: 8192 }));
const start = async (page: Page, changed: object = {}, replies: Record<string, unknown> = {}) => {
  await open(page, ready, 0, { get_options: { ...options, ...changed }, list_backups: backups, ...replies });
  await expect(keys(page)).toHaveCount(99);
  await button(page, "Settings").click();
  await expect(page.getByText("31 backups, 248 KB")).toBeVisible();
};
const all = (page: Page) => page.getByRole("radio", { name: "Keep all" });
const some = (page: Page) => page.getByRole("radio", { name: "Keep the newest" });
const number = (page: Page) => page.getByRole("textbox", { name: "Backups to keep" });
const kept = (page: Page) => page.evaluate(() => (window as any).preferences?.keepBackups);

test("the settings are in four boxes, each with its own tip", async ({ page }) => {
  await start(page);
  await expect(page.locator("main .rows")).toContainText([
    /Time format.*Date.*Clock.*Sync automatically.*without Apply/s,
    /Sleep after.*not on the cable/s,
    /Backups.*before each Apply/s,
    /This app.*In the tray/s,
  ]);
  await expect(page.locator("main .rows .hint")).toHaveCount(4);
  await expect(page.locator("main .hint")).toHaveCount(4);
});

test("all backups are kept unless a number is chosen", async ({ page }) => {
  await start(page);
  await expect(all(page)).toBeChecked();
  await expect(number(page)).toBeDisabled();
  await some(page).check();
  await expect.poll(() => kept(page)).toBe(100);
  await number(page).fill("999");
  await number(page).press("Enter");
  await expect.poll(() => kept(page)).toBe(999);
  await expect(page.getByRole("dialog")).toBeHidden();
  await all(page).check();
  await expect.poll(() => kept(page)).toBe(null);
});

test("a number that deletes backups asks first", async ({ page }) => {
  await start(page, { keepBackups: 50 });
  await number(page).fill("12");
  await number(page).press("Enter");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("The 19 oldest of 31 backups will be deleted now");
  expect(await kept(page)).toBeUndefined();
  await page.keyboard.press("Escape");
  await expect(number(page)).toHaveValue("50");
  expect(await kept(page)).toBeUndefined();
  await number(page).fill("12");
  await number(page).press("Enter");
  await dialog.getByRole("button", { name: "Delete 19 backups" }).click();
  await expect.poll(() => kept(page)).toBe(12);
  await expect(number(page)).toHaveValue("12");
});

test("Cancel goes back to keeping all", async ({ page }) => {
  const many = Array.from({ length: 101 }, (_, i) => ({ file: `qk100-${i}-0.json`, created: i, bytes: 8192 }));
  await open(page, ready, 0, { get_options: options, list_backups: many });
  await button(page, "Settings").click();
  await some(page).click();
  await expect(page.getByRole("dialog")).toContainText("The oldest of 101 backups will be deleted now");
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await expect(all(page)).toBeChecked();
  expect(await kept(page)).toBeUndefined();
});

for (const typed of ["0", "", "abc"])
  test(`"${typed}" is not a number of backups`, async ({ page }) => {
    await start(page, { keepBackups: 50 });
    await number(page).fill(typed);
    await number(page).press("Tab");
    await expect(number(page)).toHaveValue("50");
    expect(await kept(page)).toBeUndefined();
  });

test("the number has at most three digits", async ({ page }) => {
  await start(page, { keepBackups: 50 });
  await number(page).fill("");
  await number(page).pressSequentially("1234");
  await expect(number(page)).toHaveValue("123");
});

test("the folder opens, or says why not", async ({ page }) => {
  await start(page, {}, { open_backups: { error: "The backup folder could not be opened." } });
  await button(page, "Open backup folder").click();
  await expect(page.getByRole("alert")).toContainText("could not be opened");
  expect(await calls(page)).toContain("open_backups");
});

test("the limit cannot be changed after a save that did not finish", async ({ page }) => {
  await open(page, ready, 0, { get_options: options, list_backups: backups });
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "fail");
  await button(page, "Apply").click();
  await expect(page.getByRole("alert")).toBeVisible();
  await button(page, "Settings").click();
  await expect(some(page)).toBeDisabled();
  await expect(button(page, "Open backup folder")).toBeEnabled();
});

for (const colorScheme of ["light", "dark"] as const)
  test.describe(() => {
    test.use({ colorScheme, viewport: { width: 1100, height: 720 } });
    test(`the settings page with backups fits and reads well in ${colorScheme}`, async ({ page }) => {
      await start(page, { keepBackups: 50 });
      expect(await overflow(page)).toEqual(fits);
      expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    });
  });
