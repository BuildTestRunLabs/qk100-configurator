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
/** Slot, frames, first delay, length and first pixel of the last picture sent. Undefined if there is none yet. */
const sent = (page: Page) =>
  page.evaluate(() => {
    const raw: Uint8Array | undefined = (window as any).pictures.at(-1);
    return raw && { slot: raw[0], frames: raw[1], delay: raw[2], length: raw.length, pixel: [...raw.slice(2 + raw[1], 4 + raw[1])] };
  });
const hang = (page: Page) => page.evaluate(() => void ((window as any).sendMode = "hang"));
const end = async (page: Page, failure?: string) => {
  await page.waitForFunction(() => (window as any).endUpload);
  await page.evaluate((f) => (window as any).endUpload(f), failure);
};
const send = (page: Page) => button(page, "Send to keyboard");
/** Sends, also to a slot of which the app has no copy. */
async function deliver(page: Page) {
  await send(page).click();
  await page.waitForTimeout(50);
  if (await button(page, "Replace").isVisible()) await button(page, "Replace").click();
}
const library = (page: Page): Promise<string[]> => page.evaluate(() => Object.keys((window as any).library ?? {}));
/** One white frame for a slot. */
const white = (n: number) => [n, 1, 250, ...Array(64_800).fill(255)];
/** The colour in the middle of the preview. */
const shown = (page: Page) =>
  page.locator(".preview canvas").evaluate((c: HTMLCanvasElement) => [...c.getContext("2d")!.getImageData(67, 120, 1, 1).data].slice(0, 3));

test("the page shows what was last sent from this PC", async ({ page }) => {
  await show(page, { 1: { raw: white(1), whole: true } });
  await expect(slot(page, "Slot 1")).toBeChecked();
  await expect(page.getByText("Nothing sent from this PC yet")).toBeVisible();
  await expect(send(page)).toBeDisabled();
  await slot(page, "Slot 2").check();
  await expect(page.getByText("Last sent from this PC")).toBeVisible();
  await expect.poll(() => shown(page)).toEqual([255, 255, 255]);
  await deliver(page);
  await expect.poll(() => sent(page)).toMatchObject({ slot: 1, frames: 1, delay: 250, length: 64_803 });
});

test("choosing a file shows it, and sending sends exactly that", async ({ page }) => {
  await show(page);
  await slot(page, "Slot 2").check();
  await choose(page, frames(3));
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
  await expect(page.getByText("The app cannot read back what is there now")).toBeVisible();
  await page.getByRole("slider", { name: "Time per frame" }).fill("80");
  await deliver(page);
  await expect(page.getByText("The picture is in slot 2")).toBeVisible();
  expect(await sent(page)).toEqual({ slot: 1, frames: 3, delay: 40, length: 2 + 3 + 3 * 64_800, pixel: [0x00, 0xf8] });
  await expect(page.getByText("Last sent from this PC")).toBeVisible();
});

test("an animation that comes with the app can be sent without a file", async ({ page }) => {
  await show(page);
  await button(page, "Falling keys").click();
  await expect(page.getByText("Falling keys, 40 frames")).toBeVisible();
  await expect(page.getByText("Sending takes about 2 minutes.")).toBeVisible();
  await deliver(page);
  await expect.poll(() => sent(page)).toMatchObject({ slot: 0, frames: 40, delay: 25 });
  await slot(page, "Slot 2").check();
  await button(page, "Hopping key").click();
  await deliver(page);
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
  await deliver(page);
  // Cut, frames go on alternating.
  await expect.poll(() => sent(page)).toMatchObject({ frames: 40, pixel: [0x00, 0xf8] });
  const second = () => page.evaluate(() => (window as any).pictures.at(-1).slice(42 + 64_800, 44 + 64_800).join());
  expect(await second()).toBe("224,7");
  await slot(page, "Slot 2").check();
  await choose(page, frames(80));
  await expect(page.getByText("sunset.gif, 80 frames")).toBeVisible();
  await expect(slot(page, "Cut the end")).toHaveCount(0);
  await choose(page, frames(501));
  await expect(page.getByText("The app loads only the first 500 of its 501 frames.")).toBeVisible();
});

