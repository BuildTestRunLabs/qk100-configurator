import AxeBuilder from "@axe-core/playwright";
import { test, type Page } from "@playwright/test";
import { assign, button, calls, closeWindow, closed, expect, fits, hidden, open, overflow, push, ready, snapshot, tray } from "./app";
import { gif } from "./gif";

const show = async (page: Page, kept: Record<number, { raw: number[]; whole: boolean }> = {}, state: unknown = ready) => {
  await page.addInitScript((k) => ((window as any).kept = k), kept);
  await open(page, state);
  await button(page, "Screen").click();
};
const slot = (page: Page, name: string) => page.getByRole("radio", { name, exact: true });
const choose = (page: Page, bytes: number[], name = "sunset.gif") =>
  page.locator("input[type=file]").setInputFiles({ name, mimeType: "image/gif", buffer: Buffer.from(bytes) });
/** `count` frames of one pixel, red then green in turn. */
const frames = (count: number, delay = 5) => gif(1, 1, Array.from({ length: count }, (_, i) => ({ w: 1, h: 1, pixels: [1 + (i % 2)] })), delay);
/** Slot, frames, first delay, length and first pixel of the last picture sent. */
const sent = (page: Page) =>
  page.evaluate(() => {
    const raw: Uint8Array = (window as any).pictures.at(-1);
    return { slot: raw[0], frames: raw[1], delay: raw[2], length: raw.length, pixel: [...raw.slice(2 + raw[1], 4 + raw[1])] };
  });
const hang = (page: Page) => page.evaluate(() => void ((window as any).sendMode = "hang"));
const end = (page: Page, failure?: string) => page.evaluate((f) => (window as any).endUpload(f), failure);
const send = (page: Page) => button(page, "Send to keyboard");
/** One white frame for a slot. */
const white = (n: number) => [n, 1, 250, ...Array(64_800).fill(255)];
/** The colour in the middle of the preview. */
const shown = (page: Page) =>
  page.locator("canvas").evaluate((c: HTMLCanvasElement) => [...c.getContext("2d")!.getImageData(67, 120, 1, 1).data].slice(0, 3));

test("the page shows what was last sent from this PC", async ({ page }) => {
  await show(page, { 1: { raw: white(1), whole: true } });
  await expect(slot(page, "Picture 1")).toBeChecked();
  await expect(page.getByText("Nothing sent from this PC yet")).toBeVisible();
  await expect(send(page)).toBeDisabled();
  await slot(page, "Picture 2").check();
  await expect(page.getByText("Last sent from this PC")).toBeVisible();
  await expect.poll(() => shown(page)).toEqual([255, 255, 255]);
  await send(page).click();
  await expect.poll(() => sent(page)).toMatchObject({ slot: 1, frames: 1, delay: 250, length: 64_803 });
});

test("choosing a file shows it, and sending sends exactly that", async ({ page }) => {
  await show(page);
  await slot(page, "Picture 2").check();
  await choose(page, frames(3));
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
  await expect(page.getByText("The app cannot read the old one back")).toBeVisible();
  await page.getByRole("slider", { name: "Time per frame" }).fill("80");
  await send(page).click();
  await expect(page.getByText("Picture 2 is on the keyboard")).toBeVisible();
  expect(await sent(page)).toEqual({ slot: 1, frames: 3, delay: 40, length: 2 + 3 + 3 * 64_800, pixel: [0x00, 0xf8] });
  await expect(page.getByText("Last sent from this PC")).toBeVisible();
});

test("an animation that comes with the app can be sent without a file", async ({ page }) => {
  await show(page);
  await button(page, "Falling keys").click();
  await expect(page.getByText("Falling keys, 40 frames")).toBeVisible();
  await expect(page.getByText("Sending takes about 2 minutes.")).toBeVisible();
  await send(page).click();
  await expect.poll(() => sent(page)).toMatchObject({ slot: 0, frames: 40, delay: 25 });
  await slot(page, "Picture 2").check();
  await button(page, "Hopping key").click();
  await send(page).click();
  await expect.poll(() => sent(page)).toMatchObject({ slot: 1, frames: 40, delay: 25 });
});

