<script lang="ts">
  import { untrack, type ComponentProps } from "svelte";
  import { fade } from "svelte/transition";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import {
    applyKeys,
    closeWindow,
    dismissUnfinished,
    getFactory,
    getLayout,
    getOptions,
    getUnfinished,
    listBackups,
    loadBackup,
    openBackups,
    pageAlive,
    quit,
    refresh,
    sendPicture,
    setClock,
    setPreferences,
    setStartWithWindows,
    showWindow,
    stopPicture,
    takeNotice,
    watchState,
    watchTray,
    type AppState,
    type BackupInfo,
    type KeyEdit,
    type KeyShape,
    type Options,
    type Snapshot,
  } from "./lib/api";
  import AppOptions from "./lib/AppOptions.svelte";
  import BackupOptions from "./lib/BackupOptions.svelte";
  import Backups from "./lib/Backups.svelte";
  import ChangeBar from "./lib/ChangeBar.svelte";
  import Confirm from "./lib/Confirm.svelte";
  import { EFFECT, LIGHTING, SETTINGS, count, sectionsOf } from "./lib/device";
  import * as draft from "./lib/draft";
  import { closeAction, fillFrom, mediaKeys, mediaMode, needsConfirm, warnings, type MediaMode } from "./lib/guards";
  import { label } from "./lib/keycodes";
  import KeyMap from "./lib/KeyMap.svelte";
  import KeyPicker from "./lib/KeyPicker.svelte";
  import KeyTest from "./lib/KeyTest.svelte";
  import LightBar from "./lib/LightBar.svelte";
  import Screen from "./lib/Screen.svelte";
  import Settings from "./lib/Settings.svelte";

  const pages = [
    { name: "Keys", ready: true },
    { name: "Light bar", ready: true },
    { name: "Macros", ready: false },
    { name: "Screen", ready: true },
    { name: "Settings", ready: true },
  ];
  const mediaOptions: { mode: MediaMode; name: string; about: string }[] = [
    { mode: "off", name: "No media keys", about: "F7 to F12 are normal, with and without Fn." },
    {
      mode: "fn",
      name: "Hold Fn",
      about: "Fn with F7 to F12: previous, play, next, mute, volume down, volume up.",
    },
    {
      mode: "switch",
      name: "Fn + Esc switch",
      about: "Fn + Esc turns F7 to F12 into media keys, and back again. Replaces what is on layer 2.",
    },
  ];
  const layerNames = ["0 Base", "1 Fn", "2", "3"];

  let app = $state.raw<AppState>({ connection: { state: "disconnected" }, snapshot: null });
  let keys = $state.raw<KeyShape[]>([]);
  let factory = $state.raw<number[][]>([]);
  let edits = $state.raw(draft.empty);
  let page = $state("Keys");
  let layer = $state(0);
  let selected = $state<number | null>(null);
  let panel = $state<"key" | "media" | "test" | "restore">("key");
  let test = $state.raw<{ held: ReadonlySet<number>; seen: ReadonlySet<number> }>({ held: new Set(), seen: new Set() });
  let saving = $state(false);
  let options = $state.raw<Options | null>(null);
  /** For the Settings page. */
  let backups = $state.raw<BackupInfo[] | null>(null);
  /** A picture is on its way to the keyboard. */
  let sending = $state(false);
  /** The Screen page stays once opened, with the picture chosen there. */
  let screenOpened = $state(false);
  /** The user closed the window during a save or an upload. */
  let closing = false;
  let settingClock = false;
  /** Changes a save did not finish. */
  let unfinished = $state.raw<KeyEdit[] | null>(null);
  let message = $state.raw<{ text: string; failed: boolean } | null>(null);
  let question = $state.raw<Omit<ComponentProps<typeof Confirm>, "onclose"> | null>(null);

  getLayout().then((k) => (keys = k));
  getFactory().then((f) => (factory = f));
  watchState((s) => {
    // A save changes these keys itself.
    if (!saving && app.snapshot && s.snapshot) edits = draft.rebase(edits, sectionsOf(app.snapshot), sectionsOf(s.snapshot));
    app = s;
  });
  getUnfinished().then((u) => (unfinished = u));
  const firstOptions = getOptions().then((o) => (options = o));
  const showNotice = async () => {
    const text = await takeNotice();
    if (text) message = { text, failed: true };
  };
  showNotice();

  const appWindow = getCurrentWindow();
  appWindow.onCloseRequested(async (event) => {
    event.preventDefault();
    const { tray, closeToTray } = options ?? (await firstOptions);
    if (tray && closeToTray) toTray();
    else exit();
  });
  watchTray((choice) => {
    if (choice === "exit") {
      pageAlive();
      exit();
    } else if (choice === "clock") setClockNow();
    else if (choice === "notice") showNotice();
    else toTray();
  }).then(pageAlive);

  /** Unsaved changes and results still to come live in this page, so it is only let go of without any. */
  function toTray() {
    if (saving || sending || settingClock || changes.length) appWindow.hide();
    else closeWindow();
  }

  function exit() {
    if (sending) {
      showWindow();
      question = {
        title: "Stop sending the picture?",
        lines: ["It will be incomplete on the keyboard."],
        action: "Stop and close",
        onaction: () => {
          // It may have ended while this was open.
          if (!sending) return exit();
          closing = true;
          stopPicture();
        },
      };
      return;
    }
    const action = closeAction(saving, changes.length > 0);
    if (action === "close") return quit();
    if (action === "ask") return askToClose();
    showWindow();
    closing = true;
    message = { text: "Closing once the save is finished", failed: false };
  }

  /** Brings the window back if it cannot be seen, to show something there. */
  async function surface() {
    if (!(await appWindow.isVisible()) || (await appWindow.isMinimized())) showWindow();
  }

  // Good news needs no click. Failures, and the wait before closing, stay.
  $effect(() => {
    if (!message || message.failed || closing) return;
    const timer = setTimeout(() => (message = null), 3500);
    return () => clearTimeout(timer);
  });

  async function setOption(change: Partial<Options>) {
    const before = options!;
    options = { ...before, ...change };
    const { keepClock, closeToTray, minimiseToTray, keepBackups, startWithWindows } = options;
    try {
      if (change.startWithWindows === undefined) await setPreferences({ keepClock, closeToTray, minimiseToTray, keepBackups });
      else await setStartWithWindows(startWithWindows);
    } catch (reason) {
      options = before;
      message = { text: String(reason), failed: true };
    }
  }

  const countBackups = () => listBackups().then((b) => (backups = b));
  $effect(() => {
    if (page === "Settings" && !saving) countBackups();
  });

  function setKeepBackups(keepBackups: number | null) {
    const extra = keepBackups === null ? 0 : backups!.length - keepBackups;
    const set = () => setOption({ keepBackups }).then(countBackups);
    if (extra <= 0) return set();
    question = {
      title: "Delete old backups?",
      lines: [`The ${extra === 1 ? "oldest" : `${extra} oldest`} of ${backups!.length} backups will be deleted now. This cannot be undone.`],
      action: extra === 1 ? "Delete 1 backup" : `Delete ${extra} backups`,
      onaction: set,
    };
  }

  async function openFolder() {
    try {
      await openBackups();
    } catch (reason) {
      message = { text: String(reason), failed: true };
    }
  }

  // A shutdown ends the app without asking, so unsaved changes are also kept on disk.
  let kept: KeyEdit[] = JSON.parse(localStorage.getItem("draft") ?? "[]");
  $effect(() => {
    if (!saved?.every((section) => section.length)) return;
    const now = changes;
    if (!kept.length) return localStorage.setItem("draft", JSON.stringify(now));
    edits = draft.edit(untrack(() => edits), kept, saved);
    kept = [];
    message = { text: "Your unsaved changes from last time are back", failed: false };
  });

  async function setClockNow() {
    settingClock = true;
    try {
      await setClock();
      message = { text: "Clock set", failed: false };
    } catch (reason) {
      message = { text: String(reason), failed: true };
      surface();
    } finally {
      settingClock = false;
    }
    leave();
  }

  /** Returns whether all of the picture arrived. */
  async function send(raw: Uint8Array, done: string) {
    sending = true;
    message = null;
    try {
      await sendPicture(raw);
      message = { text: done, failed: false };
      return true;
    } catch (reason) {
      message = { text: String(reason), failed: true };
      if (!closing) surface();
      return false;
    } finally {
      sending = false;
      if (closing) {
        closing = false;
        exit();
      } else leave();
    }
  }

  /** Lets go of a window that was only hidden until its work was done. */
  async function leave() {
    if (!message?.failed && !(await appWindow.isVisible())) toTray();
  }

  function askToClose(reason?: string) {
    showWindow();
    question = {
      title: "Close without saving?",
      lines: [
        ...(reason ? [reason] : []),
        ...(changes.length ? [`${count(changes) === 1 ? "1 unsaved change" : `${count(changes)} unsaved changes`} will be lost.`] : []),
      ],
      action: "Close without saving",
      onaction: () => {
        localStorage.removeItem("draft");
        quit();
      },
    };
  }

  const version = (revision: number) => `${revision >> 8}.${(revision & 0xff).toString(16).padStart(2, "0")}`;

  let snapshot = $derived(app.snapshot);
  let connection = $derived(app.connection);
  /** Four key layers, lighting, settings. */
  let saved = $derived(snapshot ? sectionsOf(snapshot) : undefined);
  let layers = $derived(saved && draft.view(edits, saved));
  let changes = $derived(saved ? draft.changes(edits, saved) : []);
  let selectedKey = $derived(keys.find((k) => k.position === selected));
  let status = $derived.by(() => {
    switch (connection.state) {
      case "disconnected":
        return "Disconnected";
      case "bluetooth":
        return "Keyboard connected over Bluetooth";
      case "vendorAppRunning":
        return "Close QK Config to continue";
      case "reading":
        return "Reading the keyboard...";
      case "applying":
        return `Saving ${Math.min(connection.done + 1, connection.total)} of ${connection.total}`;
      case "uploading":
        return "Sending the picture";
      case "failed":
        return connection.message;
      case "ready":
        return snapshot ? `Connected, firmware ${version(snapshot.revision)}` : "Connected";
    }
  });
  let blocked = $derived.by(() => {
    if (snapshot && !snapshot.writable) return "This firmware is view only";
    if (sending) return "Wait until the picture is sent";
    switch (connection.state) {
      case "disconnected":
        return "Plug in the keyboard to apply";
      case "bluetooth":
        return "Needs wired mode";
      case "vendorAppRunning":
        return "Close QK Config to apply";
      case "reading":
        return "Wait for the keyboard to be read";
      case "failed":
        return "Read the keyboard again first";
      default:
        return null;
    }
  });

  let clockBlocked = $derived(
    snapshot && !snapshot.writable ? "This firmware is view only" : saving || sending || connection.state !== "ready" ? "The keyboard is not ready" : null,
  );

  let againBlocked = $derived(
    unfinished || changes.some((e) => e.layer === LIGHTING) ? "Select Apply instead" : saving ? "The keyboard is not ready" : blocked,
  );

  function change(list: KeyEdit[]) {
    if (!saved) return;
    const read = saved;
    // Lighting and settings are read a moment after the keys.
    edits = draft.edit(edits, list.filter((e) => read[e.layer].length), read);
    message = null;
  }

  function pick(code: number) {
    if (selected === null) return;
    const use = [{ layer, position: selected, code }];
    if (!needsConfirm(code)) return change(use);
    question = {
      title: `Use "${label(code)}"?`,
      lines: [
        code === 0xf8
          ? "Holding this key puts the keyboard back to factory settings."
          : "This key can disconnect the keyboard from this PC.",
      ],
      action: "Use it",
      onaction: () => change(use),
    };
  }

  function reset(position: number) {
    if (factory.length) change([{ layer, position, code: factory[layer][position] }]);
  }

  function show(name: string) {
    page = name;
    screenOpened ||= name === "Screen";
    if (panel === "test") toggle("test");
  }

  function toggle(name: "media" | "test" | "restore") {
    panel = panel === name ? "key" : name;
    test = { held: new Set(), seen: new Set() };
    // The test shows what the keyboard sends now, on the base layer.
    if (panel === "test") layer = 0;
  }

  function chooseMedia(mode: MediaMode) {
    change(mediaKeys(mode, layers!, factory));
    layer = 1;
  }

  function restore(list: KeyEdit[]) {
    change(list);
    if (!changes.length) message = { text: "The keyboard already has all of this.", failed: false };
  }

  async function restoreBackup(file: string) {
    try {
      restore(fillFrom(await loadBackup(file)));
    } catch (reason) {
      message = { text: String(reason), failed: true };
    }
  }

  function discard() {
    if (saved) edits = draft.discard(edits, saved);
  }

  function forget() {
    unfinished = null;
    dismissUnfinished();
  }

  function apply() {
    const risks = warnings(layers!, saved);
    if (!risks.length) return void save();
    question = {
      title: "Apply these changes?",
      lines: [...risks, "You can still use the mouse to change this back."],
      action: "Apply anyway",
      onaction: () => void save(),
    };
  }

  function withEdits(s: Snapshot, list: KeyEdit[]): Snapshot {
    const now = draft.put(sectionsOf(s), list);
    return { ...s, layers: now.slice(0, 4), lighting: s.lighting && now[LIGHTING], lightingSaved: s.lightingSaved || list.some((e) => e.layer === LIGHTING), settings: s.settings && now[SETTINGS] };
  }

  /** Lighting that is asked for is written even if it is the same. */
  const sendAgain = () => save([{ layer: LIGHTING, position: EFFECT, code: saved![LIGHTING][EFFECT] }]);

  async function save(sent = changes) {
    if (saving || blocked || (!sent.length && !unfinished)) return;
    saving = true;
    message = null;
    try {
      await applyKeys(sent);
      // The keyboard's own report can arrive after this.
      if (app.snapshot) app = { ...app, snapshot: withEdits(app.snapshot, sent) };
      unfinished = null;
      message = { text: "Saved to the keyboard", failed: false };
    } catch (reason) {
      message = { text: String(reason), failed: true };
      surface();
      unfinished = await getUnfinished();
    } finally {
      saving = false;
    }
    if (!closing) return leave();
    closing = false;
    if (changes.length || message?.failed) askToClose(message?.failed ? message.text : undefined);
    else quit();
  }

  function shortcut(event: KeyboardEvent) {
    // Reloading the page would drop the draft.
    if (event.key === "F5" || (event.ctrlKey && event.key.toLowerCase() === "r")) return event.preventDefault();
    // Text boxes have their own undo, and pop-ups come first.
    if (!event.ctrlKey || event.altKey || question || (event.target instanceof HTMLInputElement && event.target.type === "search")) return;
    const name = event.key.toLowerCase();
    if (name === "z" && !event.shiftKey) edits = draft.undo(edits);
    else if (name === "y" || name === "z") edits = draft.redo(edits);
    else return;
    event.preventDefault();
  }
