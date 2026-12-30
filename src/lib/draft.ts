import type { KeyEdit } from "./api";

/** Wanted code per key. The key is layer * 256 + position. Lighting and settings are layers 4 and 5. */
type Step = ReadonlyMap<number, number>;

/** The user's edits with their history. Never changed in place. */
export interface Draft {
  steps: readonly Step[];
  at: number;
}

export const empty: Draft = { steps: [new Map()], at: 0 };

const keyOf = (layer: number, position: number) => layer * 256 + position;
const savedCode = (saved: number[][], key: number) => saved[key >> 8][key & 255];

/** Adds the edits as one undo step. `saved` is what the keyboard holds. */
export function edit(d: Draft, edits: KeyEdit[], saved: number[][]): Draft {
  const now = d.steps[d.at];
  const wanted = edits
    .map((e) => [keyOf(e.layer, e.position), e.code] as const)
    .filter(([key, code]) => (now.get(key) ?? savedCode(saved, key)) !== code);
  if (!wanted.length) return d;
  // Earlier steps remember the code from before, so undo still works once this edit is saved.
  const steps = d.steps.slice(0, d.at + 1).map((step) => {
    const filled = new Map(step);
    for (const [key] of wanted) if (!filled.has(key)) filled.set(key, savedCode(saved, key));
    return filled;
  });
  steps.push(new Map([...steps[d.at], ...wanted]));
  return { steps, at: d.at + 1 };
}

export function discard(d: Draft, saved: number[][]): Draft {
  return edit(
    d,
    changes(d, saved).map((e) => ({ ...e, code: saved[e.layer][e.position] })),
    saved,
  );
}

/** Follows a new read, so a key another program changed does not look like an unsaved edit. */
export function rebase(d: Draft, old: number[][], now: number[][]): Draft {
  const moved = [...d.steps[d.at]].filter(([key, code]) => code === savedCode(old, key) && code !== savedCode(now, key));
  if (!moved.length) return d;
  const steps = d.steps.map((step) => {
    const next = new Map(step);
    for (const [key, code] of moved) if (next.get(key) === code) next.set(key, savedCode(now, key));
    return next;
  });
  return { ...d, steps };
}

export const canUndo = (d: Draft) => d.at > 0;
export const canRedo = (d: Draft) => d.at < d.steps.length - 1;
export const undo = (d: Draft): Draft => (canUndo(d) ? { ...d, at: d.at - 1 } : d);
export const redo = (d: Draft): Draft => (canRedo(d) ? { ...d, at: d.at + 1 } : d);

/** Only the edits that differ from the keyboard, in key order. */
export function changes(d: Draft, saved: number[][]): KeyEdit[] {
  return [...d.steps[d.at]]
    .filter(([key, code]) => savedCode(saved, key) !== code)
    .sort(([a], [b]) => a - b)
    .map(([key, code]) => ({ layer: key >> 8, position: key & 255, code }));
}

/** The layers as they would be after saving. */
export function view(d: Draft, saved: number[][]): number[][] {
  return put(saved, changes(d, saved));
}

/** A copy of the layers with the edits in place. */
export function put(layers: number[][], edits: KeyEdit[]): number[][] {
  const copy = layers.map((l) => [...l]);
  for (const e of edits) copy[e.layer][e.position] = e.code;
  return copy;
}
