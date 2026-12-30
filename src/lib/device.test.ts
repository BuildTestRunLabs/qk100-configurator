import { expect, test } from "vitest";
import type { KeyEdit } from "./api";
import { LIGHTING, SETTINGS, colourEdits, colourOf, count, sectionsOf } from "./device";
import { changes, edit, empty, rebase, undo } from "./draft";
import { fillFrom } from "./guards";

const bytes = (values: Record<number, number>) => Array.from({ length: 64 }, (_, i) => values[i] ?? 0);
const lighting = bytes({ 0: 4, 1: 255, 9: 1, 10: 3, 14: 0xaa, 15: 0x55 });
const settings = bytes({ 6: 2, 7: 7, 8: 2, 62: 0xaa, 63: 0x55 });
const layers = [0, 1, 2, 3].map((l) => Array.from({ length: 192 }, () => 10 + l));
const snapshot = { revision: 0x127, writable: true, layers, programmed: [], lighting, lightingSaved: true, settings };
const e = (layer: number, position: number, code: number): KeyEdit => ({ layer, position, code });

test("a colour survives the trip to bytes and back", () => {
  const edits = colourEdits("#ff8000");
  expect(edits).toEqual([e(LIGHTING, 1, 255), e(LIGHTING, 2, 128), e(LIGHTING, 3, 0)]);
  const changed = [...lighting];
  for (const x of edits) changed[x.position] = x.code;
  expect(colourOf(changed)).toBe("#ff8000");
});

test("a new colour counts as one change", () => {
  expect(count([e(0, 1, 5), ...colourEdits("#010203")])).toBe(2);
  expect(count([e(0, 1, 5), e(1, 2, 5), e(1, 3, 5)])).toBe(3);
  expect(count([])).toBe(0);
});

test("undo steps back over lighting and keys alike", () => {
  const saved = sectionsOf(snapshot);
  const both = edit(edit(empty, [e(1, 13, 99)], saved), [e(LIGHTING, 9, 5)], saved);
  expect(changes(both, saved)).toEqual([e(1, 13, 99), e(LIGHTING, 9, 5)]);
  expect(changes(undo(both), saved)).toEqual([e(1, 13, 99)]);
});

test("a lighting edit survives a new read", () => {
  const saved = sectionsOf(snapshot);
  const d = edit(empty, [e(LIGHTING, 9, 5)], saved);
  const now = sectionsOf({ ...snapshot, lighting: lighting.map((b, i) => (i === 10 ? 1 : b)) });
  expect(changes(rebase(d, saved, now), now)).toEqual([e(LIGHTING, 9, 5)]);
});

test("unread sections are empty", () => {
  expect(sectionsOf({ ...snapshot, lighting: null, settings: null }).slice(4)).toEqual([[], []]);
});

test("a backup fills keys, lighting and settings, without unsafe values", () => {
  const edits = fillFrom(sectionsOf({ ...snapshot, lighting: lighting.map((b, i) => (i === 9 ? 15 : b)) }));
  const at = (layer: number) => edits.filter((x) => x.layer === layer).map((x) => x.position);
  expect(at(LIGHTING)).toEqual([0, 1, 2, 3, 8, 10]);
  expect(at(SETTINGS)).toEqual([6, 9, 10]);
  expect(at(0).length).toBe(191);
});