test("all four slots can be filled", async ({ page }) => {
  await show(page, { 3: { raw: white(3), whole: false } });
  await expect(page.getByRole("radio", { name: /^Slot/ })).toHaveCount(4);
  await expect(page.getByText("Incomplete", { exact: true })).toBeVisible();
  for (const n of [3, 4]) {
    await slot(page, `Slot ${n}`).check();
    await button(page, "Hopping key").click();
    await page.getByRole("slider", { name: "Time per frame" }).fill("100");
    await deliver(page);
    await expect.poll(() => sent(page)).toMatchObject({ slot: n - 1, frames: 40, delay: 50 });
    await expect(send(page)).toBeEnabled();
  }
});

test("a file goes into the library and can be used for another slot", async ({ page }) => {
  await show(page);
  await choose(page, frames(3));
  await expect(button(page, "sunset.gif")).toHaveAttribute("aria-pressed", "true");
  await slot(page, "Slot 2").check();
  await expect(button(page, "sunset.gif")).toHaveAttribute("aria-pressed", "false");
  await button(page, "sunset.gif").click();
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
  await deliver(page);
  await expect.poll(() => sent(page)).toMatchObject({ slot: 1, frames: 3 });
  await button(page, "Open folder").click();
  expect(await calls(page)).toContain("open_pictures");
});

test("a large library scrolls inside the page", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 720 });
  await page.addInitScript((g) => ((window as any).library = Object.fromEntries(Array.from({ length: 60 }, (_, i) => [`${i}.gif`, g]))), frames(1));
  await show(page);
  await button(page, "59.gif").click();
  await expect(page.getByText("59.gif, 1 frame", { exact: true })).toBeVisible();
  expect(await overflow(page)).toEqual(fits);
});

test("a file that cannot be kept can still be sent", async ({ page }) => {
  await show(page);
  await page.evaluate(() => ((window as any).saveFailure = "The picture could not be added to the library: disk full"));
  await choose(page, frames(3));
  await expect(page.getByRole("alert")).toContainText("disk full");
  await expect(page.getByText("sunset.gif, 3 frames")).toBeVisible();
  await expect(send(page)).toBeEnabled();
});

test("the pictures the keyboard came with are offered if QK Config is there", async ({ page }) => {
  await show(page);
  await expect(page.getByText("With QK Config installed, they appear here.")).toBeVisible();
  await page.addInitScript((g) => Object.assign(window, { originals: [0, 1], original: g }), frames(4, 2));
  await page.reload();
  await button(page, "Screen").click();
  await expect(page.getByText("With QK Config installed, they appear here.")).toHaveCount(0);
  await button(page, "Original 2").click();
  await expect(page.getByText("Original 2, 4 frames")).toBeVisible();
  await slot(page, "Slot 2").check();
  await button(page, "Original 2").click();
  await deliver(page);
  await expect.poll(() => sent(page)).toMatchObject({ slot: 1, delay: 25 });
});

test("the preview of slot 1 is slow at rest and faster while typing", async ({ page }) => {
  await show(page);
  await choose(page, frames(2));
  await expect(page.getByText("sunset.gif, 2 frames")).toBeVisible();
  const changes = () =>
    page.evaluate(async () => {
      const g = document.querySelector<HTMLCanvasElement>(".preview canvas")!.getContext("2d")!;
      let [count, last] = [0, -1];
      for (const end = performance.now() + 1500; performance.now() < end; await new Promise(requestAnimationFrame)) {
        const now = g.getImageData(67, 120, 1, 1).data[0];
        if (now !== last) count++;
        last = now;
      }
      return count;
    });
  expect(await changes()).toBeLessThanOrEqual(5);
  const typing = setInterval(() => page.keyboard.press("a").catch(() => {}), 60);
  await page.waitForTimeout(2100);
  const fast = await changes();
  clearInterval(typing);
  expect(fast).toBeGreaterThan(12);
});

