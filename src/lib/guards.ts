import { LIGHTING, allowed } from "./device";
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

/** The layers that are on, and those with one more layer key held. */
const states = (layers: number[][], on: number[]) => [
  on,
  ...[1, 2, 3].filter((n) => has(layers, on, HOLD + n)).map((n) => [...on, n]),
];
const reachable = (layers: number[][], on: number[], code: number) => states(layers, on).some((s) => has(layers, s, code));

/** Every set of switched-on layers the user can get to from this one. Layer n is bit n. */
function switchable(layers: number[][], from: number): Set<number> {
  const found = new Set([from]);
  for (const set of found) {
    const on = [0, ...members(set)];
    for (const n of [1, 2, 3]) if (reachable(layers, on, TOGGLE + n)) found.add(set ^ (1 << n));
  }
  return found;
}
const members = (set: number) => [1, 2, 3].filter((n) => set & (1 << n));

/** True if these switched-on layers change some key, also with a layer key held, and cannot be switched off. */
function isStuck(layers: number[][], set: number): boolean {
  const matters = [[0], [0, 1], [0, 2], [0, 3]].some((on) => {
    const both = [...new Set([...on, ...members(set)])];
    return Array.from({ length: POSITIONS }, (_, p) => p).some((p) => resolve(layers, both, p) !== resolve(layers, on, p));
  });
  return matters && !switchable(layers, set).has(0);
}

/** Reasons these layers could leave the user stuck. Empty when safe. `saved` is what the keyboard holds now. */
export function warnings(layers: number[][], saved = layers): string[] {
  const found: string[] = [];
  const letters = Array.from({ length: 26 }, (_, i) => 0x04 + i);
  const missing = [...letters, 0x28, 0x29, 0x2a].filter((c) => !reachable(layers, [0], c));
  if (missing.length) found.push(`No key types ${missing.map(name).join(", ")}.`);
  if (!has(layers, [0], HOLD + 1)) found.push("No key opens the Fn layer.");

  /** Without sets that only add layers to another stuck set. */
  const smallest = (sets: number[]) => sets.filter((s) => !sets.some((t) => t !== s && (s & t) === t));
  const names = (set: number) => (members(set).length > 1 ? "layers " : "layer ") + members(set).join(" and ");
  const after = [...switchable(layers, 0)].filter((set) => isStuck(layers, set));
  for (const set of smallest(after)) found.push(`Nothing turns ${names(set)} off again.`);
  // The app cannot see which layers are on now. A layer without effect may have been left on too.
  const maybeOn = new Set([...switchable(saved, 0), ...[2, 4, 8].filter((set) => !isStuck(saved, set))]);
  const now = [...maybeOn].filter((set) => isStuck(layers, set) && !after.includes(set));
  for (const set of smallest(now)) {
    const it = members(set).length > 1 ? "them" : "it";
    const are = members(set).length > 1 ? "are" : "is";
    found.push(`If ${names(set)} ${are} on now, turn ${it} off before you apply. Nothing will turn ${it} off afterwards.`);
  }
  return found;
}
const name = (code: number) => (code === 0x2a ? "Backspace" : label(code));

/** Mode, BT1 to BT3, 2.4G and Reset can cut the connection or clear the keyboard. */
export const needsConfirm = (code: number) => code === 0xf0 || (code >= 0xf4 && code <= 0xf8);

/** Previous, play, next, mute, volume down, volume up on F7 to F12. */
const mediaRow = (layer: number): KeyEdit[] =>
  [0xb1, 0xb3, 0xb0, 0xb5, 0xba, 0xb9].map((code, i) => ({ layer, position: 8 + i, code }));

const ESC = 1;
const hasRow = (layers: number[][], layer: number) => mediaRow(layer).every((e) => layers[layer][e.position] === e.code);

/** Where the media keys are: nowhere, under Fn, or on layer 2 with Fn + Esc as its switch. */
export type MediaMode = "off" | "fn" | "switch";

export const mediaMode = (layers: number[][]): MediaMode =>
  layers[1][ESC] === TOGGLE + 2 && hasRow(layers, 2) ? "switch" : hasRow(layers, 1) ? "fn" : "off";

/** Edits that choose one option and take the others away. */
export function mediaKeys(mode: MediaMode, layers: number[][], factory: number[][]): KeyEdit[] {
  const edits: KeyEdit[] = [];
  const back = (layer: number, position: number) => edits.push({ layer, position, code: factory[layer][position] });
  if (mode !== "fn" && hasRow(layers, 1)) for (const e of mediaRow(1)) back(1, e.position);
  if (mode !== "switch" && mediaMode(layers) === "switch") {
    back(1, ESC);
    // Not the factory keys: they would cover Fn if layer 2 is still on.
    for (const e of mediaRow(2)) edits.push({ ...e, code: SAME_AS_BELOW });
  }
  if (mode === "fn") edits.push(...mediaRow(1));
  if (mode === "switch") {
    edits.push({ layer: 1, position: ESC, code: TOGGLE + 2 });
    for (const position of used(layers[2])) edits.push({ layer: 2, position, code: SAME_AS_BELOW });
    edits.push(...mediaRow(2));
  }
  return edits;
}

/** Edits that set every used key to these codes, and the lighting and settings if they are included. */
export const fillFrom = (layers: number[][]): KeyEdit[] =>
  layers.flatMap((codes, layer) => (layer < LIGHTING ? used(codes) : safe(codes, layer)).map((position) => ({ layer, position, code: codes[position] })));

const used = (codes: number[]) => [...codes.keys()].filter((p) => p < POSITIONS && codes[p] !== 0);

const safe = (bytes: number[], layer: number) => [...bytes.keys()].filter((p) => allowed(layer, p, bytes[p]));

/** What the window's close button does now. */
export const closeAction = (saving: boolean, unsaved: boolean): "close" | "ask" | "wait" =>
  saving ? "wait" : unsaved ? "ask" : "close";
