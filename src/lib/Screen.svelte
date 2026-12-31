<script lang="ts">
  import { animations, make } from "./animations";
  import { keptPicture, type Kept } from "./api";
  import { FASTEST, HEIGHT, SLOWEST, WIDTH, area, duration, fromPixels, limits, load, pace, pack, shorten, toPixels, type Loaded, type Shortening } from "./picture";

  interface Props {
    /** Whether the page is the one on show. */
    visible: boolean;
    /** Why nothing can be sent now, or null. */
    blocked: string | null;
    /** Resolves once the upload has ended, well or not. */
    onsend: (raw: Uint8Array) => Promise<boolean>;
    onproblem: (text: string) => void;
  }
  let { visible, blocked, onsend, onproblem }: Props = $props();

  /** A picture chosen here, and how it is to be shown. */
  interface Choice {
    name: string;
    loaded: Loaded;
    size: "fit" | "fill";
    /** 0 to 100. */
    position: number;
    how: Shortening;
    /** Milliseconds a frame. Null: as in the file. */
    speed: number | null;
    sent: boolean;
  }

  let slot = $state(0);
  let choices = $state.raw<(Choice | null)[]>([null, null]);
  let kept = $state.raw<(Kept | null)[]>([null, null]);
  let playing = $state(!matchMedia("(prefers-reduced-motion: reduce)").matches);
  /** A file is being opened, or a picture packed. */
  let working = $state(false);
  let canvas = $state<HTMLCanvasElement>();
  let input: HTMLInputElement;
  let at = 0;

  const refreshKept = (n: number) => keptPicture(n).then((k) => (kept = kept.with(n, k)));
  refreshKept(0);
  refreshKept(1);

  let choice = $derived(choices[slot]);
  let last = $derived(kept[slot]);
  let frames = $derived(choice ? shorten(choice.loaded.frames.length, limits[slot], choice.how) : []);
  let speed = $derived(choice ? (choice.speed ?? pace(choice.loaded.delays, frames, choice.how)) : 0);
  /** What the preview plays: the choice, or else the picture last sent. */
  let view = $derived.by(() => {
    if (choice) {
      const current = choice;
      return { count: frames.length, delay: speed, paint: (g: Context, i: number) => paint(g, current, frames[i]) };
    }
    if (!last) return null;
    const { raw } = last;
    const count = raw[1];
    const start = (i: number) => 2 + count + i * 2 * WIDTH * HEIGHT;
    return {
      count,
      delay: raw[2] * 2,
      paint: (g: Context, i: number) => g.putImageData(new ImageData(fromPixels(raw.subarray(start(i), start(i + 1))), WIDTH), 0, 0),
    };
  });
  let status = $derived(
    last && !last.whole
      ? "The picture on the keyboard is incomplete. Send it again."
      : choice && !choice.sent
        ? "Not sent yet"
        : last
          ? "Last sent from this PC"
          : "Nothing sent from this PC yet",
  );

  type Context = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

  function paint(g: Context, { loaded, size, position }: Choice, frame: number) {
    const { x, y, w, h } = area(loaded.width, loaded.height, size, position / 100);
    g.fillStyle = "#000";
    g.fillRect(0, 0, WIDTH, HEIGHT);
    g.imageSmoothingQuality = "high";
    g.drawImage(loaded.frames[frame], x, y, w, h);
  }

  $effect(() => {
    const g = canvas?.getContext("2d");
    if (!view || !g || !visible) return;
    const { count, delay, paint } = view;
    at %= count;
    paint(g, at);
    if (!playing || count < 2) return;
    const timer = setInterval(() => paint(g, (at = (at + 1) % count)), delay);
    return () => clearInterval(timer);
  });

  async function choose(name: string, open: () => Promise<Loaded>) {
    const target = slot;
    working = true;
    try {
      const loaded = await open();
      const before = choices[target];
      at = 0;
      choices = choices.with(target, { name, loaded, size: "fill", position: 50, how: "even", speed: null, sent: false });
      before?.loaded.frames.forEach((f) => f.close());
    } catch (reason) {
      onproblem((reason as Error).message);
    } finally {
      working = false;
    }
  }

  function edit(change: Partial<Choice>) {
    choices = choices.with(slot, { ...choice!, sent: false, ...change });
  }

  async function send() {
    const target = slot;
    const current = choice;
    working = true;
    let raw: Uint8Array;
    try {
      raw = current ? await packed(target, current) : last!.raw;
    } finally {
      working = false;
    }
    const done = await onsend(raw);
    await refreshKept(target);
    // It may have been changed meanwhile.
    if (done && current && choices[target] === current) choices = choices.with(target, { ...current, sent: true });
  }

  async function packed(target: number, current: Choice) {
    const kept = frames;
    const delays = kept.map(() => speed);
    const g = new OffscreenCanvas(WIDTH, HEIGHT).getContext("2d", { willReadFrequently: true })!;
    const pixels: Uint8Array[] = [];
    for (const frame of kept) {
      paint(g, current, frame);
      pixels.push(toPixels(g.getImageData(0, 0, WIDTH, HEIGHT).data));
      // Lets the page answer clicks in between.
      if (pixels.length % 16 === 0) await new Promise((next) => setTimeout(next));
    }
    return pack(target, delays, pixels);
  }

  const some = (n: number) => (n === 1 ? "1 frame" : `${n} frames`);