test("the preview has the colours the keyboard can show", async ({ page }) => {
  await show(page);
  await button(page, "Falling keys").click();
  await expect(page.getByText("Falling keys, 40 frames")).toBeVisible();
  const lost = await page.locator(".preview canvas").evaluate((c: HTMLCanvasElement) => {
    const { data } = c.getContext("2d")!.getImageData(0, 0, 135, 240);
    // Red has 32 steps.
    return data.filter((v, i) => i % 4 === 0 && Math.abs(v - Math.floor((Math.round((v * 31) / 255) * 255) / 31)) > 1).length;
  });
  expect(lost).toBe(0);
});

test("the app asks before replacing a picture it has no copy of", async ({ page }) => {
  await show(page);
  await button(page, "Falling keys").click();
  await send(page).click();
  const dialog = page.getByRole("dialog", { name: "Replace what is in slot 1?" });
  await expect(dialog).toContainText("The app has no copy of what is in this slot");
  await expect(dialog).not.toContainText("QK logo");
  await page.keyboard.press("Escape");
  expect(await calls(page)).not.toContain("send_picture");
  await send(page).click();
  await button(page, "Replace").click();
  await expect(page.getByText("The picture is in slot 1")).toBeVisible();
  // Now it has one.
  await button(page, "Hopping key").click();
  await send(page).click();
  await expect.poll(() => page.evaluate(() => (window as any).pictures.length)).toBe(2);
});

test("the warning for slots 3 and 4 says that they may be empty", async ({ page }) => {
  await show(page);
  await slot(page, "Slot 4").check();
  await button(page, "Falling keys").click();
  await send(page).click();
  await expect(page.getByRole("dialog")).toContainText("If the keyboard shows the QK logo there, the slot is empty and nothing is lost.");
});

test("slots 3 and 4 can be cleared, and their picture is saved first", async ({ page }) => {
  await show(page, { 2: { raw: white(2), whole: true } });
  await slot(page, "Slot 3").check();
  await button(page, "Clear slot").click();
  const dialog = page.getByRole("dialog", { name: "Clear slot 3?" });
  await expect(dialog).toContainText("The keyboard will show the QK logo there.");
  // The app does not know which file it came from.
  await expect(dialog.getByRole("checkbox", { name: "First save what is in slot 3 to the library" })).toBeChecked();
  await page.keyboard.press("Escape");
  expect(await calls(page)).not.toContain("send_picture");
  await button(page, "Clear slot").click();
  await dialog.getByRole("button", { name: "Clear", exact: true }).click();
  await expect(page.getByText("Slot 3 is clear")).toBeVisible();
  expect(await page.evaluate(() => [...(window as any).pictures[0]])).toEqual([2, 0]);
  expect(await library(page)).toEqual(["From slot 3.png"]);
  await expect(page.getByText("Empty", { exact: true })).toBeVisible();
  // Its small picture is gone too.
  expect(await page.locator(".slots canvas").nth(2).evaluate((c: HTMLCanvasElement) => c.getContext("2d")!.getImageData(67, 120, 1, 1).data[3])).toBe(0);
  await expect(button(page, "Clear slot")).toBeDisabled();
  await expect(send(page)).toBeDisabled();
  // An empty slot is filled without a question, and there is nothing to save.
  await button(page, "Falling keys").click();
  await expect(page.getByRole("checkbox", { name: /First save/ })).toHaveCount(0);
  await send(page).click();
  await expect(page.getByText("The picture is in slot 3")).toBeVisible();
});