test("a long GIF asks how to shorten it", async ({ page }) => {
  await show(page);
  await choose(page, frames(40));
  await expect(page.getByText("sunset.gif, 40 frames")).toBeVisible();
  await expect(slot(page, "Cut the end")).toHaveCount(0);
  await choose(page, frames(80));
  await expect(page.getByText("sunset.gif, 40 of 80 frames")).toBeVisible();
  await slot(page, "Cut the end").check();
  await send(page).click();
  // Cut, frames go on alternating.
  await expect.poll(() => sent(page)).toMatchObject({ frames: 40, pixel: [0x00, 0xf8] });
  const second = () => page.evaluate(() => (window as any).pictures.at(-1).slice(42 + 64_800, 44 + 64_800).join());
  expect(await second()).toBe("224,7");
  await slot(page, "Picture 2").check();
  await choose(page, frames(80));
  await expect(page.getByText("sunset.gif, 80 frames")).toBeVisible();
  await expect(slot(page, "Cut the end")).toHaveCount(0);
  await choose(page, frames(501));
  await expect(page.getByText("The app loads only the first 500 of its 501 frames.")).toBeVisible();
});

test("fit and fill change what is sent", async ({ page }) => {
  await show(page);
  // Wide: red on the left, green on the right.
  await choose(page, gif(40, 10, [{ w: 40, h: 10, pixels: Array.from({ length: 400 }, (_, i) => (i % 40 < 20 ? 1 : 2)) }]), "wide.gif");
  await expect(page.getByText("wide.gif, 1 frame", { exact: true })).toBeVisible();
  const position = page.getByRole("slider", { name: "Position" });
  await position.fill("0");
  await expect.poll(() => shown(page)).toEqual([255, 0, 0]);
  await position.fill("100");
  await expect.poll(() => shown(page)).toEqual([0, 255, 0]);
  await slot(page, "Fit").check();
  await position.fill("0");
  await expect.poll(() => shown(page)).toEqual([0, 0, 0]);
});

test("Picture 1 follows typing speed", async ({ page }) => {
  await show(page);
  await choose(page, frames(3));
  await expect(page.getByText("The keyboard plays Picture 1 faster while you type.")).toBeVisible();
  await expect(page.getByRole("slider", { name: "Time per frame" })).toHaveCount(0);
});

test("a file that is not a picture leaves the one before", async ({ page }) => {
  await show(page);
  await choose(page, frames(3));
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
  await choose(page, [...Buffer.from("text")], "notes.gif");
  await expect(page.getByRole("alert")).toContainText("This file is not a picture the app can read.");
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
  await expect(send(page)).toBeEnabled();
});

test("a chosen picture survives a visit to another page", async ({ page }) => {
  await show(page);
  await choose(page, frames(3));
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
  await button(page, "Keys").click();
  await expect(page.getByText("sunset.gif, 3 frames")).toBeHidden();
  await button(page, "Screen").click();
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
});

test("an upload shows its progress, blocks other changes and can be stopped", async ({ page }) => {
  await show(page);
  await hang(page);
  await button(page, "Keys").click();
  await assign(page, "F12, F12", "vol+", "Vol+ (volume up)");
  await button(page, "Screen").click();
  await button(page, "Falling keys").click();
  await send(page).click();
  const bar = page.getByRole("progressbar", { name: "Sending the picture" });
  await expect(bar).toBeVisible();
  await page.evaluate(() => (window as any).uploading(99));
  await expect(page.getByText("49%")).toBeVisible();
  await expect(send(page)).toBeDisabled();
  await expect(button(page, "Apply")).toBeDisabled();
  await button(page, "Settings").click();
  await expect(button(page, "Set to this PC's time")).toBeDisabled();
  await button(page, "Keys").click();
  await assign(page, "F11, F11", "vol-", "Vol- (volume down)");
  await expect(page.getByText("2 unsaved changes")).toBeVisible();
  await button(page, "Stop").click();
  await expect(page.getByRole("alert")).toContainText("Stopped. The picture on the keyboard is incomplete");
  await expect(bar).toHaveCount(0);
  await expect(page.getByText("2 unsaved changes")).toBeVisible();
  await expect(button(page, "Apply")).toBeEnabled();
  await button(page, "Screen").click();
  await expect(page.getByText("The picture on the keyboard is incomplete. Send it again.", { exact: true })).toBeVisible();
});