</script>

<svelte:window
  onkeydown={shortcut}
  oncontextmenu={(event) => {
    // The browser menu has Reload in it. Text boxes keep theirs for pasting.
    if (!(event.target instanceof HTMLInputElement)) event.preventDefault();
  }}
/>

<div class="app">
  <nav aria-label="Sections">
    <h1>QK100</h1>
    {#each pages as { name, ready }}
      <button aria-current={page === name ? "page" : undefined} disabled={!ready} title={ready ? undefined : "Not available yet"} onclick={() => show(name)}>
        {name}
      </button>
    {/each}
    {#if connection.state === "bluetooth" && connection.battery !== null}
      <p class="battery">
        <svg viewBox="0 0 30 16" aria-hidden="true">
          <rect class="case" x="1" y="1" width="25" height="14" rx="3.5" />
          <path d="M28 5.5v5" />
          <rect class="room" x="3.5" y="3.5" width="20" height="9" />
          <rect class="level" x="3.5" y="3.5" width={connection.battery / 5} height="9" rx="1.5" />
        </svg>
        <span><span class="hidden">Battery</span> {connection.battery}%</span>
      </p>
    {/if}
  </nav>

  <main class={{ scroll: page === "Screen" }}>
    {#if saved && screenOpened}
      <div hidden={page !== "Screen"}>
        <Screen visible={page === "Screen"} blocked={clockBlocked} onsend={send} onask={(q) => (question = q)} onproblem={(text) => (message = text ? { text, failed: true } : null)} />
      </div>
    {/if}
    {#if saved && page === "Screen"}
      <!-- Shown above. -->
    {:else if layers && saved && page !== "Keys"}
      {const part = $derived(page === "Settings" ? SETTINGS : LIGHTING)}
      <h2>{page}</h2>
      {#if !saved[part].length}
        <p class="empty">
          {connection.state === "failed"
            ? "Not read yet. Select Read again."
            : connection.state === "reading" || connection.state === "ready"
              ? "Reading the keyboard..."
              : "Not read yet. It appears here once the keyboard is connected."}
        </p>
      {:else if part === LIGHTING}
        <LightBar
          now={layers[part]}
          saved={saved[part]}
          everSaved={!!snapshot?.lightingSaved}
          disabled={!snapshot?.writable}
          {againBlocked}
          onedit={change}
          onagain={sendAgain}
        />
      {:else}
        <Settings now={layers[part]} disabled={!snapshot?.writable} {clockBlocked} {options} onoption={setOption} onedit={change} onclock={setClockNow} />
      {/if}
    {:else if layers && saved && keys.length}
      <header>
        <h2>Keys</h2>
        <fieldset disabled={panel === "test"}>
          <legend>Layer</legend>
          {#each layerNames as name, i}
            <label class="chip"><input type="radio" name="layer" value={i} bind:group={layer} /><span>{name}</span></label>
          {/each}
        </fieldset>
        <div class="tools">
          <button aria-pressed={panel === "media"} onclick={() => toggle("media")}>Media keys</button>
          <button aria-pressed={panel === "test"} onclick={() => toggle("test")}>Key test</button>
          <button aria-pressed={panel === "restore"} onclick={() => toggle("restore")}>Restore</button>
        </div>
      </header>
      <div class="map">
        <KeyMap
          {keys}
          codes={panel === "test" ? saved[0] : layers[layer]}
          test={panel === "test" ? test : null}
          saved={saved[layer]}
          {selected}
          onselect={(p) => {
            selected = p;
            panel = "key";
          }}
          onreset={(p) => panel !== "test" && reset(p)}
        />
      </div>
      {#if panel === "media"}
        <fieldset class="cards">
          <legend class="hidden">Media keys</legend>
          {#each mediaOptions as { mode, name, about }}
            {const chosen = $derived(mediaMode(layers) === mode)}
            {const current = $derived(mediaMode(saved) === mode)}
            <label class={["card", { chosen }]}>
              <input type="radio" name="media" checked={chosen} disabled={!factory.length} onchange={() => chooseMedia(mode)} aria-label={name} aria-describedby="about-{mode} state-{mode}" />
              <strong>{name}</strong>
              <span id="about-{mode}">{about}</span>
              {#if current}<em id="state-{mode}">On the keyboard now</em>{:else if chosen}<em id="state-{mode}">Not applied yet</em>{/if}
            </label>
          {/each}
        </fieldset>
      {:else if panel === "restore"}
        <Backups {saving} ready={!!snapshot?.settings} onfactory={() => restore(fillFrom(factory))} onbackup={restoreBackup} />
      {:else if panel === "test"}
        <KeyTest
          codes={keys.map((k) => saved[0][k.position]).filter((c) => c !== 0xe6)}
          {...test}
          onchange={(held, seen) => (test = { held, seen })}
          onstop={() => (panel = "key")}
        />
      {:else if selectedKey}
        <KeyPicker
          key={selectedKey.name}
          {layer}
          layerName={layerNames[layer]}
          code={layers[layer][selectedKey.position]}
          onpick={pick}
          onreset={() => reset(selectedKey.position)}
        />
      {:else}
        <p class="detail">Select a key to change it.</p>
      {/if}
    {:else}
      <h2>{page}</h2>
      <p class="empty">
        {connection.state === "disconnected"
          ? "Plug in the QK100 with its USB cable, and set it to wired mode."
          : connection.state === "bluetooth"
          ? "The QK100 is connected over Bluetooth. To change it, plug in its USB cable and set the keyboard to wired mode."
          : "Your keys appear here once the keyboard has been read."}
      </p>
    {/if}
    {#if page === "Settings" && options}
      <BackupOptions
        {backups}
        keep={options.keepBackups}
        asking={question !== null}
        disabled={saving || unfinished !== null}
        onkeep={setKeepBackups}
        onopen={openFolder}
      />
      <AppOptions {options} onoption={setOption} />
    {/if}
  </main>

  <div class="notices">
    {#if unfinished && saved}
      <div class="message" role="status">
        <span>The last save did not finish. Choose what you want, then select Apply.</span>
        <button disabled={saving || !snapshot?.settings} onclick={() => change(unfinished!)}>Use my changes</button>
        <button disabled={saving} onclick={discard}>Use what was there before</button>
        <button disabled={saving} onclick={forget}>Keep it as it is</button>
      </div>
    {/if}
    {#if message}
      <p class={["message", { failed: message.failed }]} role={message.failed ? "alert" : "status"} out:fade={{ duration: 300 }}>
        <span>{message.text}</span>
        {#if message.failed}<button onclick={() => (message = null)}>Dismiss</button>{/if}
      </p>
    {/if}
  </div>

  <footer>
    <span class="dot {connection.state}" aria-hidden="true"></span>
    <span role="status">{status}</span>
    {#if snapshot && connection.state === "bluetooth"}{#if !changes.length}<span class="note">View only until wired</span>{/if}
    {:else if snapshot && connection.state !== "ready" && connection.state !== "applying" && connection.state !== "uploading"}<span class="note">Showing the last read</span>{/if}
    {#if snapshot && !snapshot.writable}<span class="note">View only: this app supports firmware 1.27</span>{/if}
    {#if connection.state === "uploading"}
      {const { done, total } = $derived(connection)}
      <progress max={total} value={done} aria-label="Sending the picture"></progress>
      <span aria-hidden="true">{Math.floor((100 * done) / total)}%</span>
      <button onclick={stopPicture}>Stop</button>
    {/if}
    {#if connection.state === "ready" || connection.state === "failed"}
      <button onclick={refresh} disabled={saving || sending}>Read again</button>
    {/if}
    {#if snapshot}
      <ChangeBar
        count={count(changes)}
        unfinished={unfinished !== null}
        {blocked}
        {saving}
        canUndo={draft.canUndo(edits)}
        canRedo={draft.canRedo(edits)}
        onundo={() => (edits = draft.undo(edits))}
        onredo={() => (edits = draft.redo(edits))}
        ondiscard={discard}
        onapply={apply}
      />
    {/if}
  </footer>
</div>

{#each question ? [question] : [] as asked (asked)}
  <!-- The close event arrives late, when a newer question may be open. -->
  <Confirm {...asked} onclose={() => question === asked && (question = null)} />
{/each}

<style>
  :global(:root) {
    color-scheme: light dark;
    --bg: light-dark(#f4f5f7, #17181b);
    --panel: light-dark(#ffffff, #1f2125);
    --key: light-dark(#ffffff, #2b2e34);
    --hover: light-dark(#e8effc, #383c45);
    --line: light-dark(#c9cdd5, #43474f);
    --text: light-dark(#1a1c20, #eceef2);
    --muted: light-dark(#5a606b, #a5abb7);
    --accent: light-dark(#1f5fd0, #8db4ff);
    --on-accent: light-dark(#ffffff, #10131a);
    font: 15px/1.5 "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
    background: var(--bg);
    color: var(--text);
  }
  :global(body) {
    margin: 0;
  }
  :global(:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .app {
    display: grid;
    grid-template: minmax(0, 1fr) auto auto / 176px minmax(0, 1fr);
    height: 100vh;
  }
  nav {
    grid-row: 1 / 4;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 20px 12px;
    background: var(--panel);
    border-right: 1px solid var(--line);
  }
  h1 {
    margin: 0 12px 16px;
    font-size: 20px;
  }
  h2 {
    margin: 0;
    font-size: 22px;
  }
  :global(button) {
    padding: 5px 13px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--key);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  :global(button:hover:enabled) {
    background: var(--hover);
  }
  :global(button:disabled) {
    color: var(--muted);
    cursor: default;
  }
  :global(button.primary:enabled) {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .tools {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }
  .tools button[aria-pressed="true"] {
    border-color: var(--accent);
  }
  header {
    display: flex;
    align-items: center;
    gap: 22px;
  }
  nav button {
    padding: 8px 12px;
    border: 0;
    background: none;
    text-align: left;
  }
  nav button[aria-current] {
    background: var(--hover);
    font-weight: 600;
  }
  nav button:disabled {
    color: var(--muted);
  }
  .battery {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: auto 12px 0;
  }
  .battery svg {
    width: 30px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  .battery .room {
    stroke: none;
  }
  .battery .level {
    fill: currentColor;
    stroke: none;
  }
  main {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    padding: 16px 28px;
  }
  /* The library can be long. */
  .scroll {
    position: relative;
    overflow-y: auto;
  }
  /* Leaves room for the panel below at any window shape. */
  .map {
    width: 100%;
    max-width: calc((100vh - 400px) * 891 / 282);
  }
  :global(fieldset) {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    float: left;
    margin-right: 6px;
    padding: 0;
    color: var(--muted);
  }
  :global(.hidden) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  :global(.chip) {
    position: relative;
    cursor: pointer;
  }
  :global(.chip input) {
    position: absolute;
    opacity: 0;
  }
  :global(.chip span) {
    display: block;
    min-width: 28px;
    padding: 3px 13px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
    text-align: center;
  }
  :global(.chip input:checked + span) {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  :global(.chip input:focus-visible + span) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  :global(.cards) {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    align-items: stretch;
    gap: 12px;
  }
  :global(.card) {
    display: grid;
    grid-template-columns: auto 1fr;
    align-content: start;
    gap: 4px 10px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    cursor: pointer;
  }
  :global(.card.chosen) {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  :global(.card input) {
    accent-color: var(--accent);
  }
  :global(.card span),
  :global(.card em) {
    grid-column: 2;
  }
  :global(.card em) {
    font-style: normal;
    font-weight: 600;
  }
  :global(.rows) {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 14px;
    padding: 18px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
  }
  :global(.row) {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 34px;
  }
  :global(.row .name) {
    width: 110px;
    color: var(--muted);
  }
  :global(.tick) {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: 10px;
  }
  :global(.tick input) {
    accent-color: var(--accent);
  }
  :global(.name + .tick) {
    margin-left: 0;
  }
  :global(.hint) {
    max-width: 75ch;
    margin: 0;
    color: var(--muted);
  }
  :global(.rows .hint) {
    margin-top: -6px;
  }
  .message {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 6px 28px;
    border-top: 1px solid var(--line);
    background: var(--hover);
  }
  .message span {
    flex: 1;
  }
  .message.failed {
    border-top: 2px solid light-dark(#c4460a, #ff9a62);
  }
  .detail {
    margin: 0;
    padding: 14px 18px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
  }
  .empty {
    margin: auto;
    color: var(--muted);
    font-size: 18px;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 34px;
    padding: 8px 28px;
    border-top: 1px solid var(--line);
    background: var(--panel);
  }
  .note {
    color: var(--muted);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: light-dark(#8a8f99, #7d838f);
  }
  progress {
    width: 160px;
    accent-color: var(--accent);
  }
  .dot.uploading,
  .dot.ready,
  .dot.applying {
    background: light-dark(#1b8a4b, #4ccb82);
  }
  .dot.failed,
  .dot.vendorAppRunning {
    background: light-dark(#c4460a, #ff9a62);
  }
</style>
