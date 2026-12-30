import type { KeyEdit } from "./api";
import { label } from "./keycodes";

const SAME_AS_BELOW = 0x03;
/** Hold and toggle codes for layer 0; add the layer number for the others. */
const HOLD = 0xe5;
const TOGGLE = 0xea;
const POSITIONS = 191;

const has = (layers: number[][], active: number[], code: number) => {
  for (let p = 0; p < POSITIONS; p++) if (resolve(layers, active, p) === code) return true;
  return false;
};

/** The code a key sends while these layers are on: the highest wins, as in the firmware. */
export function resolve(layers: number[][], active: number[], position: number): number {
  const codes = [...active].sort((a, b) => b - a).map((n) => layers[n][position]);
  return codes.find((c) => c !== SAME_AS_BELOW) ?? 0;
}

/** Reasons these layers could leave the user stuck. Empty when safe. */
export function warnings(layers: number[][]): string[] {
  /** What can be reached by holding one layer key, starting from the layers that are on. */
  const states = (on: number[]) => [on, ...[1, 2, 3].filter((n) => has(layers, on, HOLD + n)).map((n) => [...on, n])];
  const reachable = (on: number[], code: number) => states(on).some((s) => has(layers, s, code));

  const found: string[] = [];
  const letters = Array.from({ length: 26 }, (_, i) => 0x04 + i);
  const missing = [...letters, 0x28, 0x29, 0x2a].filter((c) => !reachable([0], c));
  if (missing.length) found.push(`No key types ${missing.map(name).join(", ")}.`);
  if (!has(layers, [0], HOLD + 1)) found.push("No key opens the Fn layer.");
  for (const n of [1, 2, 3]) {
    if (reachable([0], TOGGLE + n) && !reachable([0, n], TOGGLE + n)) found.push(`Nothing turns layer ${n} off again.`);
  }
  return found;
}
const name = (code: number) => (code === 0x2a ? "Backspace" : label(code));

/** Mode, BT1 to BT3, 2.4G and Reset can cut the connection or clear the keyboard. */
export const needsConfirm = (code: number) => code === 0xf0 || (code >= 0xf4 && code <= 0xf8);

/** Previous, play, next, mute, volume down, volume up on F7 to F12. */
const mediaRow = (layer: number): KeyEdit[] =>
  [0xb1, 0xb3, 0xb0, 0xb5, 0xba, 0xb9].map((code, i) => ({ layer, position: 8 + i, code }));

export const mediaOnFn = () => mediaRow(1);

/** Fn + Esc switches layer 2, which holds only the media row. */
export function mediaSwitch(layers: number[][]): KeyEdit[] {
  const clear = used(layers[2]).map((position) => ({ layer: 2, position, code: SAME_AS_BELOW }));
  const row = mediaRow(2);
  return [
    { layer: 1, position: 1, code: TOGGLE + 2 },
    ...clear.filter((c) => !row.some((r) => r.position === c.position)),
    ...row,
  ];
}

/** Edits that set every used key to these codes. */
export const fillFrom = (layers: number[][]): KeyEdit[] =>
  layers.flatMap((codes, layer) => used(codes).map((position) => ({ layer, position, code: codes[position] })));

const used = (codes: number[]) => [...codes.keys()].filter((p) => p < POSITIONS && codes[p] !== 0);

/** What the window's close button does now. */
export const closeAction = (saving: boolean, unsaved: boolean): "close" | "ask" | "wait" =>
  saving ? "wait" : unsaved ? "ask" : "close";
