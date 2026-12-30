/** Code to [name, short legend for the key face]. The legend defaults to the name. */
const names = new Map<number, [string, string?]>([
  [0x00, ["Not set", ""]],
  [0x02, ["Esc ` (` with Shift)", "Esc `"]],
  [0x03, ["Same as below", ""]],
  [0x28, ["Enter"]],
  [0x29, ["Esc"]],
  [0x2a, ["Back (Backspace)", "Back"]],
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
  [0xb1, ["Prev (previous track)", "Prev"]],
  [0xb2, ["Stop"]],
  [0xb3, ["Play/Pause", "Play"]],
  [0xb5, ["Mute"]],
  [0xb6, ["Fast Forward", "Fast"]],
  [0xb7, ["Rew (rewind)", "Rew"]],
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
  [0xfb, ["Sys (Windows or Mac layout)", "Sys"]],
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
for (let n = 0; n < 4; n++) {
  if (n !== 1) names.set(0xe5 + n, [`MO(${n}) (hold for layer ${n})`, `MO(${n})`]);
  names.set(0xea + n, [`TG(${n}) (layer ${n} on or off)`, `TG(${n})`]);
}

const hex = (code: number) => code.toString(16).toUpperCase().padStart(2, "0");

export const label = (code: number): string => names.get(code)?.[0] ?? `Unknown (${hex(code)})`;

export function legend(code: number): string {
  const entry = names.get(code);
  return entry ? (entry[1] ?? entry[0]) : `(${hex(code)})`;
}

const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);

/** What the picker offers. Left out: layer 0 keys (E5, EA), which would leave dead keys. */
export const groups: { name: string; codes: number[] }[] = [
  { name: "Basic", codes: [0x02, ...range(0x04, 0x65), ...range(0x68, 0x73), ...range(0xa0, 0xa7), ...range(0xd0, 0xe4)] },
  { name: "Media", codes: [0xb1, 0xb3, 0xb0, 0xb2, 0xb7, 0xb6, 0xb5, 0xba, 0xb9, 0xcf, 0xce, 0xc7, 0xa9, 0xaa] },
  { name: "Lights", codes: [0x9d, ...range(0x92, 0x9a), 0x9f] },
  { name: "Screen", codes: [0xab, 0xac, 0xae, 0xfe, 0xfd] },
  { name: "Layers", codes: [0xe6, 0xe7, 0xe8, 0xeb, 0xec, 0xed] },
  { name: "Keyboard", codes: [0xfa, 0xfb, 0xf0, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8] },
];

/** Browser key names (KeyboardEvent.code) to key codes. */
const browserKeys = new Map<string, number>([
  ...[..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].map((l, i) => [`Key${l}`, 0x04 + i] as const),
  ...[..."1234567890"].map((d, i) => [`Digit${d}`, 0x1e + i] as const),
  ...[..."1234567890"].map((d, i) => [`Numpad${d}`, 0x59 + i] as const),
  ...range(1, 12).map((n) => [`F${n}`, 0x39 + n] as const),
  ...range(13, 24).map((n) => [`F${n}`, 0x5b + n] as const),
  ..."Enter Escape Backspace Tab Space Minus Equal BracketLeft BracketRight Backslash IntlHash Semicolon Quote Backquote Comma Period Slash CapsLock"
    .split(" ")
    .map((k, i) => [k, 0x28 + i] as const),
  ..."PrintScreen ScrollLock Pause Insert Home PageUp Delete End PageDown ArrowRight ArrowLeft ArrowDown ArrowUp NumLock NumpadDivide NumpadMultiply NumpadSubtract NumpadAdd NumpadEnter"
    .split(" ")
    .map((k, i) => [k, 0x46 + i] as const),
  ..."NumpadDecimal IntlBackslash ContextMenu".split(" ").map((k, i) => [k, 0x63 + i] as const),
  ..."ControlLeft ShiftLeft AltLeft MetaLeft ControlRight ShiftRight AltRight MetaRight"
    .split(" ")
    .map((k, i) => [k, 0xa0 + i] as const),
  ["MediaTrackNext", 0xb0],
  ["MediaTrackPrevious", 0xb1],
  ["MediaStop", 0xb2],
  ["MediaPlayPause", 0xb3],
  ["AudioVolumeMute", 0xb5],
  ["AudioVolumeUp", 0xb9],
  ["AudioVolumeDown", 0xba],
  ["LaunchApp2", 0xc7],
]);

export const codeFromKey = (browserKey: string) => browserKeys.get(browserKey);
