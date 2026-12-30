import type { KeyEdit, Snapshot } from "./api";

/** The lighting and the settings are drafted and saved as two more layers of 64 bytes. */
export const LIGHTING = 4;
export const SETTINGS = 5;

/** Byte positions. */
export const EFFECT = 0;
export const COLOUR = 1;
export const MANY = 8;
export const BRIGHTNESS = 9;
export const SPEED = 10;
export const SLEEP = 6;
export const TIME_FORMAT = 9;
export const DATE_ORDER = 10;

/** Highest and lowest value the app writes, as in lights.rs. */
const limits: Record<number, Record<number, [number, number]>> = {
  [LIGHTING]: {
    [EFFECT]: [1, 6],
    [COLOUR]: [0, 255],
    [COLOUR + 1]: [0, 255],
    [COLOUR + 2]: [0, 255],
    [MANY]: [0, 1],
    [BRIGHTNESS]: [1, 5],
    [SPEED]: [1, 5],
  },
  [SETTINGS]: { [SLEEP]: [0, 3], [TIME_FORMAT]: [0, 1], [DATE_ORDER]: [0, 1] },
};

export function allowed(layer: number, position: number, value: number): boolean {
  const range = limits[layer]?.[position];
  return range !== undefined && value >= range[0] && value <= range[1];
}

/** `colour` and `many`: whether the effect can show the one chosen colour, and the keyboard's own set. */
export const effects = [
  { value: 1, name: "Wave", about: "Colour moves along the bar", colour: true, many: true, speed: true },
  { value: 2, name: "Breathe", about: "Fades in and out", colour: true, many: true, speed: true },
  { value: 3, name: "Cycle", about: "Changes from one colour to the next", colour: false, many: true, speed: true },
  { value: 4, name: "Bright", about: "Steady colour", colour: true, many: false, speed: false },
  { value: 5, name: "Scan", about: "Lights run along the bar and back", colour: false, many: true, speed: true },
  { value: 6, name: "Off", about: "The bar stays dark", colour: false, many: false, speed: false },
];

export const sleepTimes = ["1 minute", "2 minutes", "5 minutes", "10 minutes"];
export const timeFormats = ["24 hours", "12 hours"];
export const dateOrders = ["Month/day", "Day/month"];

/** Four key layers, lighting, settings. Empty while unread. */
export const sectionsOf = (s: Snapshot): number[][] => [...s.layers, s.lighting ?? [], s.settings ?? []];

export const colourOf = (lighting: number[]) =>
  "#" + lighting.slice(COLOUR, COLOUR + 3).map((b) => b.toString(16).padStart(2, "0")).join("");

export const colourEdits = (hex: string): KeyEdit[] =>
  [1, 3, 5].map((at, i) => ({ layer: LIGHTING, position: COLOUR + i, code: parseInt(hex.slice(at, at + 2), 16) }));

/** Changes as the user sees them: the three bytes of a colour are one. */
export const count = (changes: KeyEdit[]) =>
  new Set(changes.map((e) => (e.layer === LIGHTING && e.position > COLOUR && e.position < COLOUR + 3 ? "4 1" : `${e.layer} ${e.position}`))).size;
