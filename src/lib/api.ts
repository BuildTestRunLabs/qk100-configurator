import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Connection =
  | { state: "disconnected" | "vendorAppRunning" | "reading" | "ready" }
  | { state: "failed"; message: string };

export interface Snapshot {
  revision: number;
  writable: boolean;
  /** Codes in effect: 4 layers of 192 positions. */
  layers: number[][];
  programmed: boolean[];
  lighting: number[];
  settings: number[];
  macros: number[];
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
