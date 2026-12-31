import { test, type Page } from "@playwright/test";
import { expect, open, ready } from "./app";

/** Runs in the page with each animation's name and a way to get the pixels of a frame, as text. */
const inspect = (page: Page) =>
  page.evaluate(async () => {
    const { animations, make } = await import("/src/lib/animations.ts" as string);
    const text = (draw: (g: OffscreenCanvasRenderingContext2D) => void) => {
      const g = new OffscreenCanvas(135, 240).getContext("2d")!;
      draw(g);
      return new Uint32Array(g.getImageData(0, 0, 135, 240).data.buffer).join();
    };
    return Promise.all(
      animations.map(async (a: any) => {
        const [one, two] = [await make(a), await make(a)];
        const frames = one.frames.map((f: ImageBitmap) => text((g) => g.drawImage(f, 0, 0)));
        return {
          name: a.name,
          size: [one.width, one.height, one.total],
          delays: [...new Set(one.delays), one.delays.length],
          loops: text((g) => a.draw(g, 0)) === text((g) => a.draw(g, 40)),
          distinct: new Set([0, 10, 20, 30].map((i) => frames[i])).size,
          same: frames.every((f: string, i: number) => f === text((g) => g.drawImage(two.frames[i], 0, 0))),
        };
      }),
    );
  });

test("the animations that come with the app loop, move and never change", async ({ page }) => {
  await open(page, ready);
  const all = (await inspect(page)) as any[];
  expect(all.map((a) => a.name)).toEqual(["Falling keys", "Hopping key"]);
  for (const a of all) {
    expect(a, a.name).toMatchObject({ size: [135, 240, 40], delays: [50, 40], loops: true, same: true });
    expect(a.distinct, a.name).toBeGreaterThan(1);
  }
});
