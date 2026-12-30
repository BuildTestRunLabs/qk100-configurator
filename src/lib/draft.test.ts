import { expect, test } from "vitest";
import { canRedo, canUndo, changes, discard, edit, empty, rebase, redo, undo, view } from "./draft";

const saved = () => [0, 1, 2, 3].map((layer) => Array.from({ length: 192 }, (_, i) => (i === 191 ? 0 : 10 + layer)));
const e = (layer: number, position: number, code: number) => ({ layer, position, code });
const apply = (layers: number[][], edits: ReturnType<typeof e>[]) => {
  for (const { layer, position, code } of edits) layers[layer][position] = code;
};

test("an edit shows in the view and leaves the saved layers alone", () => {
  const s = saved();
  const d = edit(empty, [e(1, 13, 99)], s);
  expect(view(d, s)[1][13]).toBe(99);
  expect(s).toEqual(saved());
  expect(changes(d, s)).toEqual([e(1, 13, 99)]);
});

test("an edit back to the saved code is not a change", () => {
  const s = saved();
  const d = edit(edit(empty, [e(1, 13, 99)], s), [e(1, 13, 11)], s);
  expect(changes(d, s)).toEqual([]);
});

test("an edit that changes nothing adds no undo step", () => {
  expect(canUndo(edit(empty, [e(1, 13, 11)], saved()))).toBe(false);
});

test("undo and redo step through edits, and a new edit clears redo", () => {
  const s = saved();
  const one = edit(empty, [e(0, 1, 50)], s);
  const two = edit(one, [e(0, 1, 60)], s);
  expect(changes(undo(two), s)).toEqual([e(0, 1, 50)]);
  expect(changes(undo(undo(two)), s)).toEqual([]);
  expect(canUndo(undo(undo(two)))).toBe(false);
  expect(changes(redo(undo(two)), s)).toEqual([e(0, 1, 60)]);
  const other = edit(undo(two), [e(0, 2, 70)], s);
  expect(canRedo(other)).toBe(false);
  expect(changes(other, s)).toEqual([e(0, 1, 50), e(0, 2, 70)]);
});

test("several edits together are one undo step", () => {
  const s = saved();
  const d = edit(empty, [e(1, 8, 1), e(1, 9, 2)], s);
  expect(changes(d, s)).toHaveLength(2);
  expect(changes(undo(d), s)).toEqual([]);
});

test("discard can be undone", () => {
  const s = saved();
  const d = discard(edit(empty, [e(1, 8, 1)], s), s);
  expect(changes(d, s)).toEqual([]);
  expect(changes(undo(d), s)).toEqual([e(1, 8, 1)]);
});

test("after a partial save only the unsaved edits remain", () => {
  const s = saved();
  const d = edit(empty, [e(0, 5, 90), e(1, 5, 91)], s);
  apply(s, [e(0, 5, 90)]);
  expect(changes(d, s)).toEqual([e(1, 5, 91)]);
});

test("an edit made during a save is still a change afterwards", () => {
  const s = saved();
  let d = edit(empty, [e(0, 5, 90)], s);
  const sent = changes(d, s);
  d = edit(d, [e(0, 5, 91)], s);
  apply(s, sent);
  expect(changes(d, s)).toEqual([e(0, 5, 91)]);
});

test("undo after a save offers the old codes as new changes", () => {
  const s = saved();
  let d = edit(empty, [e(0, 5, 90)], s);
  d = edit(d, [e(0, 6, 91)], s);
  apply(s, changes(d, s));
  expect(changes(d, s)).toEqual([]);
  expect(changes(undo(d), s)).toEqual([e(0, 6, 10)]);
  expect(changes(undo(undo(d)), s)).toEqual([e(0, 5, 10), e(0, 6, 10)]);
});

test("discard after a save keeps what was saved", () => {
  const s = saved();
  let d = edit(empty, [e(0, 5, 90)], s);
  apply(s, changes(d, s));
  d = discard(edit(d, [e(0, 6, 91)], s), s);
  expect(view(d, s)[0].slice(5, 7)).toEqual([90, 10]);
});

test("reconnecting with the same keyboard keeps the draft", () => {
  const d = edit(empty, [e(1, 13, 99)], saved());
  expect(changes(d, saved())).toEqual([e(1, 13, 99)]);
});

test("a key changed by another program is not offered as an edit", () => {
  const s = saved();
  let d = edit(empty, [e(0, 5, 90)], s);
  apply(s, changes(d, s));
  d = edit(d, [e(0, 6, 91)], s);
  const now = view(empty, s);
  now[0][5] = 70;
  d = rebase(d, s, now);
  expect(changes(d, now)).toEqual([e(0, 6, 91)]);
  expect(changes(undo(d), now)).toEqual([]);
});

test("an unsaved edit survives a change by another program", () => {
  const s = saved();
  const d = edit(empty, [e(0, 5, 90)], s);
  const now = view(empty, s);
  now[0][5] = 70;
  expect(changes(rebase(d, s, now), now)).toEqual([e(0, 5, 90)]);
});
