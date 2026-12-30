import AxeBuilder from "@axe-core/playwright";
import { test, type Page } from "@playwright/test";
import { assign, button, calls, closeWindow, closed, expect, finish, gone, hidden, key, keys, open, ready, setSave, tray } from "./app";

const options = { keepClock: false, closeToTray: true, minimiseToTray: false, keepBackups: null, startWithWindows: false, tray: true };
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
  expect([await closed(page), await gone(page)]).toEqual([0, false]);
});

test("closing with nothing unsaved lets go of the window, to free its memory", async ({ page }) => {
  await start(page);
  await closeWindow(page);
  await expect.poll(() => gone(page)).toBe(true);
  expect(await closed(page)).toBe(0);
});

test("minimising to the tray does the same as closing to it", async ({ page }) => {
  await start(page, { closeToTray: false });
  await assign(page, "F1, F1", "mute", "Mute");
  await tray(page, "minimise");
  await expect.poll(() => hidden(page)).toBe(true);
  expect(await gone(page)).toBe(false);
  await button(page, "Undo").click();
  await tray(page, "minimise");
  await expect.poll(() => gone(page)).toBe(true);
});

test("a save that ends well in the tray lets go of the window", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hang");
  await button(page, "Apply").click();
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  expect(await gone(page)).toBe(false);
  await finish(page);
  await expect.poll(() => gone(page)).toBe(true);
});

test("a window made for a problem in the tray says what it is", async ({ page }) => {
  await start(page, {}, { take_notice: "The keyboard is not ready." });
  await expect(page.getByRole("alert")).toContainText("The keyboard is not ready.");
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
  await assign(page, "F1, F1", "mute", "Mute");
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  await tray(page, "clock");
  await expect(page.getByText("Clock set", { exact: true })).toBeVisible();
  expect(await hidden(page)).toBe(true);
});

test("a clock the tray could not set brings the window back", async ({ page }) => {
  await start(page, {}, { set_clock: { error: "The keyboard did not accept the time." } });
  await assign(page, "F1, F1", "mute", "Mute");
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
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
  await expect.poll(() => sent(page, "preferences")).toEqual({ keepClock: true, closeToTray: true, minimiseToTray: true, keepBackups: null });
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

const minimized = (page: Page): Promise<boolean> => page.evaluate(() => (window as any).minimized);

test("Exit brings a minimised window back to ask", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await page.evaluate(() => ((window as any).minimized = true));
  await tray(page, "exit");
  await expect(page.getByRole("dialog")).toContainText("1 unsaved change");
  await expect.poll(() => minimized(page)).toBe(false);
});

test("the page tells the app that it hears the tray, and that it heard Exit", async ({ page }) => {
  await start(page);
  const alive = async () => (await calls(page)).filter((c) => c === "page_alive").length;
  await expect.poll(alive).toBe(1);
  await assign(page, "F1, F1", "mute", "Mute");
  await tray(page, "exit");
  await expect.poll(alive).toBe(2);
});

test("unsaved changes survive a shutdown, until they are saved or given up", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  await page.reload();
  await expect(key(page, "F1, Mute, changed")).toBeVisible();
  await tray(page, "exit");
  await page.getByRole("dialog").getByRole("button", { name: "Close without saving" }).click();
  await expect.poll(() => closed(page)).toBe(1);
  await page.reload();
  await expect(key(page, "F1, F1")).toBeVisible();
});

test("closing while the clock is being set waits for the result", async ({ page }) => {
  await start(page);
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = (command: string, args: unknown) =>
      command === "set_clock" ? new Promise((_, fail) => (w.failClock = () => fail("It was unplugged."))) : invoke(command, args);
  });
  await button(page, "Settings").click();
  await button(page, "Set to this PC's time").click();
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  expect(await gone(page)).toBe(false);
  await page.evaluate(() => (window as any).failClock());
  await expect(page.getByRole("alert")).toContainText("It was unplugged.");
  await expect.poll(() => hidden(page)).toBe(false);
});

test("Exit during a save is not forgotten when the window is closed too", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hang");
  await button(page, "Apply").click();
  await assign(page, "F2, F2", "mute", "Mute");
  await tray(page, "exit");
  await closeWindow(page);
  await expect.poll(() => hidden(page)).toBe(true);
  await finish(page);
  await expect(page.getByRole("dialog")).toContainText("1 unsaved change");
  await expect.poll(() => hidden(page)).toBe(false);
});

test("closing before the choices are known still goes to the tray", async ({ page }) => {
  await page.addInitScript(() => ((window as any).slowOptions = true));
  await start(page);
  await closeWindow(page);
  await expect.poll(() => gone(page)).toBe(true);
  expect(await closed(page)).toBe(0);
});
