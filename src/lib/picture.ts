/** From a picture file to what the keyboard's screen shows. */

import { apng } from "./apng";

export const WIDTH = 135;
export const HEIGHT = 240;
/** Most frames in each slot. */
export const limits = [40, 128, 128, 128];
/** Milliseconds a frame can stay. The keyboard plays anything shorter at 50. */
export const FASTEST = 32;
export const SLOWEST = 500;

const MOST_BYTES = 50 * 1024 * 1024;
const MOST_PIXELS = 4096;
const MOST_FRAMES = 500;
/** For the frames of one picture, in bytes. */
const MOST_MEMORY = 150 * 1024 * 1024;
/** Largest zoom. */
export const CLOSEST = 3;

export interface Loaded {
  /** Of the frames, which are no larger than the screen needs. */
  width: number;
  height: number;
  frames: ImageBitmap[];
  /** Milliseconds, one per frame. */
  delays: number[];
  /** Frames in the file. Only the first 500 are loaded. */
  total: number;
}

/** Type and size as the file's first bytes give them. Null if it is not a picture. */
export function sizeOf(b: Uint8Array): { type: string; width: number; height: number } | null {
  const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
  try {
    if (view.getUint32(0) === 0x47494638) return { type: "image/gif", width: view.getUint16(6, true), height: view.getUint16(8, true) };
    if (view.getUint32(0) === 0x89504e47) return { type: "image/png", width: view.getUint32(16), height: view.getUint32(20) };
    if (view.getUint16(0) !== 0xffd8) return null;
    for (let at = 2; view.getUint8(at) === 0xff; ) {
      const marker = view.getUint8(at + 1);
      // C0 to CF start a frame, except for the three that hold tables.
      if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker))
        return { type: "image/jpeg", width: view.getUint16(at + 7), height: view.getUint16(at + 5) };
      // Fill bytes may stand before a marker.
      at += marker === 0xff ? 1 : 2 + view.getUint16(at + 2);
    }
  } catch {
    // The file ends too early.
  }
  return null;
}

/** Reads a GIF, PNG or JPEG. Throws an Error whose message is for the user. */
export async function load(file: File): Promise<Loaded> {
  if (file.size > MOST_BYTES) throw new Error("This file is too large. The limit is 50 MB.");
  const unreadable = new Error("This file is not a picture the app can read.");
  const data = new Uint8Array(
    await file.arrayBuffer().catch((): never => {
      throw unreadable;
    }),
  );
  const size = sizeOf(data);
  if (!size?.width || !size.height) throw unreadable;
  if (size.width > MOST_PIXELS || size.height > MOST_PIXELS)
    throw new Error("This picture is too large. The limit is 4096 x 4096 pixels.");

  const frames: ImageBitmap[] = [];
  const delays: number[] = [];
  let decoder: ImageDecoder | undefined;
  try {
    if (size.type === "image/jpeg") {
      // Unlike the decoder below, this turns photos the right way up.
      const image = await createImageBitmap(new Blob([data], { type: size.type }));
      frames.push(await shrink(image, image.width, image.height, CLOSEST));
      image.close();
      return { width: frames[0].width, height: frames[0].height, frames, delays: [SLOWEST], total: 1 };
    }
    decoder = new ImageDecoder({ data, type: size.type, preferAnimation: true });
    await decoder.tracks.ready;
    // Until then, the number of frames may still grow.
    await decoder.completed;
    const total = decoder.tracks.selectedTrack!.frameCount;
    // Few frames are kept sharp enough to zoom in.
    const bytes = Math.min(total, MOST_FRAMES) * size.width * size.height * scaleFor(size.width, size.height) ** 2 * 4;
    const detail = Math.min(CLOSEST, Math.max(1, Math.sqrt(MOST_MEMORY / bytes)));
    for (let i = 0; i < Math.min(total, MOST_FRAMES); i++) {
      const { image } = await decoder.decode({ frameIndex: i });
      try {
        frames.push(await shrink(image, image.displayWidth, image.displayHeight, detail));
        delays.push(total === 1 ? SLOWEST : (image.duration ?? 0) / 1000);
      } finally {
        image.close();
      }
    }
    return { width: frames[0].width, height: frames[0].height, frames, delays, total };
  } catch {
    frames.forEach((f) => f.close());
    throw unreadable;
  } finally {
    decoder?.close();
  }
}

/** The first frame of a file, for a small preview. Null if there is none to show. */
export async function first(data: ArrayBuffer): Promise<ImageBitmap | null> {
  const size = sizeOf(new Uint8Array(data));
  if (!size?.width || !size.height || size.width > MOST_PIXELS || size.height > MOST_PIXELS) return null;
  try {
    const image = await createImageBitmap(new Blob([data], { type: size.type }));
    const small = await shrink(image, image.width, image.height);
    image.close();
    return small;
  } catch {
    return null;
  }
}

/** The scale at which a picture fills the screen `detail` times over, or less if it would be very long. */
const scaleFor = (width: number, height: number, detail = 1) =>
  Math.min(detail * Math.max(WIDTH / width, HEIGHT / height), (detail * 2 * HEIGHT) / Math.max(width, height));