test("an incomplete picture can be sent again after a restart", async ({ page }) => {
  await show(page, { 0: { raw: white(0), whole: false } });
  await expect(page.getByText("The picture on the keyboard is incomplete. Send it again.")).toBeVisible();
  await send(page).click();
  await expect(page.getByText("Last sent from this PC")).toBeVisible();
  expect(await sent(page)).toMatchObject({ slot: 0, frames: 1, length: 64_803 });
});

test("closing during an upload asks once", async ({ page }) => {
  await show(page);
  await hang(page);
  await button(page, "Falling keys").click();
  await send(page).click();
  await expect(button(page, "Stop")).toBeVisible();
  await closeWindow(page);
  const dialog = page.getByRole("dialog", { name: "Stop sending the picture?" });
  await expect(dialog).toContainText("It will be incomplete on the keyboard.");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  expect(await calls(page)).not.toContain("stop_picture");
  await closeWindow(page);
  await button(page, "Stop and close").click();
  await expect.poll(() => closed(page)).toBe(1);
  expect(await calls(page)).toContain("stop_picture");
});

test("in the tray, an upload goes on and the window is let go of afterwards", async ({ page }) => {
  await show(page);
  await hang(page);
  await button(page, "Falling keys").click();
  await send(page).click();
  await expect(button(page, "Stop")).toBeVisible();
  await tray(page, "minimise");
  await expect.poll(() => hidden(page)).toBe(true);
  expect(await calls(page)).not.toContain("close_window");
  await end(page);
  await expect.poll(() => calls(page)).toContain("close_window");
});

test("a moving preview can be paused, and waits with reduced motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await show(page);
  await choose(page, frames(2, 10));
  await expect(button(page, "Play")).toBeVisible();
  expect(await shown(page)).toEqual([255, 0, 0]);
  await page.waitForTimeout(400);
  expect(await shown(page)).toEqual([255, 0, 0]);
  await button(page, "Play").click();
  await expect.poll(() => shown(page), { intervals: [30] }).toEqual([0, 255, 0]);
  await expect(button(page, "Pause")).toBeVisible();
});

test("other firmware and a missing keyboard cannot be sent to", async ({ page }) => {
  await show(page, {}, { ...ready, snapshot: { ...snapshot, writable: false } });
  await button(page, "Falling keys").click();
  await expect(page.getByText("Falling keys, 40 frames")).toBeVisible();
  await expect(send(page)).toBeDisabled();
  await push(page, ready);
  await expect(send(page)).toBeEnabled();
  await push(page, { ...ready, connection: { state: "disconnected" } });
  await expect(send(page)).toBeDisabled();
});

for (const colorScheme of ["light", "dark"] as const)
  test(`the page fits and reads well, ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width: 1100, height: 720 });
    await show(page);
    await slot(page, "Picture 2").check();
    await choose(page, gif(40, 10, Array(130).fill({ w: 40, h: 10, pixels: Array(400).fill(1) })), "a file with quite a long name for a picture.gif");
    await expect(page.getByText(/128 of 130 frames/)).toBeVisible();
    await hang(page);
    await send(page).click();
    await expect(button(page, "Stop")).toBeVisible();
    expect(await overflow(page)).toEqual(fits);
    const inside = await page.locator("main").evaluate((m) => m.scrollHeight - m.clientHeight);
    expect(inside).toBeLessThanOrEqual(0);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  });
