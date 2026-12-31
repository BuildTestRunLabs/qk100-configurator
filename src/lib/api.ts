import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Connection =
  | { state: "disconnected" | "vendorAppRunning" | "reading" | "ready" }
  | { state: "bluetooth"; battery: number | null }
  | { state: "applying" | "uploading"; done: number; total: number }
  | { state: "failed"; message: string };

export interface KeyEdit {
  /** 0 to 3 are key layers, 4 is the lighting, 5 the settings. */
  layer: number;
  /** Key position, or byte in the lighting or settings. */
  position: number;
  code: number;
}

export interface BackupInfo {
  file: string;
  /** Milliseconds since 1970. */
  created: number;
  bytes: number;
}

export interface Snapshot {
  revision: number;
  writable: boolean;
  /** Codes in effect: 4 layers of 192 positions. */
  layers: number[][];
  programmed: boolean[];
  /** 64 bytes each. Null until read, just after the keys. */
  lighting: number[] | null;
  /** Whether a PC ever saved the lighting. If not, `lighting` holds starting values. */
  lightingSaved: boolean;
  settings: number[] | null;
}

export interface AppState {
  connection: Connection;
  snapshot: Snapshot | null;
}

export interface KeyShape {
  position: number;
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export const getLayout = () => invoke<KeyShape[]>("get_layout");
export const refresh = () => invoke<void>("refresh");
/** Resolves once the edits are on the keyboard; rejects with the reason as text. */
export const applyKeys = (edits: KeyEdit[]) => invoke<void>("apply_keys", { edits });
export const getFactory = () => invoke<number[][]>("get_factory");
export const listBackups = () => invoke<BackupInfo[]>("list_backups");
/** Shows the backups in File Explorer. */
export const openBackups = () => invoke<void>("open_backups");
/** Four key layers, then lighting and settings. */
export const loadBackup = (file: string) => invoke<number[][]>("load_backup", { file });
/** The changes a save did not finish. Until the next save, the keys from before are shown as saved. */
export const getUnfinished = () => invoke<KeyEdit[] | null>("get_unfinished");
/** Sets the keyboard's clock to this PC's time. Rejects with the reason as text. */
export const setClock = () => invoke<void>("set_clock");
/** Resolves once the picture is on the keyboard; rejects with the reason as text. `raw` comes from `pack`. */
export const sendPicture = (raw: Uint8Array) => invoke<void>("send_picture", raw);
export const stopPicture = () => invoke<void>("stop_picture");
export interface Kept {
  raw: Uint8Array;
  /** Whether all of it arrived. */
  whole: boolean;
}
/** The picture last sent from this PC. */
export async function keptPicture(slot: number): Promise<Kept | null> {
  const reply = new Uint8Array(await invoke<ArrayBuffer>("kept_picture", { slot }));
  return reply.length ? { raw: reply.subarray(1), whole: reply[0] === 1 } : null;
}
export interface Library {
  /** File names, newest first. */
  saved: string[];
  /** Which of the two pictures the keyboard came with are on this PC. */
  originals: number[];
}
export const listPictures = () => invoke<Library>("list_pictures");
export const openPicture = (name: string) => invoke<ArrayBuffer>("open_picture", { name });
export const openOriginal = (number: number) => invoke<ArrayBuffer>("open_original", { number });
/** Shows the library in File Explorer. */
export const openPictures = () => invoke<void>("open_pictures");
/** Adds a file to the library. Resolves with its name there. */
export async function savePicture(file: File): Promise<string> {
  const name = new TextEncoder().encode(file.name);
  const body = new Uint8Array(2 + name.length + file.size);
  body.set([name.length & 255, name.length >> 8]);
  body.set(name, 2);
  body.set(new Uint8Array(await file.arrayBuffer()), 2 + name.length);
  return invoke<string>("save_picture", body);
}
/** Choices about the app itself. */
export interface Preferences {
  /** Set the keyboard's clock on connecting and once a day. */
  keepClock: boolean;
  closeToTray: boolean;
  minimiseToTray: boolean;
  /** How many backups to keep, 1 to 999. Null: all. */
  keepBackups: number | null;
}
export interface Options extends Preferences {
  startWithWindows: boolean;
  /** Whether there is a tray icon. */
  tray: boolean;
}
export const getOptions = () => invoke<Options>("get_options");
export const setPreferences = (preferences: Preferences) => invoke<void>("set_preferences", { preferences });
export const setStartWithWindows = (on: boolean) => invoke<void>("set_start_with_windows", { on });
/** Brings the window back from the tray. */
export const showWindow = () => invoke<void>("show_window");
/** Lets go of this page to free its memory. The app stays in the tray. */
export const closeWindow = () => invoke<void>("close_window");
export const quit = () => invoke<void>("quit");
/** What went wrong while there was no window, once. */
export const takeNotice = () => invoke<string | null>("take_notice");
/** Tells the app that this page hears the tray. Without an answer to Exit, the app quits by itself. */
export const pageAlive = () => invoke<void>("page_alive");
type TrayChoice = "clock" | "exit" | "minimise" | "notice";
/** Calls `chosen` for the tray menu's entries that need the window, and for minimising to the tray. */
export const watchTray = (chosen: (choice: TrayChoice) => void) => listen<TrayChoice>("tray", (event) => chosen(event.payload));
export const dismissUnfinished = () => invoke<void>("dismiss_unfinished");

/** Calls `update` with the current state, then on every change. */
export async function watchState(update: (state: AppState) => void) {
  let changed = false;
  await listen<AppState>("state", (event) => {
    changed = true;
    update(event.payload);
  });
  const state = await invoke<AppState>("get_state");
  // An event that arrived meanwhile is newer.
  if (!changed) update(state);
}
