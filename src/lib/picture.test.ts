import { expect, test } from "vitest";
import { area, duration, fromPixels, pack, pace, shorten, sizeOf, toPixels, typingPace } from "./picture";

test("a long picture loses its end, or frames all along", () => {
  expect(shorten(5, 3, "end")).toEqual([0, 1, 2]);
  expect(shorten(94, 40, "even")).toHaveLength(40);
  expect(shorten(6, 3, "even")).toEqual([0, 2, 4]);
  expect(shorten(3, 40, "even")).toEqual([0, 1, 2]);
});

test("slot 1 plays faster the more keys were pressed in the last second", () => {
  expect([0, 1, 3, 4, 8, 9, 12, 13, 30].map(typingPace)).toEqual([500, 166, 166, 82, 82, 62, 62, 50, 50]);
});

test("zoom shows a part, moved both ways", () => {
  expect(area(135, 240, "fill", 0, 1, 2)).toEqual({ x: 0, y: -240, w: 270, h: 480 });
  expect(area(270, 240, "fit", 0.5, 0.5, 2)).toEqual({ x: -67, y: 0, w: 270, h: 240 });
});

test("fit shows everything, fill leaves no border", () => {
  expect(area(270, 240, "fit", 0.5)).toEqual({ x: 0, y: 60, w: 135, h: 120 });
  expect(area(270, 240, "fill", 0)).toEqual({ x: 0, y: 0, w: 270, h: 240 });
  expect(area(270, 240, "fill", 1)).toEqual({ x: -135, y: 0, w: 270, h: 240 });
});

test("pixels are RGB565, low byte first", () => {
  const rgba = new Uint8ClampedArray([255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);
  expect([...toPixels(rgba)]).toEqual([0x00, 0xf8, 0xe0, 0x07, 0x1f, 0x00, 0xff, 0xff]);
  expect([...fromPixels(toPixels(rgba))]).toEqual([...rgba]);
});

test("delays are sent in units of 2 ms, within what the keyboard plays", () => {
  expect([...pack(1, [20, 40, 900], [new Uint8Array(1), new Uint8Array(1), new Uint8Array(1)]).slice(0, 5)]).toEqual([1, 3, 16, 20, 250]);
});

test("skipping frames keeps the length in time, cutting the end keeps the pace", () => {
  const delays = Array(80).fill(50);
  expect(pace(delays, shorten(80, 40, "even"), "even")).toBe(100);
  expect(pace(delays, shorten(80, 40, "end"), "end")).toBe(50);
  expect(pace([10, 10], [0, 1], "end")).toBe(32);
  expect(pace([9000], [0], "end")).toBe(500);
});

test("sending takes as long as measured on a real keyboard", () => {
  // 40 frames took 99 seconds.
  expect([1, 40, 128].map(duration)).toEqual(["a few seconds", "about 2 minutes", "about 5 minutes"]);
  expect(duration(20)).toBe("about 1 minute");
});

test("the size is read from the start of the file, before decoding", () => {
  expect(sizeOf(new TextEncoder().encode("GIF89a\x03\x00\x02\x00"))).toEqual({ type: "image/gif", width: 3, height: 2 });
  const png = [0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52, 0, 0, 1, 0, 0, 0, 0, 9];
  expect(sizeOf(new Uint8Array(png))).toEqual({ type: "image/png", width: 256, height: 9 });
  // A comment segment, then the frame header.
  const jpeg = [0xff, 0xd8, 0xff, 0xfe, 0, 4, 1, 2, 0xff, 0xc2, 0, 17, 8, 0, 5, 1, 0];
  expect(sizeOf(new Uint8Array(jpeg))).toEqual({ type: "image/jpeg", width: 256, height: 5 });
  for (const bad of [[], [0xff, 0xd8, 0xff], [0xff, 0xd8, 0xff, 0xfe, 0, 0], png.slice(0, 20), [1, 2, 3]]) expect(sizeOf(new Uint8Array(bad))).toBeNull();
});