test("clearing saves no copy if the library has the file, also after a restart", async ({ page }) => {
  await show(page);
  await slot(page, "Slot 3").check();
  await button(page, "Hopping key").click();
  await deliver(page);
  await expect(page.getByText("The picture is in slot 3")).toBeVisible();
  const kept = await page.evaluate(() => (window as any).kept);
  await show(page, kept);
  await slot(page, "Slot 3").check();
  // Also before a new picture is chosen.
  const held = page.getByText("In this slot: Hopping key, already in your library.");
  await expect(held).toBeVisible();
  await slot(page, "Slot 2").check();
  await expect(held).toHaveCount(0);
  await slot(page, "Slot 3").check();
  await button(page, "Clear slot").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("checkbox", { name: /First save/ })).not.toBeChecked();
  await expect(dialog).toContainText("In this slot: Hopping key, already in your library.");
  await dialog.getByRole("button", { name: "Clear", exact: true }).click();
  await expect(page.getByText("Slot 3 is clear")).toBeVisible();
  await expect(held).toHaveCount(0);
  expect(await library(page)).toEqual([]);
});

test("the choice to save is off or on as the user leaves it", async ({ page }) => {
  await show(page, { 2: { raw: white(2), whole: true } });
  await slot(page, "Slot 3").check();
  await button(page, "Clear slot").click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("checkbox").uncheck();
  await dialog.getByRole("button", { name: "Clear", exact: true }).click();
  await expect(page.getByText("Slot 3 is clear")).toBeVisible();
  expect(await library(page)).toEqual([]);
});

test("a box unticked for one slot is ticked again for the next", async ({ page }) => {
  await show(page, { 1: { raw: white(1), whole: true }, 2: { raw: white(2), whole: true } });
  for (const n of [2, 3]) {
    await slot(page, `Slot ${n}`).check();
    await button(page, "Falling keys").click();
    const box = page.getByRole("checkbox", { name: `First save what is in slot ${n}` });
    await expect(box).toBeChecked();
    await box.uncheck();
  }
});

test("the box counts as it was when Send was clicked, whatever slot is shown next", async ({ page }) => {
  await show(page, { 0: { raw: white(0), whole: true } });
  await button(page, "Falling keys").click();
  await expect(page.getByRole("checkbox", { name: /First save/ })).toBeChecked();
  await page.evaluate(() => {
    [...document.querySelectorAll("button")].find((b) => b.textContent === "Send to keyboard")!.click();
    document.querySelectorAll<HTMLInputElement>("input[name=slot]")[1].click();
  });
  await expect(page.getByText("The picture is in slot 1")).toBeVisible();
  expect(await library(page)).toEqual(["From slot 1.png"]);
});

test("the file of a slot is unknown until its picture has arrived", async ({ page }) => {
  // Undefined until something is remembered.
  const source = () => page.evaluate(() => JSON.parse(localStorage.getItem("sources")!)?.[0]);
  await show(page);
  await button(page, "Hopping key").click();
  await deliver(page);
  await expect.poll(source).toBe("own:Hopping key");
  await button(page, "Falling keys").click();
  await hang(page);
  await send(page).click();
  await expect.poll(source).toBeNull();
  await end(page, "Stopped. Nothing was changed.");
  await expect.poll(source).toBe("own:Hopping key");
  await send(page).click();
  await expect.poll(source).toBeNull();
  await end(page);
  await expect.poll(source).toBe("own:Falling keys");
});

test("a picture chosen while a slot is being cleared stays chosen", async ({ page }) => {
  await show(page);
  await slot(page, "Slot 3").check();
  await hang(page);
  await button(page, "Clear slot").click();
  await page.getByRole("dialog").getByRole("button", { name: "Clear", exact: true }).click();
  await expect.poll(() => page.evaluate(() => (window as any).pictures?.length)).toBe(1);
  await button(page, "Falling keys").click();
  await expect(button(page, "Falling keys")).toHaveAttribute("aria-pressed", "true");
  await end(page);
  await expect(page.getByText("Slot 3 is clear")).toBeVisible();
  await expect(button(page, "Falling keys")).toHaveAttribute("aria-pressed", "true");
});

