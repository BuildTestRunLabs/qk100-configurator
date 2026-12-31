import { test, type Page } from "@playwright/test";
import { expect, open, ready } from "./app";
import { gif } from "./gif";

test.beforeEach(({ page }) => open(page, ready));

/** Loads a file as the page would and returns what came out, with each frame drawn at its own size. */
const load = (page: Page, bytes: number[], name = "a.gif") =>
  page.evaluate(
    async ({ bytes, name }) => {
      const { load } = await import("/src/lib/picture.ts" as string);
      try {
        const { width, height, frames, delays, total } = await load(new File([new Uint8Array(bytes)], name));
        const pixels = frames.map((f: ImageBitmap) => {
          const c = new OffscreenCanvas(f.width, f.height).getContext("2d")!;
          c.drawImage(f, 0, 0);
          return [...c.getImageData(0, 0, f.width, f.height).data];
        });
        return { width, height, pixels, delays, total };
      } catch (e) {
        return { error: (e as Error).message };
      }
    },
    { bytes, name },
  ) as Promise<any>;

const BLACK = [0, 0, 0, 255];
const RED = [255, 0, 0, 255];
const GREEN = [0, 255, 0, 255];

test("frames that hold only a change are drawn whole", async ({ page }) => {
  const got = await load(page, gif(2, 2, [{ w: 2, h: 2, pixels: [1, 1, 1, 1] }, { x: 1, y: 1, w: 1, h: 1, pixels: [2] }]));
  expect(got).toMatchObject({ width: 2, height: 2, total: 2, delays: [50, 50] });
  expect(got.pixels[0]).toEqual([RED, RED, RED, RED].flat());
  expect(got.pixels[1]).toEqual([RED, RED, RED, GREEN].flat());
});

test("transparent parts become black", async ({ page }) => {
  const png = await page.evaluate(async () => {
    const c = new OffscreenCanvas(2, 1);
    const g = c.getContext("2d")!;
    g.fillStyle = "#f00";
    g.fillRect(0, 0, 1, 1);
    return [...new Uint8Array(await (await c.convertToBlob()).arrayBuffer())];
  });
  const got = await load(page, png, "a.png");
  expect(got.pixels).toEqual([[...RED, ...BLACK]]);
  expect(got.delays).toEqual([500]);
});

test("a JPEG loads, whatever its name", async ({ page }) => {
  const jpeg = await page.evaluate(async () => {
    const c = new OffscreenCanvas(30, 20);
    c.getContext("2d")!.fillRect(0, 0, 30, 20);
    return [...new Uint8Array(await (await c.convertToBlob({ type: "image/jpeg" })).arrayBuffer())];
  });
  expect(await load(page, jpeg, "a.gif")).toMatchObject({ width: 30, height: 20, total: 1 });
});

test("files that cannot be used are refused with a reason", async ({ page }) => {
  const unreadable = "This file is not a picture the app can read.";
  expect(await load(page, [...Buffer.from("just some text")])).toEqual({ error: unreadable });
  expect(await load(page, [])).toEqual({ error: unreadable });
  expect(await load(page, gif(2, 2, []))).toEqual({ error: unreadable });
  expect(await load(page, gif(4097, 2, [{ w: 1, h: 1, pixels: [1] }]))).toEqual({
    error: "This picture is too large. The limit is 4096 x 4096 pixels.",
  });
  const large = await page.evaluate(async () => {
    const { load } = await import("/src/lib/picture.ts" as string);
    return load(new File([new Uint8Array(50 * 1024 * 1024 + 1)], "a.gif")).catch((e: Error) => e.message);
  });
  expect(large).toBe("This file is too large. The limit is 50 MB.");
});

test("only the first 500 frames are loaded", async ({ page }) => {
  const got = await load(page, gif(1, 1, Array(1000).fill({ w: 1, h: 1, pixels: [1] })));
  expect([got.pixels.length, got.delays.length, got.total]).toEqual([500, 500, 1000]);
});

test("a long, wide GIF stays within the memory limit", async ({ page }) => {
  const long = gif(1280, 720, Array(128).fill({ w: 1, h: 1, pixels: [1] }));
  const bytes = await page.evaluate(async (data) => {
    const { load } = await import("/src/lib/picture.ts" as string);
    const { width, height, frames } = await load(new File([new Uint8Array(data)], "a.gif"));
    return width * height * 4 * frames.length;
  }, long);
  expect(bytes).toBeLessThan(151 * 1024 * 1024);
  expect(bytes).toBeGreaterThan(140 * 1024 * 1024);
});

test("a large picture is kept no larger than the closest zoom needs", async ({ page }) => {
  const png = await page.evaluate(async () => {
    const c = new OffscreenCanvas(2000, 1200);
    c.getContext("2d")!.fillRect(0, 0, 2000, 1200);
    return [...new Uint8Array(await (await c.convertToBlob()).arrayBuffer())];
  });
  expect(await load(page, png, "a.png")).toMatchObject({ width: 1200, height: 720 });
});
