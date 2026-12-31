/** Joins PNG pictures of the same size into one that moves. */

const table = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
  return n;
});

function chunk(type: string, data: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + data.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length);
  out.set(new TextEncoder().encode(type), 4);
  out.set(data, 8);
  let crc = ~0;
  for (const byte of out.subarray(4, 8 + data.length)) crc = table[(crc ^ byte) & 255] ^ (crc >>> 8);
  view.setUint32(8 + data.length, ~crc);
  return out;
}

const numbers = (...values: number[]) => {
  const view = new DataView(new ArrayBuffer(4 * values.length));
  values.forEach((v, i) => view.setUint32(4 * i, v));
  return new Uint8Array(view.buffer);
};

/** The contents of all chunks of a type. */
function* parts(png: Uint8Array, wanted: string) {
  const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
  for (let at = 8; at < png.length; at += 12 + view.getUint32(at)) {
    if (String.fromCharCode(...png.subarray(at + 4, at + 8)) === wanted) yield png.subarray(at + 8, at + 8 + view.getUint32(at));
  }
}

/** `delays` are in ms, one for each picture. */
export function apng(pictures: Uint8Array[], delays: number[]): Blob {
  const [header] = parts(pictures[0], "IHDR");
  let order = 0;
  const frames = pictures.flatMap((picture, i) => [
    // Order, width and height, no offset, then the delay as a fraction. It replaces the frame before.
    chunk("fcTL", new Uint8Array([...numbers(order++), ...header.subarray(0, 8), ...numbers(0, 0, (delays[i] << 16) | 1000), 0, 0])),
    ...[...parts(picture, "IDAT")].map((data) => (i === 0 ? chunk("IDAT", data) : chunk("fdAT", new Uint8Array([...numbers(order++), ...data])))),
  ]);
  const all = [pictures[0].subarray(0, 8), chunk("IHDR", header), chunk("acTL", numbers(pictures.length, 0)), ...frames, chunk("IEND", new Uint8Array())];
  return new Blob(all as BlobPart[], { type: "image/png" });
}
