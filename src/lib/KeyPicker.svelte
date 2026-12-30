<script lang="ts">
  import { groups, label, legend } from "./keycodes";

  interface Props {
    /** Name of the key being changed, for example "F12". */
    key: string;
    layer: number;
    layerName: string;
    code: number;
    onpick: (code: number) => void;
    onreset: () => void;
  }
  let { key, layer, layerName, code, onpick, onreset }: Props = $props();

  const SAME_AS_BELOW = 0x03;
  let search = $state("");
  let group = $state(groups[0].name);

  let query = $derived(search.trim().toLowerCase());
  let codes = $derived(
    query
      ? groups.flatMap((g) => g.codes.filter((c) => `${label(c)} ${legend(c)} ${g.name}`.toLowerCase().includes(query)))
      : groups.find((g) => g.name === group)!.codes,
  );
</script>

<section aria-label="Change key">
  <div class="row">
    <p><strong>{key}</strong> on layer {layerName}: {label(code)}</p>
    <input type="search" aria-label="Search functions" placeholder="Search functions" bind:value={search} />
    {#if layer > 0}<button onclick={() => onpick(SAME_AS_BELOW)}>Same as below</button>{/if}
    <button onclick={onreset}>Reset key</button>
  </div>
  <fieldset disabled={query !== ""}>
    <legend class="hidden">Function group</legend>
    {#each groups as g}
      <label class="chip"><input type="radio" name="group" value={g.name} bind:group /><span>{g.name}</span></label>
    {/each}
  </fieldset>
  <div class="list" role="group" aria-label="Functions">
    {#each codes as c (c)}
      <button aria-pressed={c === code} onclick={() => onpick(c)}>{label(c)}</button>
    {:else}
      <p>Nothing found for "{search.trim()}"</p>
    {/each}
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    flex: 1;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .row p {
    flex: 1;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  input[type="search"] {
    width: 220px;
    padding: 5px 10px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
    color: var(--text);
    font: inherit;
  }
  input::placeholder {
    color: var(--muted);
    opacity: 1;
  }
  .list {
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 6px;
    flex: 1;
    min-height: 0;
    padding: 3px;
    overflow-y: auto;
  }
  .list button[aria-pressed="true"] {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