</script>

{#snippet chips(name: string, group: string, options: [string, string][], value: string, onchange: (value: string) => void)}
  <div class="row" role="radiogroup" aria-label={name}>
    <span class="name" aria-hidden="true">{name}</span>
    {#each options as [option, label]}
      <label class="chip"><input type="radio" name={group} checked={value === option} onchange={() => onchange(option)} /><span>{label}</span></label>
    {/each}
  </div>
{/snippet}

<header>
  <h2>Screen</h2>
  <fieldset>
    <legend class="hidden">Picture on the keyboard</legend>
    {#each limits as _, i}
      <label class="chip"><input type="radio" name="slot" value={i} bind:group={slot} /><span>Picture {i + 1}</span></label>
    {/each}
  </fieldset>
</header>

<div class="columns">
  <div class="preview">
    {#if view}
      <div role="img" aria-label="Preview of Picture {slot + 1}"><canvas bind:this={canvas} width={WIDTH} height={HEIGHT}></canvas></div>
      {#if view.count > 1}<button onclick={() => (playing = !playing)}>{playing ? "Pause" : "Play"}</button>{/if}
    {:else}
      <div class="blank">No preview</div>
    {/if}
  </div>

  <div class="rows">
    <div class="row">
      <span class="name">New picture</span>
      <input bind:this={input} type="file" hidden accept="image/gif,image/png,image/jpeg" onchange={() => {
          const file = input.files?.[0];
          if (file) choose(file.name, () => load(file));
          // The same file can be chosen again.
          input.value = "";
        }} />
      <button disabled={working} onclick={() => input.click()}>Choose a file</button>
      {#each animations as animation}
        <button disabled={working} onclick={() => choose(animation.name, () => make(animation))}>{animation.name}</button>
      {/each}
    </div>
    {#if choice}
      {const { loaded } = $derived(choice)}
      {const room = $derived(area(loaded.width, loaded.height, choice.size, 0))}
      <p class="chosen">
        {choice.name}, {frames.length < loaded.frames.length ? `${frames.length} of ${some(loaded.frames.length)}` : some(frames.length)}
      </p>
      {#if loaded.total > loaded.frames.length}
        <p class="hint">The app loads only the first {loaded.frames.length} of its {loaded.total} frames.</p>
      {/if}
      {@render chips("Size", "size", [["fill", "Fill"], ["fit", "Fit"]], choice.size, (size) => edit({ size: size as Choice["size"] }))}
      {#if room.w !== WIDTH || room.h !== HEIGHT}
        <label class="row">
          <span class="name">Position</span>
          <input type="range" min="0" max="100" value={choice.position} oninput={(e) => edit({ position: e.currentTarget.valueAsNumber })} />
        </label>
      {/if}
      {#if loaded.frames.length > limits[slot]}
        {@render chips("Too long", "how", [["even", "Skip frames evenly"], ["end", "Cut the end"]], choice.how, (how) => edit({ how: how as Shortening }))}
      {/if}
      {#if slot === 1 && frames.length > 1}
        <label class="row">
          <span class="name">Time per frame</span>
          <input type="range" min={FASTEST} max={SLOWEST} step="2" value={speed} oninput={(e) => edit({ speed: e.currentTarget.valueAsNumber })} />
          <span aria-hidden="true">{speed} ms</span>
        </label>
      {/if}
    {/if}
    {#if slot === 0 && view && view.count > 1}
      <p class="hint">The keyboard plays Picture 1 faster while you type.</p>
    {/if}
    <div class="row">
      <button class="primary" disabled={!view || working || blocked !== null} title={blocked} onclick={send}>Send to keyboard</button>
      <span class="status">{status}</span>
    </div>
    <p class="hint">
      This replaces Picture {slot + 1} on the keyboard at once, without Apply. The app cannot read the old one back, so keep its file.
      Picture {slot + 1} holds {limits[slot]} frames.
      {#if view}Sending takes {duration(view.count)}.{/if}
    </p>
  </div>
</div>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 22px;
  }
  h2 {
    margin: 0;
    font-size: 22px;
  }
  .columns {
    display: grid;
    grid-template-columns: 180px minmax(0, 1fr);
    align-items: start;
    gap: 20px;
    margin-top: 16px;
  }
  .preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }
  canvas,
  .blank {
    display: block;
    box-sizing: border-box;
    width: 180px;
    height: 320px;
    border-radius: 10px;
  }
  .blank {
    display: grid;
    place-items: center;
    border: 1px dashed var(--line);
    color: var(--muted);
  }
  .chosen {
    margin: 0;
    overflow-wrap: anywhere;
    font-weight: 600;
  }
  .status {
    color: var(--muted);
  }
  input[type="range"] {
    width: 240px;
    accent-color: var(--accent);
  }
</style>
