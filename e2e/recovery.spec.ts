import AxeBuilder from "@axe-core/playwright";
import { test, type Page } from "@playwright/test";
import { assign, button, calls, closeWindow, closed, expect, finish, fits, fn, key, keys, open, overflow, push, ready, saves, setSave, snapshot } from "./app";

const start = async (page: Page, state: unknown = ready, replies: Record<string, unknown> = {}) => {
  await open(page, state, 0, replies);
  await expect(keys(page)).toHaveCount(99);
};
/** Layers with one key changed. */
const withKey = (layer: number, position: number, code: number) => {
  const layers = structuredClone(snapshot.layers);
  layers[layer][position] = code;
  return layers;
};
const created = new Date(2026, 11, 30, 14, 5, 9).getTime();
const backups = [{ file: "qk100-1.json", created }];
const unfinished = [{ layer: 1, position: 13, code: 0xb9 }];
const offer = "The last save did not finish";

test("Restore default keys fills the draft and sends nothing", async ({ page }) => {
  await start(page, { ...ready, snapshot: { ...snapshot, layers: withKey(0, 2, 0xb5) } });
  await expect(key(page, "F1, Mute")).toBeVisible();
  await button(page, "Restore").click();
  await page.getByRole("button", { name: "Restore default keys" }).click();
  await expect(key(page, "F1, F1, changed")).toBeVisible();
  await expect(page.getByText("1 unsaved change", { exact: true })).toBeVisible();
  expect(await saves(page)).toEqual([]);
});

test("a backup is listed by local date and time and loads into the draft", async ({ page }) => {
  await start(page, ready, { list_backups: backups, load_backup: withKey(0, 2, 0xb5) });
  await button(page, "Restore").click();
  const when = await page.evaluate((t) => new Date(t).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "medium" }), created);
  await button(page, when).click();
  await expect(key(page, "F1, Mute, changed")).toBeVisible();
  expect(await saves(page)).toEqual([]);
});

test("backups wait until the lighting and settings are read", async ({ page }) => {
  await start(page, { ...ready, snapshot: { ...snapshot, lighting: null, settings: null } }, { list_backups: backups, load_backup: withKey(0, 2, 0xb5) });
  await button(page, "Restore").click();
  await expect(page.getByText("Backups of keys, lights and settings")).toBeVisible();
  const backup = page.getByRole("group", { name: "Backups" }).getByRole("button");
  await expect(backup).toBeDisabled();
  await push(page, ready);
  await expect(backup).toBeEnabled();
});

test("restoring what the keyboard already holds says so", async ({ page }) => {
  await start(page);
  await button(page, "Restore").click();
  await expect(page.getByText("No backups yet")).toBeVisible();
  await page.getByRole("button", { name: "Restore default keys" }).click();
  await expect(page.getByText("The keyboard already has all of this.")).toBeVisible();
});

test("a damaged backup shows a message and leaves the draft alone", async ({ page }) => {
  await start(page, ready, { list_backups: backups, load_backup: { error: "This backup cannot be read." } });
  await assign(page, "F1, F1", "mute", "Mute");
  await button(page, "Restore").click();
  await page.getByRole("region", { name: "Restore" }).getByRole("button").last().click();
  await expect(page.getByRole("alert")).toContainText("This backup cannot be read.");
  await expect(page.getByText("1 unsaved change", { exact: true })).toBeVisible();
});

test("an unfinished save is offered on start: use my changes", async ({ page }) => {
  await start(page, ready, { get_unfinished: unfinished });
  await expect(page.getByText(offer)).toBeVisible();
  await button(page, "Use my changes").click();
  await fn(page);
  await expect(key(page, "F12, Vol+ (volume up), changed")).toBeVisible();
  expect(await saves(page)).toEqual([]);
  await button(page, "Apply").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  await expect(page.getByText(offer)).toBeHidden();
  expect(await saves(page)).toEqual([unfinished]);
});

test("an unfinished save is offered on start: the keys from before", async ({ page }) => {
  await start(page, ready, { get_unfinished: unfinished });
  await button(page, "Use my changes").click();
  await button(page, "Use what was there before").click();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  expect(await saves(page)).toEqual([]);
  // Nothing differs on screen, but the keyboard still needs these keys.
  await button(page, "Apply").click();
  await expect(page.getByText(offer)).toBeHidden();
  expect(await saves(page)).toEqual([[]]);
});

test("an unfinished save can be left as it is, but not during a save", async ({ page }) => {
  await start(page, ready, { get_unfinished: unfinished });
  await setSave(page, "hang");
  await button(page, "Apply").click();
  await expect(button(page, "Keep it as it is")).toBeDisabled();
  await finish(page);
  await start(page, ready, { get_unfinished: unfinished });
  await button(page, "Keep it as it is").click();
  await expect(page.getByText(offer)).toBeHidden();
  expect(await calls(page)).toContain("dismiss_unfinished");
});

test("a failed save makes the same offer at once", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "fail");
  await button(page, "Apply").click();
  await expect(page.getByText(offer)).toBeVisible();
  await button(page, "Undo").click();
  await setSave(page, "ok");
  await button(page, "Apply").click();
  await expect(page.getByText(offer)).toBeHidden();
  expect((await saves(page))[1]).toEqual([]);
});

test("changes made by another program do not become unsaved changes", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await button(page, "Apply").click();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await push(page, { connection: { state: "vendorAppRunning" }, snapshot: { ...snapshot, layers: withKey(0, 2, 0xb5) } });
  await push(page, { ...ready, snapshot: { ...snapshot, layers: withKey(0, 2, 0x04) } });
  await expect(key(page, "F1, A")).toBeVisible();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
});