test("a file deleted in File Explorer is missed on return to the window", async ({ page }) => {
  await show(page);
  await choose(page, frames(2), "sun.gif");
  await deliver(page);
  await expect(page.getByText("The picture is in slot 1")).toBeVisible();
  await button(page, "Falling keys").click();
  const box = page.getByRole("checkbox", { name: /First save/ });
  await expect(box).not.toBeChecked();
  await page.evaluate(() => {
    (window as any).library = {};
    window.dispatchEvent(new Event("focus"));
  });
  await expect(box).toBeChecked();
  await expect(button(page, "sun.gif")).toHaveCount(0);
});

test("clearing slot 1 leaves it black, and drops the choice", async ({ page }) => {
  await show(page);
  await button(page, "Falling keys").click();
  await button(page, "Clear slot").click();
  const dialog = page.getByRole("dialog", { name: "Clear slot 1?" });
  await expect(dialog).toContainText("This slot cannot be empty, so it will hold a black picture.");
  await expect(dialog).toContainText("The app has no copy of what is in this slot");
  await dialog.getByRole("button", { name: "Clear", exact: true }).click();
  await expect(page.getByText("Slot 1 is clear")).toBeVisible();
  await expect.poll(() => sent(page)).toMatchObject({ slot: 0, frames: 1, pixel: [0, 0] });
  await expect(button(page, "Falling keys")).toHaveAttribute("aria-pressed", "false");
  expect(await library(page)).toEqual([]);
});

test("the picture in a slot is saved before it is replaced, and can be sent again unchanged", async ({ page }) => {
  await show(page);
  await slot(page, "Slot 2").check();
  await button(page, "Hopping key").click();
  await page.getByRole("slider", { name: "Time per frame" }).fill("90");
  await deliver(page);
  await expect(page.getByText("The picture is in slot 2")).toBeVisible();
  await button(page, "Falling keys").click();
  // Its file is in the library, so a copy is only made if asked for.
  const box = page.getByRole("checkbox", { name: "First save what is in slot 2 to the library" });
  await expect(box).not.toBeChecked();
  await expect(page.getByText("In this slot: Hopping key, already in your library.")).toBeVisible();
  await box.check();
  await send(page).click();
  await expect.poll(() => page.evaluate(() => (window as any).pictures.length)).toBe(2);
  expect(await library(page)).toEqual(["From slot 2.png"]);
  const order = await calls(page);
  expect(order.lastIndexOf("save_picture")).toBeLessThan(order.lastIndexOf("send_picture"));
  await button(page, "From slot 2.png").click();
  await expect(page.getByText("From slot 2.png, 40 frames")).toBeVisible();
  await page.getByRole("checkbox", { name: /First save/ }).uncheck();
  await send(page).click();
  await expect.poll(() => page.evaluate(() => (window as any).pictures.length)).toBe(3);
  expect(await page.evaluate(() => {
    const [first, , last] = (window as any).pictures as Uint8Array[];
    return first.length === last.length && first.every((b, i) => b === last[i]);
  })).toBe(true);
  expect(await library(page)).toEqual(["From slot 2.png"]);
});

test("nothing is replaced if the copy cannot be saved", async ({ page }) => {
  await show(page, { 0: { raw: white(0), whole: true } });
  await button(page, "Falling keys").click();
  await page.evaluate(() => ((window as any).saveFailure = "disk full"));
  await send(page).click();
  await expect(page.getByRole("alert")).toContainText("Nothing was sent. The picture in slot 1 could not be saved first: disk full");
  expect(await calls(page)).not.toContain("send_picture");
});

