/** Code to [name, short legend for the key face]. The legend defaults to the name. */
const names = new Map<number, [string, string?]>([
  [0x00, ["Not set", ""]],
  [0x02, ["Esc ` (` with Shift)", "Esc `"]],
  [0x03, ["Same as below", ""]],
  [0x28, ["Enter"]],
  [0x29, ["Esc"]],
  [0x2a, ["Backspace", "Back"]],
  [0x2b, ["Tab"]],
  [0x2c, ["Space"]],
  [0x32, ["ISO #", "#"]],
  [0x39, ["Caps Lock", "Caps"]],
  [0x46, ["Print Screen"]],
  [0x47, ["Scroll Lock"]],
  [0x48, ["Pause"]],
  [0x49, ["Insert", "Ins"]],
  [0x4a, ["Home"]],
  [0x4b, ["PgUp (Page Up)", "PgUp"]],
  [0x4c, ["Delete", "Del"]],
  [0x4d, ["End"]],
  [0x4e, ["PgDn (Page Down)", "PgDn"]],
  [0x4f, ["Right", "→"]],
  [0x50, ["Left", "←"]],
  [0x51, ["Down", "↓"]],
  [0x52, ["Up", "↑"]],
  [0x53, ["Num Lock", "Num"]],
  [0x54, ["Num /", "/"]],
  [0x55, ["Num *", "*"]],
  [0x56, ["Num -", "-"]],
  [0x57, ["Num +", "+"]],
  [0x58, ["Num Enter", "Enter"]],
  [0x62, ["Num 0", "0"]],
  [0x63, ["Num .", "."]],
  [0x64, ["ISO \\", "\\"]],
  [0x65, ["Menu"]],
  [0x92, ["Light Mode"]],
  [0x93, ["Light Mode+ (next effect)", "Light Mode+"]],
  [0x94, ["Light Mode- (previous effect)", "Light Mode-"]],
  [0x95, ["Light Bri+ (brighter)", "Light Bri+"]],
  [0x96, ["Light Bri- (dimmer)", "Light Bri-"]],
  [0x97, ["Light Spd+ (faster)", "Light Spd+"]],
  [0x98, ["Light Spd- (slower)", "Light Spd-"]],
  [0x99, ["Light Clr+ (next colour)", "Light Clr+"]],
  [0x9a, ["Light Clr- (previous colour)", "Light Clr-"]],
  [0x9d, ["Lights On/Off"]],
  [0x9f, ["Light Clr (colour)", "Light Clr"]],
  [0xa0, ["Left Ctrl", "Ctrl"]],
  [0xa1, ["Left Shift", "Shift"]],
  [0xa2, ["Left Alt", "Alt"]],
  [0xa3, ["Left Win", "Win"]],
  [0xa4, ["Right Ctrl", "Ctrl"]],
  [0xa5, ["Right Shift", "Shift"]],
  [0xa6, ["Right Alt", "Alt"]],
  [0xa7, ["Right Win", "Win"]],
  [0xa9, ["Sleep"]],
  [0xaa, ["Wake"]],
  [0xab, ["Screen Prev (previous)", "Screen Prev"]],
  [0xac, ["Screen Next"]],
  [0xae, ["Screen On/Off"]],
  [0xb0, ["Next Track", "Next"]],
  [0xb1, ["Previous Track", "Prev"]],
  [0xb2, ["Stop"]],
  [0xb3, ["Play/Pause", "Play"]],
  [0xb5, ["Mute"]],
  [0xb6, ["Fast Forward", "Fast"]],
  [0xb7, ["Rewind", "Rew"]],
  [0xb9, ["Vol+ (volume up)", "Vol+"]],
  [0xba, ["Vol- (volume down)", "Vol-"]],
  [0xc7, ["Calculator", "Calc"]],
  [0xce, ["Bri+ (PC screen brighter)", "Bri+"]],
  [0xcf, ["Bri- (PC screen dimmer)", "Bri-"]],
  [0xe6, ["Fn"]],
  [0xf0, ["Mode"]],
  [0xf4, ["BT1"]],
  [0xf5, ["BT2"]],
  [0xf6, ["BT3"]],
  [0xf7, ["2.4G"]],
  [0xf8, ["Reset"]],
  [0xfa, ["Win Lock"]],
  [0xfb, ["Sys (system)", "Sys"]],
  [0xfd, ["Screen UI Next", "UI Next"]],
  [0xfe, ["Screen UI Previous", "UI Prev"]],
]);

/** Adds consecutive codes from `first`. */
function run(first: number, list: string[], legend = (name: string) => name) {
  list.forEach((name, i) => names.has(first + i) || names.set(first + i, [name, legend(name)]));
}
const count = (from: number, to: number, prefix: string, suffix = "") =>
  Array.from({ length: to - from + 1 }, (_, i) => `${prefix}${from + i}${suffix}`);

run(0x04, [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890"]);
run(0x2d, [..."-=[]\\"]);
run(0x33, [...";'`,./"]);
run(0x3a, count(1, 12, "F"));
run(0x59, count(1, 9, "Num "), (name) => name.slice(4));
run(0x68, count(13, 24, "F"));
run(0x74, count(0, 15, "M"));
run(0xd0, [...'~!@#$%^&*()_+{}|:"<>?']);
run(0xe5, count(0, 3, "MO(", ")"));
run(0xea, count(0, 3, "TG(", ")"));

const hex = (code: number) => code.toString(16).toUpperCase().padStart(2, "0");

export const label = (code: number): string => names.get(code)?.[0] ?? `Unknown (${hex(code)})`;

export function legend(code: number): string {
  const entry = names.get(code);
  return entry ? (entry[1] ?? entry[0]) : `(${hex(code)})`;
}