test("removing the media switch warns that layer 2 may be on", async ({ page }) => {
  await start(page);
  await button(page, "Media keys").click();
  await page.getByRole("radio", { name: "Fn + Esc switch" }).check();
  await button(page, "Apply").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  await button(page, "Restore").click();
  await page.getByRole("button", { name: "Restore default keys" }).click();
  await button(page, "Apply").click();
  await expect(page.getByRole("dialog")).toContainText("If layer 2 is on now");
});

test("Esc closes a pop-up that opens while recording", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await button(page, "Record").click();
  await closeWindow(page);
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(key(page, "F1, Mute, changed")).toBeVisible();
});

test("undo works right after choosing a layer", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await page.getByRole("radio", { name: "0 Base" }).focus();
  await page.keyboard.press("Control+z");
  await expect(page.getByText("No unsaved changes")).toBeVisible();
});

test("a failed save is never hidden by closing", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hangThenFail");
  await button(page, "Apply").click();
  await button(page, "Undo").click();
  await closeWindow(page);
  await finish(page);
  await expect(page.getByRole("dialog")).toContainText("Layer 1 was not saved correctly.");
  expect(await closed(page)).toBe(0);
});

test("closing with nothing unsaved closes at once", async ({ page }) => {
  await start(page);
  await closeWindow(page);
  await expect.poll(() => closed(page)).toBe(1);
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("closing with unsaved changes asks once: Cancel or Close without saving", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await closeWindow(page);
  await closeWindow(page);
  const dialog = page.getByRole("dialog");
  await expect(dialog).toHaveCount(1);
  await expect(dialog).toContainText("1 unsaved change");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toBeHidden();
  expect(await closed(page)).toBe(0);
  await closeWindow(page);
  await dialog.getByRole("button", { name: "Close without saving" }).click();
  await expect.poll(() => closed(page)).toBe(1);
  expect(await saves(page)).toEqual([]);
});

test("closing right after Cancel asks again", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await closeWindow(page);
  await expect(page.getByRole("dialog")).toBeVisible();
  // In one go, so the first question's close event arrives after the second question.
  await page.evaluate(() => {
    const w = window as any;
    document.querySelector<HTMLElement>("dialog button")!.click();
    w[`_${w.closeHandler}`]({ event: "tauri://close-requested", id: 2, payload: null });
  });
  await page.waitForTimeout(300);
  await page.getByRole("dialog").getByRole("button", { name: "Close without saving" }).click({ timeout: 2000 });
  await expect.poll(() => closed(page)).toBe(1);
});

test("closing during a save waits for it, then closes", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hang");
  await button(page, "Apply").click();
  await closeWindow(page);
  await expect(page.getByText("Closing once the save is finished")).toBeVisible();
  expect(await closed(page)).toBe(0);
  await finish(page);
  await expect.poll(() => closed(page)).toBe(1);
});

test("closing during a save asks if newer changes would be lost", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hang");
  await button(page, "Apply").click();
  await assign(page, "F2, F2", "mute", "Mute");
  await closeWindow(page);
  await finish(page);
  await expect(page.getByRole("dialog")).toContainText("1 unsaved change");
  expect(await closed(page)).toBe(0);
});

test("closing during a save that fails says why and asks", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hangThenFail");
  await button(page, "Apply").click();
  await closeWindow(page);
  await finish(page);
  await expect(page.getByRole("dialog")).toContainText("Layer 1 was not saved correctly.");
  expect(await closed(page)).toBe(0);
});

test("a save counts as saved even if the keyboard state arrives later", async ({ page }) => {
  await start(page, ready, { apply_keys: null });
  await assign(page, "F1, F1", "mute", "Mute");
  await button(page, "Apply").click();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await expect(key(page, "F1, Mute")).toBeVisible();
  await closeWindow(page);
  await expect.poll(() => closed(page)).toBe(1);
});

test("reload shortcuts and the browser menu cannot drop the draft", async ({ page }) => {
  await start(page);
  const blocked = (type: string, init: object) =>
    page.evaluate(([t, i]) => {
      const e = t === "contextmenu" ? new MouseEvent(t, i as object) : new KeyboardEvent(t as string, i as object);
      return !document.querySelector("main")!.dispatchEvent(e);
    }, [type, { bubbles: true, cancelable: true, ...init }] as const);
  expect(await blocked("keydown", { key: "F5" })).toBe(true);
  expect(await blocked("keydown", { key: "r", ctrlKey: true })).toBe(true);
  expect(await blocked("contextmenu", {})).toBe(true);
  expect(await blocked("keydown", { key: "a" })).toBe(false);
});

for (const scheme of ["light", "dark"] as const) {
  test(`restoring and the offer fit the smallest window and read well in ${scheme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 720 });
    await page.emulateMedia({ colorScheme: scheme });
    const many = Array.from({ length: 60 }, (_, i) => ({ file: `qk100-${i}.json`, created: created - i * 1e7 }));
    await start(page, ready, { get_unfinished: unfinished, list_backups: many, load_backup: { error: "This backup cannot be read." } });
    await button(page, "Restore").click();
    await page.getByRole("group", { name: "Backups" }).getByRole("button").first().click();
    await expect(page.getByRole("alert")).toBeVisible();
    expect(await overflow(page)).toEqual(fits);
    expect((await new AxeBuilder({ page }).analyze()).violations.map((v) => [v.id, ...v.nodes.map((n) => n.html.slice(0, 200))])).toEqual([]);
    await page.screenshot({ path: `test-results/restore-${scheme}.png` });
  });
}
