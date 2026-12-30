import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import type { KeyEdit } from "./api";
import { closeAction, fillFrom, mediaKeys, mediaMode, needsConfirm, resolve, warnings } from "./guards";
import { codeFromKey, groups, label } from "./keycodes";

const read = (name: string) => JSON.parse(readFileSync(`src-tauri/data/${name}.json`, "utf8"));
const factory = (): number[][] => read("factory-keymap").layers;
const keys: { position: number; name: string }[] = read("layout").keys;
const at = (name: string) => keys.find((k) => k.name === name)!.position;
const withEdits = (edits: KeyEdit[], layers = factory()) => {
  for (const { layer, position, code } of edits) layers[layer][position] = code;
  return layers;
};
const e = (layer: number, key: string, code: number) => ({ layer, position: at(key), code });

test("the highest active layer wins unless it says same as below", () => {
  const layers = withEdits([e(2, "Q", 0x03), e(2, "W", 0x05)]);
  expect(resolve(layers, [0], at("Q"))).toBe(0x14);
  expect(resolve(layers, [0, 2], at("Q"))).toBe(0x14);
  expect(resolve(layers, [0, 1, 2], at("Q"))).toBe(0xf4);
  expect(resolve(layers, [0, 1, 2], at("W"))).toBe(0x05);
});

test("the factory keys give no warnings", () => {
  expect(warnings(factory())).toEqual([]);
});

test("warns when keys can no longer be typed", () => {
  expect(warnings(withEdits([e(0, "Q", 0x04), e(1, "Q", 0x04)]))).toEqual(["No key types Q."]);
  expect(warnings(withEdits([e(0, "Q", 0x04), e(0, "Backspace", 0x04)]))).toEqual(["No key types Q, Backspace."]);
});

test("a letter moved to the Fn layer is still reachable", () => {
  expect(warnings(withEdits([e(0, "Q", 0x04), e(1, "1", 0x14)]))).toEqual([]);
});

test("warns when no key reaches the Fn layer", () => {
  expect(warnings(withEdits([e(0, "Fn", 0xa4)]))).toEqual(["No key opens the Fn layer."]);
});

test("warns when a toggle hides itself", () => {
  // Layer 2 is a copy of the base layer, so it covers Fn + Esc.
  expect(warnings(withEdits([e(1, "Esc", 0xec)]))).toEqual(["Nothing turns layer 2 off again."]);
  expect(warnings(withEdits([e(0, "Caps Lock", 0xec)]))).toContain("Nothing turns layer 2 off again.");
});

test("media on Fn fills F7 to F12", () => {
  const layers = withEdits(mediaKeys("fn", factory(), factory()));
  const row = ["F7", "F8", "F9", "F10", "F11", "F12"].map((k) => resolve(layers, [0, 1], at(k)));
  expect(row).toEqual([0xb1, 0xb3, 0xb0, 0xb5, 0xba, 0xb9]);
  expect(warnings(layers)).toEqual([]);
});

test("the media switch works both ways and changes nothing else", () => {
  const layers = withEdits(mediaKeys("switch", factory(), factory()));
  expect(warnings(layers)).toEqual([]);
  expect(resolve(layers, [0, 1], at("Esc"))).toBe(0xec);
  expect(resolve(layers, [0, 1, 2], at("Esc"))).toBe(0xec);
  const changed = keys.filter((k) => resolve(layers, [0, 2], k.position) !== resolve(layers, [0], k.position));
  expect(changed.map((k) => k.name)).toEqual(["F7", "F8", "F9", "F10", "F11", "F12"]);
  expect(resolve(layers, [0, 2], at("F12"))).toBe(0xb9);
});

test("filling from factory keys or a backup skips unused positions and the marker", () => {
  const layers = factory();
  layers[0][191] = 0xa5;
  const edits = fillFrom(layers);
  expect(edits.every((x) => x.code !== 0 && x.position < 191)).toBe(true);
  expect(edits.filter((x) => x.layer === 0).length).toBeGreaterThanOrEqual(99);
});

test("connection keys and reset need a confirmation", () => {
  expect([0xf0, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8].every(needsConfirm)).toBe(true);
  expect([0x04, 0xb9, 0xe6, 0xfa].some(needsConfirm)).toBe(false);
});

