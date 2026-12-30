import AxeBuilder from "@axe-core/playwright";
import { test } from "@playwright/test";
import { assign, button, calls, expect, finish, fits, fn, key, keys, open, overflow, push, ready, saves, setSave, snapshot } from "./app";

const volumeDown = "Vol- (volume down)";
const start = async (page: any, state: unknown = ready) => {
  await open(page, state);
  await expect(keys(page)).toHaveCount(99);
};

test("pick a key, search for a function, and see it marked", async ({ page }) => {
  await start(page);
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await fn(page);
  await assign(page, "F11, F11", "volume", volumeDown);
  await expect(key(page, `F11, ${volumeDown}, changed`)).toBeVisible();
  await expect(page.getByText("1 unsaved change", { exact: true })).toBeVisible();
  expect(await saves(page)).toEqual([]);
});

test("the picked key and function stay readable under the mouse", async ({ page }) => {
  await start(page);
  await assign(page, "F12, F12", "vol+", "Vol+ (volume up)");
  const back = (b: Element) => getComputedStyle(b).backgroundColor;
  for (const picked of [button(page, "Vol+ (volume up)"), key(page, "F12, Vol+ (volume up), changed")]) {
    await page.mouse.move(0, 0);
    const normal = await picked.evaluate(back);
    await picked.hover();
    expect(await picked.evaluate(back)).toBe(normal);
  }
});

test("apply sends only the changes and clears them", async ({ page }) => {
  await start(page);
  await fn(page);
  await assign(page, "F11, F11", "volume", volumeDown);
  await assign(page, "F12, F12", "vol+", "Vol+ (volume up)");
  await button(page, "Apply").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await expect(key(page, `F11, ${volumeDown}`)).toBeVisible();
  expect(await saves(page)).toEqual([[{ layer: 1, position: 12, code: 0xba }, { layer: 1, position: 13, code: 0xb9 }]]);
});

test("the saved message goes away by itself, a failure stays", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await button(page, "Apply").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  await expect(button(page, "Dismiss")).toBeHidden();
  await expect(page.getByText("Saved to the keyboard")).toHaveCount(0, { timeout: 6000 });
  await assign(page, "F2, F2", "mute", "Mute");
  await setSave(page, "fail");
  await button(page, "Apply").click();
  await page.waitForTimeout(5000);
  await expect(page.getByRole("alert")).toContainText("Layer 1 was not saved correctly.");
  await button(page, "Dismiss").click();
  await expect(page.getByRole("alert")).toBeHidden();
});

test("a failed apply keeps the edits and shows the reason", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "fail");
  await button(page, "Apply").click();
  await expect(page.getByRole("alert")).toContainText("Layer 1 was not saved correctly.");
  await expect(page.getByText("1 unsaved change", { exact: true })).toBeVisible();
  await setSave(page, "ok");
  await button(page, "Apply").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  await expect(page.getByRole("alert")).toBeHidden();
});

test("a half-saved apply keeps only what is left", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await fn(page);
  await assign(page, "F2, F2", "mute", "Mute");
  await setSave(page, "half");
  await button(page, "Apply").click();
  await expect(page.getByRole("alert")).toContainText("unplugged");
  await expect(page.getByText("1 unsaved change", { exact: true })).toBeVisible();
  await expect(key(page, "F2, Mute, changed")).toBeVisible();
});

test("pressing Apply twice sends once, and edits during a save survive", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hang");
  await button(page, "Apply").dblclick();
  await expect(button(page, "Apply")).toBeDisabled();
  await push(page, { connection: { state: "applying", done: 0, total: 1 }, snapshot });
  await expect(page.getByText("Saving 1 of 1")).toBeVisible();
  await assign(page, "F2, F2", "mute", "Mute");
  await finish(page);
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  await expect(page.getByText("1 unsaved change", { exact: true })).toBeVisible();
  await expect(key(page, "F2, Mute, changed")).toBeVisible();
  expect(await saves(page)).toHaveLength(1);
});

for (const [name, state, reason] of [
  ["disconnected", { connection: { state: "disconnected" }, snapshot }, "Plug in the keyboard to apply"],
  ["QK Config is running", { connection: { state: "vendorAppRunning" }, snapshot }, "Close QK Config to apply"],
  ["still reading", { connection: { state: "reading" }, snapshot }, "Wait for the keyboard to be read"],
  ["the read failed", { connection: { state: "failed", message: "It broke." }, snapshot }, "Read the keyboard again first"],
  ["view only", { ...ready, snapshot: { ...snapshot, revision: 0x0126, writable: false } }, "This firmware is view only"],
] as const) {
  test(`Apply explains why it is off: ${name}`, async ({ page }) => {
    await start(page, state);
    await assign(page, "F1, F1", "mute", "Mute");
    await expect(button(page, "Apply")).toBeDisabled();
    await expect(page.getByText(reason)).toBeVisible();
  });
}

test("the draft survives a disconnect", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await push(page, { connection: { state: "disconnected" }, snapshot });
  await assign(page, "F2, F2", "mute", "Mute");
  await push(page, ready);
  await expect(page.getByText("2 unsaved changes")).toBeVisible();
  await expect(button(page, "Apply")).toBeEnabled();
});

test("undo, redo and discard, by button and by shortcut", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await button(page, "Undo").click();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await button(page, "Redo").click();
  await expect(key(page, "F1, Mute, changed")).toBeVisible();
  await button(page, "Discard").click();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await key(page, "F1, F1").focus();
  await page.keyboard.press("Control+z");
  await expect(key(page, "F1, Mute, changed")).toBeVisible();
  await page.keyboard.press("Control+y");
  await expect(page.getByText("No unsaved changes")).toBeVisible();
});

