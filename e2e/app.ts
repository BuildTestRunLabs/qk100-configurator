import { readFileSync } from "node:fs";
import { expect, type Page } from "@playwright/test";

const data = (name: string) => JSON.parse(readFileSync(`src-tauri/data/${name}.json`, "utf8"));
const layers: number[][] = data("factory-keymap").layers;

const bytes = (values: Record<number, number>) => Array.from({ length: 64 }, (_, i) => values[i] ?? 0);
/** Bright, red, brightness 1, speed 3. */
export const lighting = bytes({ 0: 4, 1: 255, 9: 1, 10: 3, 14: 0xaa, 15: 0x55 });
/** Sleep after 5 minutes. */
export const settings = bytes({ 6: 2, 7: 7, 8: 2, 62: 0xaa, 63: 0x55 });

export const snapshot = {
  revision: 0x0127,
  writable: true,
  layers,
  programmed: [false, false, false, false],
  lighting,
  lightingSaved: true,
  settings,
};
export const ready = { connection: { state: "ready" }, snapshot };

/** How the stand-in keyboard answers a save. "half" saves the lowest layer only; "hang" waits for finish(). */
export type SaveMode = "ok" | "fail" | "half" | "hang" | "hangThenFail";

/** Opens the app against a stand-in for the Rust side. `replies` adds or replaces command results. */
export async function open(page: Page, state: unknown, delay = 0, replies: Record<string, unknown> = {}) {
  await page.addInitScript(
    ({ state, keys, layers, delay, replies }) => {
      const w = window as any;
      w.calls = [];
      w.saves = [];
      w.pictures = [];
      w.saveMode = "ok";
      w.unfinished = null;
      w.current = structuredClone(state);
      let handler = 0;
      let next = 1;
      const store = (edits: any[]) => {
        const s = structuredClone(w.current);
        for (const e of edits) [...s.snapshot.layers, s.snapshot.lighting, s.snapshot.settings][e.layer][e.position] = e.code;
        s.connection = { state: "ready" };
        w.push(s);
      };
      const commands: Record<string, (args: any) => unknown> = {
        get_state: async () => {
          await new Promise((done) => setTimeout(done, delay));
          return state;
        },
        get_layout: () => keys,
        get_factory: () => layers,
        list_backups: () => [],
        set_clock: () => {},
        kept_picture: ({ slot }) => {
          const kept = w.kept?.[slot];
          return kept ? new Uint8Array([kept.whole ? 1 : 0, ...kept.raw]).buffer : new ArrayBuffer(0);
        },
        list_pictures: () => ({ saved: Object.keys(w.library ?? {}), originals: w.originals ?? [] }),
        open_picture: ({ name }) => new Uint8Array(w.library[name]).buffer,
        open_original: () => new Uint8Array(w.original).buffer,
        save_picture: (body: Uint8Array) => {
          if (w.saveFailure) throw w.saveFailure;
          const end = 2 + body[0] + 256 * body[1];
          const name = new TextDecoder().decode(body.slice(2, end));
          w.library = { [name]: [...body.slice(end)], ...w.library };
          return name;
        },
        open_pictures: () => {},
        send_picture: async (raw: Uint8Array) => {
          w.pictures.push(raw);
          const uploading = (done: number) => w.push({ connection: { state: "uploading", done, total: 200 }, snapshot: w.current.snapshot });
          uploading(0);
          w.uploading = uploading;
          const failure = w.sendMode === "hang" ? await new Promise<string | undefined>((done) => (w.endUpload = done)) : undefined;
          w.endUpload = null;
          if (!failure?.includes("Nothing was changed")) w.kept = { ...w.kept, [raw[0]]: { raw: [...raw], whole: !failure } };
          w.push({ connection: { state: "ready" }, snapshot: w.current.snapshot });
          if (failure) throw failure;
        },
        stop_picture: () => w.endUpload("Stopped. The picture on the keyboard is incomplete until you send one again."),
        get_options: () => ({ keepClock: true, closeToTray: true, minimiseToTray: false, keepBackups: null, startWithWindows: false, tray: false }),
        set_preferences: ({ preferences }) => void (w.preferences = preferences),
        set_start_with_windows: ({ on }) => void (w.startWithWindows = on),
        "plugin:window|is_visible": () => !w.hidden,
        "plugin:window|is_minimized": () => w.minimized === true,
        "plugin:window|hide": () => void (w.hidden = true),
        show_window: () => void (w.hidden = w.minimized = false),
        page_alive: () => {},
        close_window: () => void (w.hidden = w.gone = true),
        take_notice: () => null,
        get_unfinished: () => w.unfinished,
        dismiss_unfinished: () => {
          w.unfinished = null;
        },
        "plugin:event|listen": (args) => {
          if (args.event === "state") handler = args.handler;
          else if (args.event === "tray") w.trayHandler = args.handler;
          else w.closeHandler = args.handler;
          return 1;
        },
        apply_keys: async ({ edits }) => {
          w.saves.push(edits);
          w.push({ connection: { state: "applying", done: 0, total: 1 }, snapshot: w.current.snapshot });
          if (w.saveMode.startsWith("hang")) await new Promise<void>((done) => (w.finish = done));
          if (w.saveMode === "fail" || w.saveMode === "hangThenFail") {
            // As in Rust: the damaged layer shows its keys from before, and the save is remembered.
            w.unfinished = edits;
            store([]);
            throw "Layer 1 was not saved correctly.";
          }
          if (w.saveMode === "half") {
            const first = Math.min(...edits.map((e: any) => e.layer));
            w.unfinished = edits.filter((e: any) => e.layer !== first);
            store(edits.filter((e: any) => e.layer === first));
            throw "The keyboard was unplugged while saving.";
          }
          w.unfinished = null;
          store(edits);
        },
      };
      w.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
        transformCallback(callback: unknown) {
          w[`_${next}`] = callback;
          return next++;
        },
        async invoke(command: string, args: any) {
          w.calls.push(command);
          if (command === "get_options" && w.slowOptions) await new Promise((done) => setTimeout(done, 1500));
          if (command in replies) {
            const reply = replies[command] as any;
            if (reply?.error) throw reply.error;
            return reply;
          }
          return commands[command]?.(args);
        },
      };
      w.push = (payload: unknown) => {
        w.current = payload;
        w[`_${handler}`]({ event: "state", id: 1, payload });
      };
    },
    { state, keys: data("layout").keys, layers, delay, replies },
  );
  await page.goto("/");
}