test("the picker never offers codes that are unsafe or have no name", () => {
  const offered = groups.flatMap((g) => g.codes);
  for (const code of [0x00, 0x03, 0xe5, 0xea]) expect(offered).not.toContain(code);
  expect(offered.filter((c) => label(c).startsWith("Unknown"))).toEqual([]);
  expect(new Set(offered).size).toBe(offered.length);
  expect(groups.map((g) => g.name)).toEqual(["Basic", "Media", "Lights", "Screen", "Layers", "Keyboard"]);
});

test("every drawn factory key can be recorded, except Fn", () => {
  const names = [
    ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("").map((l) => `Key${l}`),
    ..."0123456789".split("").flatMap((d) => [`Digit${d}`, `Numpad${d}`]),
    ...Array.from({ length: 24 }, (_, i) => `F${i + 1}`),
    ..."Enter Escape Backspace Tab Space Minus Equal BracketLeft BracketRight Backslash Semicolon Quote Backquote Comma Period Slash CapsLock Insert Home PageUp Delete End PageDown ArrowRight ArrowLeft ArrowDown ArrowUp NumLock NumpadDivide NumpadMultiply NumpadSubtract NumpadAdd NumpadEnter NumpadDecimal ControlLeft ShiftLeft AltLeft MetaLeft ControlRight ShiftRight AltRight MetaRight".split(" "),
  ];
  const recorded = new Set(names.map(codeFromKey));
  const missing = keys.filter((k) => !recorded.has(factory()[0][k.position])).map((k) => k.name);
  expect(missing).toEqual(["Fn"]);
  expect(codeFromKey("ControlRight")).toBe(0xa4);
  expect(codeFromKey("AudioVolumeUp")).toBe(0xb9);
  expect(codeFromKey("Fn")).toBeUndefined();
});

test("closing waits for a save, then asks about unsaved changes", () => {
  expect(closeAction(false, false)).toBe("close");
  expect(closeAction(false, true)).toBe("ask");
  expect(closeAction(true, false)).toBe("wait");
  expect(closeAction(true, true)).toBe("wait");
});

test("warns when changes remove the way out of a layer that may be on", () => {
  const before = withEdits(mediaKeys("switch", factory(), factory()));
  expect(warnings(factory(), before)).toEqual(["If layer 2 is on now, turn it off before you apply. Nothing will turn it off afterwards."]);
  expect(warnings(before, before)).toEqual([]);
  expect(warnings(withEdits([e(0, "F1", 0xb5)], before), before)).toEqual([]);
});

test("warns about a layer switched on from a layer that is itself switched on", () => {
  const layers = withEdits(mediaKeys("switch", factory(), factory()));
  layers[2][at("F1")] = 0xed;
  expect(warnings(layers)).toEqual(["Nothing turns layers 2 and 3 off again."]);
});

test("each media option replaces the others completely", () => {
  const modes = ["off", "fn", "switch"] as const;
  for (const from of modes) {
    for (const to of modes) {
      const before = withEdits(mediaKeys(from, factory(), factory()));
      expect(mediaMode(before)).toBe(from);
      const after = withEdits(mediaKeys(to, before, factory()), structuredClone(before));
      expect([from, to, mediaMode(after)]).toEqual([from, to, to]);
      expect(resolve(after, [0, 1], at("F12"))).toBe(to === "fn" ? 0xb9 : 0x45);
      expect(resolve(after, [0, 1], at("Esc"))).toBe(to === "switch" ? 0xec : factory()[1][at("Esc")]);
      expect(warnings(after, before)).toEqual([]);
    }
  }
});

test("removing the switch is safe while it is on", () => {
  const before = withEdits(mediaKeys("switch", factory(), factory()));
  const after = withEdits(mediaKeys("fn", before, factory()), structuredClone(before));
  for (const k of keys) expect(resolve(after, [0, 2], k.position)).toBe(resolve(after, [0], k.position));
});

test("a media option leaves other changed keys alone", () => {
  const before = withEdits([e(1, "F12", 0xb9), e(1, "Q", 0x05), e(0, "F1", 0xb5)]);
  const after = withEdits(mediaKeys("off", before, factory()), structuredClone(before));
  expect(after).toEqual(before);
});

test("warns when an empty layer that may still be on gets keys that cover Fn", () => {
  const on = withEdits(mediaKeys("switch", factory(), factory()));
  const removed = withEdits(mediaKeys("fn", on, factory()), structuredClone(on));
  expect(warnings(factory(), removed)).toEqual(["If layer 2 is on now, turn it off before you apply. Nothing will turn it off afterwards."]);
  // A keyboard that never had a switch gets no such warning.
  expect(warnings(withEdits([e(2, "F1", 0xb5)]), factory())).toEqual([]);
});
