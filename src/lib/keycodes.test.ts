import { expect, test } from "vitest";
import { label, legend } from "./keycodes";

test.each([
  [0x04, "A"],
  [0x1e, "1"],
  [0x28, "Enter"],
  [0x59, "Num 1"],
  [0x03, "Same as below"],
  [0x00, "Not set"],
  [0xa4, "Right Ctrl"],
  [0xe6, "Fn"],
  [0xf4, "BT1"],
  [0x74, "M0"],
  [0x83, "M15"],
  [0x9d, "Lights On/Off"],
  [0xe8, "MO(3) (hold for layer 3)"],
  [0xed, "TG(3) (layer 3 on or off)"],
  [0xfb, "Sys (Windows or Mac layout)"],
  [0xfc, "Unknown (FC)"],
])("label of %i is %s", (code, name) => {
  expect(label(code)).toBe(name);
});

test("a name contains its legend, so voice control can use what is on the key", () => {
  for (let code = 0; code < 256; code++) {
    if (code >= 0x4f && code <= 0x52) continue; // arrows are symbols
    if (!label(code).startsWith("Unknown")) expect(label(code).toLowerCase()).toContain(legend(code).toLowerCase());
  }
});

test("legends are short enough for a small key", () => {
  for (let code = 0; code < 256; code++) {
    for (const word of legend(code).split(" ")) expect(word.length, legend(code)).toBeLessThanOrEqual(6);
  }
});
