export interface Frame {
  x?: number;
  y?: number;
  w: number;
  h: number;
  /** Colour numbers: 0 black, 1 red, 2 green, 3 white. */
  pixels: number[];
}

/** A small GIF. Frames may cover only a part of the picture. */
export function gif(width: number, height: number, frames: Frame[], delay = 5): number[] {
  const word = (n: number) => [n & 255, n >> 8];
  const table = [0, 0, 0, 255, 0, 0, 0, 255, 0, 255, 255, 255, ...Array(124 * 3).fill(0)];
  const image = ({ x = 0, y = 0, w, h, pixels }: Frame) => {
    // Clearing the code table in time keeps every code 8 bits long.
    const codes = pixels.flatMap((p, i) => (i % 100 ? [p] : [128, p])).concat(129);
    const blocks: number[] = [];
    for (let i = 0; i < codes.length; i += 255) blocks.push(Math.min(255, codes.length - i), ...codes.slice(i, i + 255));
    return [0x21, 0xf9, 4, 4, ...word(delay), 0, 0, 0x2c, ...word(x), ...word(y), ...word(w), ...word(h), 0, 7, ...blocks, 0];
  };
  return [...Buffer.from("GIF89a"), ...word(width), ...word(height), 0xf6, 0, 0, ...table, ...frames.flatMap(image), 0x3b];
}
