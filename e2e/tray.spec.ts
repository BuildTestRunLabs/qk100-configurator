import AxeBuilder from "@axe-core/playwright";
import { test, type Page } from "@playwright/test";
import { assign, button, calls, closeWindow, closed, expect, finish, hidden, key, keys, open, ready, setSave, tray } from "./app";

const options = { keepClock: false, closeToTray: true, minimiseToTray: false, startWithWindows: false, tray: true };
const start = async (page: Page, changed: Partial<typeof options> = {}, replies: Record<string, unknown> = {}) => {
  await open(page, ready, 0, { get_options: { ...options, ...changed }, ...replies });
  await expect(keys(page)).toHaveCount(99);
};
const box = (page: Page, name: string) => page.getByRole("checkbox", { name });
const sent = (page: Page, name: string) => page.evaluate((n) => (window as any)[n], name);

test("closing goes to the tray and keeps unsaved changes, without asking", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(key(page, "F1, Mute, changed")).toBeVisible();
  expect(await closed(page)).toBe(0);
});

test("closing quits when that is chosen", async ({ page }) => {
  await start(page, { closeToTray: false });
  await closeWindow(page);
  await expect.poll(() => closed(page)).toBe(1);
});

test("closing quits when there is no tray icon", async ({ page }) => {
  await start(page, { tray: false });
  await closeWindow(page);
  await expect.poll(() => closed(page)).toBe(1);
});

test("Exit in the tray quits at once with nothing unsaved", async ({ page }) => {
  await start(page);
  await closeWindow(page);
  await tray(page, "exit");
  await expect.poll(() => closed(page)).toBe(1);
});

test("Exit in the tray shows the window to ask about unsaved changes", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  await tray(page, "exit");
  await expect(page.getByRole("dialog")).toContainText("1 unsaved change");
  await expect.poll(() => hidden(page)).toBe(false);
  expect(await closed(page)).toBe(0);
});

test("a save that fails in the tray brings the window back", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hangThenFail");
  await button(page, "Apply").click();
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  await finish(page);
  await expect(page.getByRole("alert")).toContainText("not saved correctly");
  await expect.poll(() => hidden(page)).toBe(false);
});

test("the tray sets the clock, and shows the window only if that fails", async ({ page }) => {
  await start(page);
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  await tray(page, "clock");
  await expect(page.getByText("Clock set", { exact: true })).toBeVisible();
  expect(await hidden(page)).toBe(true);
});

test("a clock the tray could not set brings the window back", async ({ page }) => {
  await start(page, {}, { set_clock: { error: "The keyboard did not accept the time." } });
  await closeWindow(page);
  await tray(page, "clock");
  await expect(page.getByRole("alert")).toContainText("did not accept the time");
  await expect.poll(() => hidden(page)).toBe(false);
});

test("the choices about the app are shown and saved", async ({ page }) => {
  await start(page, { startWithWindows: true });
  await button(page, "Settings").click();
  await expect(box(page, "Close to the tray")).toBeChecked();
  await expect(box(page, "Minimise to the tray")).not.toBeChecked();
  await expect(box(page, "Start with Windows")).toBeChecked();
  await box(page, "Sync automatically").check();
  await box(page, "Minimise to the tray").check();
  await expect.poll(() => sent(page, "preferences")).toEqual({ keepClock: true, closeToTray: true, minimiseToTray: true });
  await box(page, "Start with Windows").uncheck();
  await expect.poll(() => sent(page, "startWithWindows")).toBe(false);
  expect((await calls(page)).filter((c) => c === "set_clock")).toEqual([]);
});

test("a choice that cannot be saved goes back and says why", async ({ page }) => {
  await start(page, {}, { set_start_with_windows: { error: "Windows did not accept this change." } });
  await button(page, "Settings").click();
  await box(page, "Start with Windows").click();
  await expect(page.getByRole("alert")).toContainText("Windows did not accept this change.");
  await expect(box(page, "Start with Windows")).not.toBeChecked();
});

test("without a tray icon the tray choices are off limits", async ({ page }) => {
  await start(page, { tray: false });
  await button(page, "Settings").click();
  await expect(box(page, "Close to the tray")).toBeDisabled();
  await expect(box(page, "Start with Windows")).toBeEnabled();
});

test("the choices about the app work without a keyboard", async ({ page }) => {
  await open(page, { connection: { state: "disconnected" }, snapshot: null }, 0, { get_options: options });
  await button(page, "Settings").click();
  await expect(box(page, "Start with Windows")).toBeEnabled();
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
});
