<script lang="ts">
  import { getLayout, refresh, watchState, type AppState, type KeyShape } from "./lib/api";
  import KeyMap from "./lib/KeyMap.svelte";
  import { label } from "./lib/keycodes";

  const sections = ["Keys", "Lighting", "Macros", "Screen", "Settings"];
  const layerNames = ["0 Base", "1 Fn", "2", "3"];

  let app = $state.raw<AppState>({ connection: { state: "disconnected" }, snapshot: null });
  let keys = $state.raw<KeyShape[]>([]);
  let layer = $state(0);
  let selected = $state<number | null>(null);

  getLayout().then((k) => (keys = k));
  watchState((s) => (app = s));

  const version = (revision: number) => `${revision >> 8}.${(revision & 0xff).toString(16).padStart(2, "0")}`;

  let snapshot = $derived(app.snapshot);
  let connection = $derived(app.connection);
  let codes = $derived(snapshot?.layers[layer]);
  let selectedKey = $derived(keys.find((k) => k.position === selected));
  let status = $derived.by(() => {
    switch (connection.state) {
      case "disconnected":
        return "Disconnected";
      case "vendorAppRunning":
        return "Close QK Config to continue";
      case "reading":
        return "Reading the keyboard...";
      case "failed":
        return connection.message;
      case "ready":
        return snapshot ? `Connected, firmware ${version(snapshot.revision)}` : "Connected";
    }
  });
</script>

<div class="app">
  <nav aria-label="Sections">
    <h1>QK100</h1>
    {#each sections as section, i}
      <button aria-current={i === 0 ? "page" : undefined} disabled={i > 0} title={i > 0 ? "Not available yet" : undefined}>
        {section}
      </button>
    {/each}
  </nav>

  <main>
    <h2>Keys</h2>
    {#if codes && keys.length}
      <fieldset>
        <legend>Layer</legend>
        {#each layerNames as name, i}
          <label><input type="radio" name="layer" value={i} bind:group={layer} /><span>{name}</span></label>
        {/each}
      </fieldset>
      <KeyMap {keys} {codes} {selected} onselect={(p) => (selected = p)} />
      <p class="detail">
        {#if selectedKey}
          <strong>{selectedKey.name}</strong> on layer {layerNames[layer]}: {label(codes[selectedKey.position])}
        {:else}
          Select a key to see what it does.
        {/if}
      </p>
    {:else}
      <p class="empty">
        {connection.state === "disconnected"
          ? "Plug in the QK100 with its USB cable."
          : "Your keys appear here once the keyboard has been read."}
      </p>
    {/if}
  </main>

  <footer>
    <span class="dot {connection.state}" aria-hidden="true"></span>
    <span role="status">{status}</span>
    {#if snapshot && connection.state !== "ready"}<span class="note">Showing the last read</span>{/if}
    {#if snapshot && !snapshot.writable}<span class="note">View only: this app supports firmware 1.27</span>{/if}
    {#if connection.state === "ready" || connection.state === "failed"}
      <button onclick={refresh}>Read again</button>
    {/if}
  </footer>
</div>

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
    grid-template: 1fr auto / 176px 1fr;
    height: 100vh;
  }
  nav {
    grid-row: 1 / 3;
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
  button {
    font: inherit;
  }
  nav button {
    padding: 8px 12px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--text);
    text-align: left;
  }
  nav button[aria-current] {
    background: var(--hover);
    font-weight: 600;
  }
  nav button:disabled {
    color: var(--muted);
  }
  main {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 20px 28px;
    overflow: auto;
  }
  fieldset {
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
  label {
    position: relative;
    cursor: pointer;
  }
  label input {
    position: absolute;
    opacity: 0;
  }
  label span {
    display: block;
    min-width: 28px;
    padding: 4px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
    text-align: center;
  }
  label input:checked + span {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  label input:focus-visible + span {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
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
  footer button {
    margin-left: auto;
    padding: 4px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--key);
    color: var(--text);
    cursor: pointer;
  }
  footer button:hover {
    background: var(--hover);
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
  .dot.ready {
    background: light-dark(#1b8a4b, #4ccb82);
  }
  .dot.failed,
  .dot.vendorAppRunning {
    background: light-dark(#c4460a, #ff9a62);
  }
</style>