export const push = (page: Page, state: unknown) => page.evaluate((s) => (window as any).push(s), state);
export const setSave = (page: Page, mode: SaveMode) => page.evaluate((m) => ((window as any).saveMode = m), mode);
/** Presses the window's close button. */
export const closeWindow = (page: Page) =>
  page.evaluate(() => (window as any)[`_${(window as any).closeHandler}`]({ event: "tauri://close-requested", id: 2, payload: null }));
/** Chooses something in the tray icon's menu. */
export const tray = (page: Page, choice: "clock" | "exit" | "minimise" | "notice") =>
  page.evaluate((payload) => (window as any)[`_${(window as any).trayHandler}`]({ event: "tray", id: 3, payload }), choice);
export const hidden = (page: Page): Promise<boolean> => page.evaluate(() => (window as any).hidden === true);
/** Whether the window was let go of, not only hidden. */
export const gone = (page: Page): Promise<boolean> => page.evaluate(() => (window as any).gone === true);
export const closed = async (page: Page) => (await calls(page)).filter((c) => c === "quit").length;
export const finish = (page: Page) => page.evaluate(() => (window as any).finish());
export const saves = (page: Page): Promise<{ layer: number; position: number; code: number }[][]> =>
  page.evaluate(() => (window as any).saves);
export const calls = (page: Page): Promise<string[]> => page.evaluate(() => (window as any).calls);

export const keys = (page: Page) => page.getByRole("group", { name: "Keys" }).getByRole("button");
export const key = (page: Page, name: string) => page.getByRole("group", { name: "Keys" }).getByRole("button", { name, exact: true });
export const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
export const fn = (page: Page) => page.getByRole("radio", { name: "1 Fn" }).check();

/** Selects a key and gives it a function through the search box. */
export async function assign(page: Page, keyName: string, search: string, choice: string) {
  await key(page, keyName).click();
  await page.getByRole("searchbox").fill(search);
  await page.getByRole("group", { name: "Functions" }).getByRole("button", { name: choice, exact: true }).click();
}

/** Nothing may scroll sideways or spill out of the window or a key. */
export const overflow = (page: Page) =>
  page.evaluate(() => {
    const e = document.documentElement;
    const clipped = [...document.querySelectorAll("[data-key]")].filter((k) => k.scrollWidth > k.clientWidth || k.scrollHeight > k.clientHeight);
    return { x: e.scrollWidth - e.clientWidth, y: e.scrollHeight - e.clientHeight, clipped: clipped.map((k) => k.textContent) };
  });
export const fits = { x: 0, y: 0, clipped: [] };
export { expect };
