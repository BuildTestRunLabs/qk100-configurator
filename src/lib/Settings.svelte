<script lang="ts">
  import type { KeyEdit } from "./api";
  import { DATE_ORDER, SETTINGS, SLEEP, TIME_FORMAT, dateOrders, sleepTimes, timeFormats } from "./device";

  interface Props {
    /** Settings bytes with the unsaved changes. */
    now: number[];
    disabled: boolean;
    /** Why the clock cannot be set at the moment, or null. */
    clockBlocked: string | null;
    keepClock: boolean;
    onedit: (edits: KeyEdit[]) => void;
    onclock: () => void;
  }
  let { now, disabled, clockBlocked, keepClock = $bindable(), onedit, onclock }: Props = $props();

  const choices = [
    { name: "Sleep after", position: SLEEP, options: sleepTimes },
    { name: "Time format", position: TIME_FORMAT, options: timeFormats },
    { name: "Date", position: DATE_ORDER, options: dateOrders },
  ];
</script>

<fieldset class="rows" {disabled}>
  <legend class="hidden">Settings</legend>
  {#each choices as { name, position, options }}
    <div class="row" role="radiogroup" aria-label={name}>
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
  {/each}
</fieldset>

<fieldset class="rows" {disabled}>
  <legend class="hidden">Clock</legend>
  <div class="row">
    <span class="name">Clock</span>
    <button onclick={onclock} disabled={clockBlocked !== null} title={clockBlocked}>Set to this PC's time</button>
    <label class="keep"><input type="checkbox" bind:checked={keepClock} />Keep it in step</label>
  </div>
</fieldset>

<p class="hint">
  The clock is set at once, without Apply. "Keep it in step" sets it each time the keyboard connects and every hour while this app is
  open.
</p>

<style>
  .keep {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: 10px;
  }
  .keep input {
    accent-color: var(--accent);
  }
</style>