test("a key can be reset by button, right-click or Delete", async ({ page }) => {
  await start(page);
  for (const reset of [
    () => button(page, "Reset key").click(),
    () => key(page, "F1, Mute, changed").click({ button: "right" }),
    () => key(page, "F1, Mute, changed").press("Delete"),
  ]) {
    await assign(page, "F1, F1", "mute", "Mute");
    await reset();
    await expect(key(page, "F1, F1")).toBeVisible();
  }
});

test("risky functions ask first, and Esc cancels", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "reset", "Reset");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("factory settings");
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await assign(page, "F1, F1", "reset", "Reset");
  await dialog.getByRole("button", { name: "Use it" }).click();
  await expect(key(page, "F1, Reset, changed")).toBeVisible();
});

test("warnings are shown before Apply, and Cancel sends nothing", async ({ page }) => {
  await start(page);
  await assign(page, "Q, Q", "mute", "Mute");
  await button(page, "Apply").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("No key types Q.");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(await saves(page)).toEqual([]);
  await button(page, "Apply").click();
  await dialog.getByRole("button", { name: "Apply anyway" }).click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
});

test("Same as below is offered on layers 1 to 3 only", async ({ page }) => {
  await start(page);
  await key(page, "F1, F1").click();
  await expect(button(page, "Same as below")).toBeHidden();
  await fn(page);
  await button(page, "Same as below").click();
  await expect(key(page, "F1, Same as below, changed")).toBeVisible();
});

test("the media options show what is in use and replace each other", async ({ page }) => {
  await start(page);
  await button(page, "Media keys").click();
  const option = (name: string) => page.getByRole("radio", { name });
  const [off, hold, toggle] = [option("No media keys"), option("Hold Fn"), option("Fn + Esc switch")];
  const card = (radio: typeof off) => page.locator("label", { has: radio });
  await expect(off).toBeChecked();
  await expect(card(off)).toContainText("On the keyboard now");

  await hold.check();
  await expect(card(hold)).toContainText("Not applied yet");
  await expect(card(off)).toContainText("On the keyboard now");
  await expect(key(page, "F12, Vol+ (volume up), changed")).toBeVisible();
  await expect(page.getByText("6 unsaved changes")).toBeVisible();
  await button(page, "Undo").click();
  await expect(off).toBeChecked();

  await toggle.check();
  await expect(key(page, "Esc, TG(2) (layer 2 on or off), changed")).toBeVisible();
  await button(page, "Apply").click();
  await expect(card(toggle)).toContainText("On the keyboard now");
  await expect(page.getByText("Not applied yet")).toBeHidden();
  expect((await saves(page))[0]).toContainEqual({ layer: 2, position: 13, code: 0xb9 });

  await hold.check();
  await expect(card(hold)).toContainText("Not applied yet");
  await button(page, "Apply").click();
  await expect(card(hold)).toContainText("On the keyboard now");
  await expect(key(page, "Esc, Esc")).toBeVisible();
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  expect(await saves(page)).toHaveLength(2);
});

test("a pop-up closes with Esc while the keyboard is not answering", async ({ page }) => {
  await start(page);
  await assign(page, "F1, F1", "mute", "Mute");
  await setSave(page, "hang");
  await button(page, "Apply").click();
  await assign(page, "F2, F2", "reset", "Reset");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
  await finish(page);
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
});

test("editing works by keyboard alone", async ({ page }) => {
  await start(page);
  const tabTo = async (target: ReturnType<typeof button>) => {
    for (let i = 0; i < 40 && !(await target.evaluate((e) => e === document.activeElement)); i++) await page.keyboard.press("Tab");
    await expect(target).toBeFocused();
  };
  await tabTo(key(page, "Esc, Esc"));
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await tabTo(page.getByRole("searchbox"));
  await page.keyboard.type("mute");
  await tabTo(button(page, "Mute"));
  await page.keyboard.press("Enter");
  await tabTo(button(page, "Apply"));
  await page.keyboard.press("Enter");
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
});

test("a search without results says so", async ({ page }) => {
  await start(page);
  await key(page, "F1, F1").click();
  await page.getByRole("searchbox").fill("zzz");
  await expect(page.getByText("Nothing found for \"zzz\"")).toBeVisible();
  expect(await calls(page)).not.toContain("apply_keys");
});

for (const scheme of ["light", "dark"] as const) {
  test(`editing fits the smallest window and reads well in ${scheme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 720 });
    await page.emulateMedia({ colorScheme: scheme });
    await start(page);
    const check = async () => {
      expect(await overflow(page)).toEqual(fits);
      expect((await new AxeBuilder({ page }).analyze()).violations.map((v) => [v.id, ...v.nodes.map((n) => n.html.slice(0, 200))])).toEqual([]);
    };
    await assign(page, "Q, Q", "mute", "Mute");
    await page.getByRole("searchbox").fill("");
    await check();
    // The picker must stay usable: at least two rows of functions in view.
    expect((await page.getByRole("group", { name: "Functions" }).boundingBox())!.height).toBeGreaterThan(80);
    await setSave(page, "fail");
    await button(page, "Apply").click();
    await check();
    await page.getByRole("button", { name: "Apply anyway" }).click();
    await expect(page.getByRole("alert")).toBeVisible();
    await check();
    await button(page, "Media keys").click();
    await page.getByRole("radio", { name: "Hold Fn" }).check();
    await check();
  });
}
