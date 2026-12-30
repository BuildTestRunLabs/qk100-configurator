<script lang="ts">
  import type { KeyEdit } from "./api";
  import { BRIGHTNESS, EFFECT, LIGHTING, MANY, SPEED, colourEdits, colourOf, effects } from "./device";

  interface Props {
    /** Lighting bytes with the unsaved changes, and as saved. */
    now: number[];
    saved: number[];
    disabled: boolean;
    onedit: (edits: KeyEdit[]) => void;
  }
  let { now, saved, disabled, onedit }: Props = $props();

  let effect = $derived(effects.find((e) => e.value === now[EFFECT]));
  const set = (position: number, code: number) => onedit([{ layer: LIGHTING, position, code }]);
</script>

<fieldset class="cards" {disabled}>
  <legend class="hidden">Effect</legend>
  {#each effects as { value, name, about }}
    {const chosen = $derived(now[EFFECT] === value)}
    <label class={["card", { chosen }]}>
      <input type="radio" name="effect" checked={chosen} onchange={() => set(EFFECT, value)} aria-label={name} />
      <strong>{name}</strong>
      <span>{about}</span>
      {#if saved[EFFECT] === value}<em>Last saved from a PC</em>{:else if chosen}<em>Not applied yet</em>{/if}
    </label>
  {/each}
</fieldset>

{#if effect && effect.value !== 6}
  <fieldset class="rows" {disabled}>
    <legend class="hidden">Look</legend>
    {#if effect.many}
      <div class="row" role="radiogroup" aria-label="Colours">
        <span class="name" aria-hidden="true">Colours</span>
        {#each ["One colour", "Many colours"] as name, value}
          <label class="chip">
            <input type="radio" name="many" checked={now[MANY] === value} onchange={() => set(MANY, value)} /><span>{name}</span>
          </label>
        {/each}
      </div>
    {/if}
    {#if effect.colour && !(effect.many && now[MANY] === 1)}
      <label class="row">
        <span class="name">Colour</span>
        <input type="color" value={colourOf(now)} onchange={(e) => onedit(colourEdits(e.currentTarget.value))} />
      </label>
    {/if}
    {@render slider("Brightness", BRIGHTNESS)}
    {#if effect.speed}{@render slider("Speed", SPEED)}{/if}
    {#if effect.name === "Scan"}
      <p class="hint">
        A PC can only start it as a rainbow. For one of the keyboard's built-in colours, apply it, then press Light Clr+ or Light
        Clr- on the keyboard: Fn+V and Fn+B unless you changed them.
      </p>
    {/if}
  </fieldset>
{/if}

<p class="hint">
  Changes made with the keyboard's own keys do not appear here, and Apply replaces them. The white Caps Lock and
  Num Lock lights cover their side of the bar and follow its brightness. Their colour is fixed in the keyboard.
</p>

{#snippet slider(name: string, position: number)}
  <label class="row">
    <span class="name">{name}</span>
    <input type="range" min="1" max="5" value={now[position]} onchange={(e) => set(position, e.currentTarget.valueAsNumber)} />
  </label>
{/snippet}

<style>
  input[type="range"] {
    width: 240px;
    accent-color: var(--accent);
  }
  input[type="color"] {
    width: 64px;
    height: 32px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--key);
  }
</style>