/** A copy on black that still fills the screen `detail` times over, but is not much larger. */
async function shrink(image: CanvasImageSource, width: number, height: number, detail = 1) {
  const scale = Math.min(1, scaleFor(width, height, detail));
  const canvas = new OffscreenCanvas(Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale)));
  const context = canvas.getContext("2d")!;
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.imageSmoothingQuality = "high";
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.transferToImageBitmap();
}

export type Shortening = "end" | "even";

/** The frames to keep. */
export function shorten(count: number, limit: number, how: Shortening): number[] {
  const kept = Math.min(count, limit);
  return Array.from({ length: kept }, (_, i) => (how === "end" ? i : Math.floor((i * count) / kept)));
}

/** Milliseconds a frame, so that the kept frames play about as fast as the file does. */
export function pace(delays: number[], kept: number[], how: Shortening): number {
  const shown = how === "end" ? kept.map((i) => delays[i]) : delays;
  const time = shown.reduce((sum, d) => sum + d, 0) / kept.length;
  return Math.min(SLOWEST, Math.max(FASTEST, 2 * Math.round(time / 2)));
}

/** Milliseconds a frame in slot 1, where the keyboard ignores the speed it is sent. `keys` were pressed in the last second. */
export function typingPace(keys: number): number {
  return keys === 0 ? 500 : keys < 4 ? 166 : keys < 9 ? 82 : keys < 13 ? 62 : 50;
}

/** How long sending takes, in words. The keyboard needs about 156 ms for each 4096 bytes. */
export function duration(frames: number): string {
  const seconds = Math.ceil((256 + frames * 2 * WIDTH * HEIGHT) / 4096) * 0.156;
  if (seconds < 10) return "a few seconds";
  const minutes = Math.max(1, Math.round(seconds / 60));
  return minutes === 1 ? "about 1 minute" : `about ${minutes} minutes`;
}

/** Where a picture goes on the screen. `across` and `down` are 0 to 1 where there is room or too much. */
export function area(width: number, height: number, how: "fit" | "fill", across: number, down = across, zoom = 1) {
  const scale = zoom * Math[how === "fit" ? "min" : "max"](WIDTH / width, HEIGHT / height);
  const [w, h] = [Math.round(width * scale), Math.round(height * scale)];
  // `|| 0` turns -0 into 0.
  return { x: Math.round((WIDTH - w) * across) || 0, y: Math.round((HEIGHT - h) * down) || 0, w, h };
}

/** RGB565, low byte first. */
export function toPixels(rgba: Uint8ClampedArray): Uint8Array {
  const out = new Uint8Array(rgba.length / 2);
  for (let i = 0, o = 0; i < rgba.length; i += 4) {
    const colour = ((rgba[i] >> 3) << 11) | ((rgba[i + 1] >> 2) << 5) | (rgba[i + 2] >> 3);
    out[o++] = colour & 255;
    out[o++] = colour >> 8;
  }
  return out;
}

/** The reverse of `toPixels`, as far as the lost bits allow. */
export function fromPixels(pixels: Uint8Array): Uint8ClampedArray<ArrayBuffer> {
  const out = new Uint8ClampedArray(pixels.length * 2);
  for (let i = 0, o = 0; i < pixels.length; i += 2) {
    const colour = pixels[i] | (pixels[i + 1] << 8);
    out[o++] = ((colour >> 11) * 255) / 31;
    out[o++] = (((colour >> 5) & 63) * 255) / 63;
    out[o++] = ((colour & 31) * 255) / 31;
    out[o++] = 255;
  }
  return out;
}

/** One frame of what `pack` returns, as RGBA. */
export function frameOf(raw: Uint8Array, frame: number): ImageData {
  const start = 2 + raw[1] + frame * 2 * WIDTH * HEIGHT;
  return new ImageData(fromPixels(raw.subarray(start, start + 2 * WIDTH * HEIGHT)), WIDTH);
}

/** What `pack` returns, as a PNG that moves. Loading and packing it again gives the same. */
export async function toFile(raw: Uint8Array, name: string): Promise<File> {
  const g = new OffscreenCanvas(WIDTH, HEIGHT).getContext("2d", { alpha: false })!;
  const pictures: Uint8Array[] = [];
  for (let i = 0; i < raw[1]; i++) {
    g.putImageData(frameOf(raw, i), 0, 0);
    pictures.push(new Uint8Array(await (await g.canvas.convertToBlob()).arrayBuffer()));
  }
  return new File([apng(pictures, pictures.map((_, i) => raw[2 + i] * 2))], name);
}

/** What `send_picture` takes: slot, number of frames, their delays, the frames. `delays` are in ms. */
export function pack(slot: number, delays: number[], frames: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(2 + delays.length + frames.reduce((sum, f) => sum + f.length, 0));
  out.set([slot, frames.length, ...delays.map((d) => Math.round(Math.min(SLOWEST, Math.max(FASTEST, d)) / 2))]);
  let at = 2 + delays.length;
  for (const frame of frames) {
    out.set(frame, at);
    at += frame.length;
  }
  return out;
}