test("a picture can be zoomed and dragged", async ({ page }) => {
  await show(page);
  // Red, except for green in the top left quarter.
  await choose(page, gif(40, 40, [{ w: 40, h: 40, pixels: Array.from({ length: 1600 }, (_, i) => (i % 40 < 20 && i < 800 ? 2 : 1)) }]), "corner.gif");
  await expect(page.getByText("corner.gif, 1 frame", { exact: true })).toBeVisible();
  await expect(page.getByRole("slider", { name: "Down" })).toHaveCount(0);
  await page.getByRole("slider", { name: "Zoom" }).fill("200");
  await page.getByRole("slider", { name: "Down" }).fill("100");
  await expect.poll(() => shown(page)).toEqual([255, 0, 0]);
  const box = (await page.locator(".preview canvas").boundingBox())!;
  for (let i = 0; i < 2; i++) {
    await page.mouse.move(box.x + 10, box.y + 10);
    await page.mouse.down();
    await page.mouse.move(box.x + 300, box.y + 400, { steps: 4 });
    await page.mouse.up();
  }
  await expect(page.getByRole("slider", { name: "Across" })).toHaveValue("0");
  await expect(page.getByRole("slider", { name: "Down" })).toHaveValue("0");
  await expect.poll(() => shown(page)).toEqual([0, 255, 0]);
  await deliver(page);
  await expect.poll(() => sent(page)).toMatchObject({ pixel: [0xe0, 0x07] });
});

test("an empty slot tells how to get a GIF, and slot 1 how it differs", async ({ page }) => {
  await show(page);
  await expect(page.getByText("Speeds up as you type")).toBeVisible();
  await expect(page.getByText("Plays at your speed")).toHaveCount(3);
  await expect(page.getByText("download a GIF to this PC")).toBeVisible();
  await button(page, "Falling keys").click();
  await expect(page.getByText("download a GIF to this PC")).toHaveCount(0);
});

test("fit and fill change what is sent", async ({ page }) => {
  await show(page);
  // Wide: red on the left, green on the right.
  await choose(page, gif(40, 10, [{ w: 40, h: 10, pixels: Array.from({ length: 400 }, (_, i) => (i % 40 < 20 ? 1 : 2)) }]), "wide.gif");
  await expect(page.getByText("wide.gif, 1 frame", { exact: true })).toBeVisible();
  const position = page.getByRole("slider", { name: "Across" });
  await position.fill("0");
  await expect.poll(() => shown(page)).toEqual([255, 0, 0]);
  await position.fill("100");
  await expect.poll(() => shown(page)).toEqual([0, 255, 0]);
  await slot(page, "Fit").check();
  await page.getByRole("slider", { name: "Down" }).fill("0");
  await expect.poll(() => shown(page)).toEqual([0, 0, 0]);
});

test("slot 1 has no speed of its own", async ({ page }) => {
  await show(page);
  await choose(page, frames(3));
  await expect(page.getByText("Slot 1 is different")).toBeVisible();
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
  // The next good one takes the message away.
  await choose(page, frames(4), "moon.gif");
  await expect(page.getByText("moon.gif, 4 frames")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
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
  await deliver(page);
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
  await deliver(page);
  await expect(page.getByText("Last sent from this PC")).toBeVisible();
  expect(await sent(page)).toMatchObject({ slot: 0, frames: 1, length: 64_803 });
});

test("closing during an upload asks once", async ({ page }) => {
  await show(page);
  await hang(page);
  await button(page, "Falling keys").click();
  await deliver(page);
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
  await deliver(page);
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
    await slot(page, "Slot 2").check();
    await choose(page, gif(40, 10, Array(130).fill({ w: 40, h: 10, pixels: Array(400).fill(1) })), "a file with quite a long name for a picture.gif");
    await expect(page.getByText(/128 of 130 frames/)).toBeVisible();
    await hang(page);
    await deliver(page);
    await expect(button(page, "Stop")).toBeVisible();
    expect(await overflow(page)).toEqual(fits);
    await expect(send(page)).toBeInViewport({ ratio: 1 });
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  });
