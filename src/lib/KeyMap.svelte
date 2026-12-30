<script lang="ts">
  import type { KeyShape } from "./api";
  import { label, legend } from "./keycodes";

  interface Props {
    keys: KeyShape[];
    codes: number[];
    /** Codes on the keyboard, to mark what is not saved yet. */
    saved: number[];
    selected: number | null;
    /** Codes pressed now and earlier, during a key test. */
    test: { held: ReadonlySet<number>; seen: ReadonlySet<number> } | null;
    onselect: (position: number) => void;
    onreset: (position: number) => void;
  }
  let { keys, codes, saved, selected, test, onselect, onreset }: Props = $props();

  const WIDTH = 891;
  const HEIGHT = 282;
  const across = (n: number) => `${(n / WIDTH) * 100}%`;
  const down = (n: number) => `${(n / HEIGHT) * 100}%`;

  // One key is in the tab order; arrows move between keys.
  let current = $state<number | null>(null);
  const buttons: Record<number, HTMLButtonElement | null> = $state({});

  const directions: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  };

  function move(event: KeyboardEvent, from: KeyShape) {
    if (event.key === "Delete") return onreset(from.position);
    const direction = directions[event.key];
    if (!direction) return;
    event.preventDefault();
    const [dx, dy] = direction;
    let best: KeyShape | undefined;
    let bestCost = Infinity;
    for (const key of keys) {
      const x = key.x + key.w / 2 - (from.x + from.w / 2);
      const y = key.y + key.h / 2 - (from.y + from.h / 2);
      const ahead = x * dx + y * dy;
      // Sideways distance costs more, so movement stays in the row or column.
      const cost = ahead + 3 * Math.abs(x * dy + y * dx);
      if (ahead > 15 && cost < bestCost) [best, bestCost] = [key, cost];
    }
    if (best) buttons[best.position]?.focus();
  }
</script>

<div class="board" role="group" aria-label="Keys">
  {#each keys as key, i (key.position)}
    {let changed = $derived(codes[key.position] !== saved[key.position])}
    {let held = $derived(!!test?.held.has(codes[key.position]))}
    {let seen = $derived(!held && !!test?.seen.has(codes[key.position]))}
    <button
      bind:this={buttons[key.position]}
      data-key
      style:left={across(key.x)}
      style:top={down(key.y)}
      style:width={across(key.w)}
      style:height={down(key.h)}
      tabindex={(current === null ? i === 0 : current === key.position) ? 0 : -1}
      class={{ changed, held, seen }}
      aria-label={`${key.name}, ${label(codes[key.position])}${changed ? ", changed" : ""}${held ? ", pressed" : seen ? ", tested" : ""}`}
      aria-pressed={!test && selected === key.position}
      title={label(codes[key.position])}
      onfocus={() => (current = key.position)}
      onkeydown={(event) => move(event, key)}
      onclick={() => onselect(key.position)}
      oncontextmenu={(event) => {
        event.preventDefault();
        onreset(key.position);
      }}
    >
      {#each legend(codes[key.position]).split(" ") as word}<span class={{ long: word.length > 4 }}>{word}</span>{" "}{/each}
    </button>
  {/each}
</div>

<style>
  .board {
    position: relative;
    container-type: inline-size;
    width: 100%;
    aspect-ratio: 891 / 282;
  }
  button {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid var(--line);
    border-bottom-width: 3px;
    border-radius: 0.7cqw;
    background: var(--key);
    color: var(--text);
    font-family: inherit;
    font-size: 1.45cqw;
    font-weight: 500;
    line-height: 1.15;
    cursor: pointer;
  }
  /* A folded corner, so the mark does not depend on colour alone. */
  .changed::after {
    content: "";
    position: absolute;
    top: 0;
    right: 0;
    border: 0.55cqw solid;
    border-color: var(--accent) var(--accent) transparent transparent;
    border-top-right-radius: 0.5cqw;
  }
  button.changed[aria-pressed="true"]::after {
    border-color: var(--on-accent) var(--on-accent) transparent transparent;
  }
  .long {
    font-size: 1.15cqw;
  }
  button:hover {
    background: var(--hover);
  }
  .seen {
    border-color: var(--accent);
    border-style: dashed;
  }
  .held,
  button[aria-pressed="true"]:enabled {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
