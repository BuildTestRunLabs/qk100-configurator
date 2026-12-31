<script lang="ts">
  import type { KeyEdit, Options } from "./api";
  import { DATE_ORDER, SETTINGS, SLEEP, TIME_FORMAT, dateOrders, sleepTimes, timeFormats } from "./device";

  interface Props {
    /** Settings bytes with the unsaved changes. */
    now: number[];
    disabled: boolean;
    /** Why the clock cannot be set at the moment, or null. */
    clockBlocked: string | null;
    /** Null until known. */
    options: Options | null;
    onoption: (change: Partial<Options>) => void;
    onedit: (edits: KeyEdit[]) => void;
    onclock: () => void;
  }
  let { now, disabled, clockBlocked, options, onoption, onedit, onclock }: Props = $props();
</script>

{#snippet choice(name: string, position: number, options: string[], tip?: string)}
  <div class="row" role="radiogroup" aria-label={name} aria-describedby={tip}>
    <span class="name" aria-hidden="true">{name}</span>
    {#each options as option, value}
      <label class="chip">
        <input
          type="radio"
          name="setting{position}"
          checked={now[position] === value}
          onchange={() => onedit([{ layer: SETTINGS, position, code: value }])}
        /><span>{option}</span>
      </label>
    {/each}
  </div>
{/snippet}

<fieldset class="rows" {disabled}>
  <legend class="hidden">Date and time</legend>
  {@render choice("Time format", TIME_FORMAT, timeFormats)}
  {@render choice("Date", DATE_ORDER, dateOrders)}
  <div class="row">
    <span class="name">Clock</span>
    <button onclick={onclock} disabled={clockBlocked !== null} title={clockBlocked}>Set to this PC's time</button>
    <label class="tick">
      <input
        type="checkbox"
        checked={options?.keepClock}
        disabled={!options}
        onchange={(event) => onoption({ keepClock: event.currentTarget.checked })}
      />Sync automatically
    </label>
  </div>
  <p class="hint">
    The clock is set at once, without Apply, and the keyboard then shows it. "Sync automatically" does that when the keyboard connects and
    once a day, also in the tray.
  </p>
</fieldset>

<fieldset class="rows" {disabled}>
  <legend class="hidden">Sleep</legend>
  {@render choice("Sleep after", SLEEP, sleepTimes, "sleep-hint")}
  <p class="hint" id="sleep-hint">The keyboard sleeps only over Bluetooth or the wireless receiver, not on the cable.</p>
</fieldset>
