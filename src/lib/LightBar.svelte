<script lang="ts">
  import type { KeyEdit } from "./api";
  import { BRIGHTNESS, EFFECT, LIGHTING, MANY, SPEED, colourEdits, colourOf, effects } from "./device";

  interface Props {
    /** Lighting bytes with the unsaved changes, and as saved. */
    now: number[];
    saved: number[];
    /** Whether a PC ever saved the lighting. */
    everSaved: boolean;
    disabled: boolean;
    /** Why the saved look cannot be sent again now, or null. */
    againBlocked: string | null;
    onedit: (edits: KeyEdit[]) => void;
    onagain: () => void;
  }
  let { now, saved, everSaved, disabled, againBlocked, onedit, onagain }: Props = $props();

  let effect = $derived(effects.find((e) => e.value === now[EFFECT]));
  /** 0 for one colour, 1 for many. The choice counts only where the effect can do both. */
  let many = $derived(effect?.colour && effect.many ? now[MANY] : effect?.many ? 1 : 0);
  const set = (position: number, code: number) => onedit([{ layer: LIGHTING, position, code }]);
</script>

<fieldset class="cards" {disabled}>
  <legend class="hidden">Effect</legend>
  {#each effects as { value, name, about }}
    {const chosen = $derived(now[EFFECT] === value)}
    <label class={["card", { chosen }]}>
      <input type="radio" name="effect" checked={chosen} onchange={() => set(EFFECT, value)} aria-label={name} aria-describedby="about-{value} state-{value}" />
      <strong>{name}</strong>
      <span id="about-{value}">{about}</span>
      {#if saved[EFFECT] === value}
        {#if everSaved}<em id="state-{value}">Last saved from a PC</em>{/if}
      {:else if chosen}<em id="state-{value}">Not applied yet</em>{/if}
    </label>
  {/each}
</fieldset>

<fieldset class="rows" {disabled}>
  <legend class="hidden">Look</legend>
  {#if effect && effect.value !== 6}
    <div class="row" role="radiogroup" aria-label="Colours">
      <span class="name" aria-hidden="true">Colours</span>
      {#each effect.many ? ["One colour", "Many colours"] : ["One colour"] as name, value}
        {const can = $derived(value ? effect.many : effect.colour)}
        <label class="chip" title={can ? undefined : `The keyboard cannot show ${effect.name} this way`}>
          <input type="radio" name="many" disabled={!can} checked={many === value} onchange={() => set(MANY, value)} /><span>{name}</span>
        </label>
      {/each}
    </div>
    {#if many === 0}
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
  {/if}
  <div class="row">
    <span class="name" aria-hidden="true">Saved look</span>
    <button disabled={againBlocked !== null} title={againBlocked} onclick={onagain}>Send again</button>
  </div>
  <p class="hint">
    Changes made with the keyboard's own keys do not appear here, and Apply replaces them. "Send again" brings the saved look back. The keyboard stores one chosen colour; "Many
    colours" is its own fixed set. The white Caps Lock and Num Lock lights cover their side of the bar and follow its brightness. Their
    colour is fixed in the keyboard.
  </p>
</fieldset>

{#snippet slider(name: string, position: number)}
  <label class="row">
    <span class="name">{name}</span>
    <input type="range" min="1" max="5" value={now[position]} onchange={(e) => set(position, e.currentTarget.valueAsNumber)} />
  </label>
{/snippet}

<style>
  .chip input:disabled + span {
    border-style: dashed;
    color: var(--muted);
    cursor: default;
  }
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
