<script lang="ts">
  import type { ComponentProps } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { animations, make } from "./animations";
  import { keptPicture, listPictures, openOriginal, openPicture, openPictures, savePicture, type Kept, type Library } from "./api";
  import type Confirm from "./Confirm.svelte";
  import { CLOSEST, FASTEST, HEIGHT, SLOWEST, WIDTH, area, duration, first, frameOf, fromPixels, limits, load, pace, pack, shorten, toFile, toPixels, typingPace, type Loaded, type Shortening } from "./picture";

  interface Props {
    /** Whether the page is the one on show. */
    visible: boolean;
    /** Why nothing can be sent now, or null. */
    blocked: string | null;
    /** Resolves once the upload has ended, well or not. */
    onsend: (raw: Uint8Array, done: string) => Promise<boolean>;
    /** Null takes an earlier one away. */
    onproblem: (text: string | null) => void;
    /** Goes on with `onaction` if the user agrees. */
    onask: (question: Omit<ComponentProps<typeof Confirm>, "onclose">) => void;
  }
  let { visible, blocked, onsend, onproblem, onask }: Props = $props();

  /** A picture chosen here, and how it is to be shown. */
  interface Choice {
    /** Of the item in the library. */
    key: string;
    name: string;
    loaded: Loaded;
    size: "fit" | "fill";
    /** 0 to 100, from the left and from the top. */
    across: number;
    down: number;
    /** In percent. */
    zoom: number;
    how: Shortening;
    /** Milliseconds a frame. Null: as in the file. */
    speed: number | null;
    sent: boolean;
  }

  let slot = $state(0);
  let choices = $state.raw<(Choice | null)[]>(limits.map(() => null));
  let kept = $state.raw<(Kept | null)[]>(limits.map(() => null));
  /** The key in the library of what was last sent to each slot. */
  let sources = $state.raw<(string | null)[]>(JSON.parse(localStorage.getItem("sources") ?? "null") ?? limits.map(() => null));
  let library = $state.raw<Library>({ saved: [], originals: [0, 1] });
  /** First frames, by key. */
  const thumbs = new SvelteMap<string, ImageBitmap | null>();
  let playing = $state(!matchMedia("(prefers-reduced-motion: reduce)").matches);
  /** A file is being opened, or a picture packed. */
  let working = $state(false);
  let canvas = $state<HTMLCanvasElement>();
  let input: HTMLInputElement;
  let at = 0;
  /** Keys pressed in this second, and in the one before. As the keyboard does, slot 1 takes its speed from that one. */
  let pressed = 0;
  let before = 0;

  interface Item {
    key: string;
    name: string;
    open: () => Promise<Loaded>;
    /** Milliseconds a frame, if not as in the file. */
    speed?: number;
    thumb: () => Promise<ImageBitmap | null>;
  }
  const fromFile = (key: string, name: string, read: () => Promise<ArrayBuffer>): Item => ({
    key,
    name,
    open: async () => load(new File([await read()], name)),
    thumb: () => read().then(first, () => null),
  });
  let items = $derived<Item[]>([
    ...animations.map((a) => ({ key: `own:${a.name}`, name: a.name, open: () => make(a), thumb: () => make(a).then(({ frames }) => frames[0]) })),
    ...library.originals.map((n) => ({
      ...fromFile(`original:${n}`, `Original ${n + 1}`, () => openOriginal(n)),
      // The files ask for less than the keyboard can do, and it plays them at this.
      speed: 50,
    })),
    ...library.saved.map((name) => fromFile(`saved:${name}`, name, () => openPicture(name))),
  ]);

  const refreshLibrary = () =>
    listPictures().then((l) => {
      library = l;
      for (const key of thumbs.keys()) if (key.startsWith("saved:") && !l.saved.includes(key.slice(6))) thumbs.delete(key);
    });
  // Files may have been added or deleted in File Explorer.
  $effect(() => {
    if (visible) refreshLibrary();
  });
  // One after the other, so that few files are in memory at once.
  let drawing = Promise.resolve();
  $effect(() => {
    for (const { key, thumb } of items) drawing = drawing.then(async () => void (thumbs.has(key) || thumbs.set(key, await thumb())));
  });

  const saveLabel = (n: number) => `First save what is in slot ${n + 1} to the library`;
  /** Slots 3 and 4 can be empty. Slots 1 and 2 always show a picture. */
  const canBeEmpty = (n: number) => n > 1;
  const isEmpty = (k: Kept | null) => k !== null && k.raw[1] === 0;
  /** Whether a slot holds a picture that the app can save. A black one is what clearing leaves. */
  const canSave = (k: Kept | null): k is Kept => k !== null && k.whole && k.raw.subarray(2 + k.raw[1]).some(Boolean);

  const refreshKept = (n: number) => keptPicture(n).then((k) => (kept = kept.with(n, k)));
  limits.forEach((_, i) => refreshKept(i));

  let choice = $derived(choices[slot]);
  /** What the library calls the file that was sent to the slot, if it is there. */
  let source = $derived(items.find(({ key }) => key === sources[slot])?.name);
  let note = $derived(source && `In this slot: ${source}, already in your library.`);
  let last = $derived(kept[slot]);
  /** Whether to keep what the slot holds before it is replaced. Starts anew for each slot. */
  let saveFirst = $derived(last !== null && !source);
  let frames = $derived(choice ? shorten(choice.loaded.frames.length, limits[slot], choice.how) : []);
  let speed = $derived(choice ? (choice.speed ?? pace(choice.loaded.delays, frames, choice.how)) : 0);
  /** What the preview plays: the choice, or else the picture last sent. */
  let view = $derived.by(() => {
    if (choice) {
      const current = choice;
      return { count: frames.length, delay: speed, paint: (g: Context, i: number) => {
          paint(g, current, frames[i]);
          // Shows only the colours the keyboard has.
          const { data } = g.getImageData(0, 0, WIDTH, HEIGHT);
          g.putImageData(new ImageData(fromPixels(toPixels(data)), WIDTH), 0, 0);
        } };
    }
    if (!last || isEmpty(last)) return null;
    const { raw } = last;
    return { count: raw[1], delay: raw[2] * 2, paint: (g: Context, i: number) => paintKept(g, raw, i) };
  });
  let movable = $derived.by(() => {
    if (!choice) return false;
    const { w, h } = place(choice);
    return w !== WIDTH || h !== HEIGHT;
  });
  let status = $derived(
    last && !last.whole
      ? isEmpty(last)
        ? "Clearing did not finish. Clear the slot again."
        : "The picture on the keyboard is incomplete. Send it again."
      : choice && !choice.sent
        ? "Not sent yet"
        : isEmpty(last)
          ? "This slot is empty"
          : last
            ? "Last sent from this PC"
            : "Nothing sent from this PC yet",
  );

  const place = ({ loaded, size, across, down, zoom }: Choice) => area(loaded.width, loaded.height, size, across / 100, down / 100, zoom / 100);

  type Context = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

  function paint(g: Context, choice: Choice, frame: number) {
    const { x, y, w, h } = place(choice);
    g.fillStyle = "#000";
    g.fillRect(0, 0, WIDTH, HEIGHT);
    g.imageSmoothingQuality = "high";
    g.drawImage(choice.loaded.frames[frame], x, y, w, h);
  }

  function paintKept(g: Context, raw: Uint8Array, frame: number) {
    g.putImageData(frameOf(raw, frame), 0, 0);
  }

  /** A first frame in the library, filling its canvas. */
  function thumbnail(canvas: HTMLCanvasElement, image: ImageBitmap | null | undefined) {
    if (!image) return;
    const { x, y, w, h } = area(image.width, image.height, "fill", 0.5);
    canvas.getContext("2d")!.drawImage(image, x, y, w, h);
  }

  $effect(() => {
    const g = canvas?.getContext("2d", { willReadFrequently: true });
    if (!view || !g || !visible) return;
    const { count, delay, paint } = view;
    at %= count;
    paint(g, at);
    if (!playing || count < 2) return;
    const typed = slot === 0;
    let timer: ReturnType<typeof setTimeout>;
    const wait = () => {
      timer = setTimeout(() => {
        paint(g, (at = (at + 1) % count));
        wait();
      }, typed ? typingPace(before) : delay);
    };
    wait();
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (!visible || slot !== 0) return;
    const timer = setInterval(() => ([before, pressed] = [pressed, 0]), 1000);
    return () => clearInterval(timer);
  });

  async function choose({ key, name, open, speed = null }: Pick<Item, "key" | "name" | "open"> & { speed?: number | null }) {
    const target = slot;
    working = true;
    onproblem(null);
    try {
      const loaded = await open();
      const old = choices[target];
      at = 0;
      choices = choices.with(target, { key, name, loaded, size: "fill", across: 50, down: 50, zoom: 100, how: "even", speed, sent: false });
      old?.loaded.frames.forEach((f) => f.close());
      return true;
    } catch (reason) {
      onproblem(reason instanceof Error ? reason.message : String(reason));
      return false;
    } finally {
      working = false;
    }
  }

  /** Shows a file from outside, and keeps a copy in the library. */
  async function add(file: File) {
    const target = slot;
    if (!(await choose({ key: "", name: file.name, open: () => load(file) }))) return;
    const added = choices[target];
    try {
      const name = await savePicture(file);
      if (added && choices[target] === added) choices = choices.with(target, { ...added, key: `saved:${name}` });
      await refreshLibrary();
    } catch (reason) {
      onproblem(String(reason));
    }
  }

  function edit(change: Partial<Choice>) {
    choices = choices.with(slot, { ...choice!, sent: false, ...change });
  }

  /** Moves the picture with the mouse. */
  function drag(e: PointerEvent) {
    if (!choice || !(e.buttons & 1)) return;
    const { w, h } = place(choice);
    const moved = (value: number, by: number, room: number) => (room ? Math.min(100, Math.max(0, value + (100 * by) / room)) : value);
    edit({ across: moved(choice.across, e.movementX, WIDTH - w), down: moved(choice.down, e.movementY, HEIGHT - h) });
  }

  function send() {
    if (!choice || last) return deliver();
    onask({
      title: `Replace what is in slot ${slot + 1}?`,
      lines: unknown(slot),
      action: "Replace",
      onaction: deliver,
    });
  }

  /** The warning for a slot of which the app has no copy. */
  const unknown = (n: number) => [
    "The app has no copy of what is in this slot, because it was not sent from this PC. It cannot read it from the keyboard either.",
    ...(canBeEmpty(n) ? ["If the keyboard shows the QK logo there, the slot is empty and nothing is lost."] : []),
    `${canBeEmpty(n) ? "Otherwise its" : "Its"} picture will be gone, unless you have the file.`,
    ...(library.originals.length === 2 ? ["The two pictures the keyboard came with are safe in the library."] : []),
  ];

  function clear() {
    const target = slot;
    const current = choice;
    const old = last;
    onask({
      title: `Clear slot ${target + 1}?`,
      lines: [
        canBeEmpty(target) ? "The keyboard will show the QK logo there." : "This slot cannot be empty, so it will hold a black picture.",
        ...(old ? [] : unknown(target)),
      ],
      option: canSave(old) ? { label: saveLabel(target), note, checked: !source } : undefined,
      action: "Clear",
      onaction: async (save) => {
        const raw = canBeEmpty(target) ? new Uint8Array([target, 0]) : pack(target, [SLOWEST], [new Uint8Array(2 * WIDTH * HEIGHT)]);
        if (save && !(await saveCopy(target, old))) return;
        const done = await onsend(raw, `Slot ${target + 1} is clear`);
        await refreshKept(target);
        if (done && choices[target] === current) choices = choices.with(target, null);
      },
    });
  }

  /** Saves what a slot holds, if the app can. Returns false if that failed, so nothing may be sent. */
  async function saveCopy(target: number, old: Kept | null) {
    if (!canSave(old)) return true;
    working = true;
    try {
      await savePicture(await toFile(old.raw, `From slot ${target + 1}.png`));
      refreshLibrary();
      return true;
    } catch (reason) {
      onproblem(`Nothing was sent. The picture in slot ${target + 1} could not be saved first: ${reason}`);
      return false;
    } finally {
      working = false;
    }
  }

  function remember(target: number, key: string | null) {
    sources = sources.with(target, key);
    localStorage.setItem("sources", JSON.stringify(sources));
  }

  async function deliver() {
    const target = slot;
    const current = choice;
    const old = last;
    const save = saveFirst;
    working = true;
    let raw: Uint8Array;
    try {
      raw = current ? await packed(target, current) : last!.raw;
    } finally {
      working = false;
    }
    if (current && save && !(await saveCopy(target, old))) return;
    const before = sources[target];
    // The window may close as soon as the upload ends. Until this is known again, the app offers to save a copy.
    if (current) remember(target, null);
    const done = await onsend(raw, `The picture is in slot ${target + 1}`);
    await refreshKept(target);
    // An incomplete picture can be sent again later, without a choice.
    if (current) remember(target, done || !kept[target]?.whole ? current.key : before);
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

<svelte:window onfocus={() => visible && refreshLibrary()} onkeydown={(e) => (pressed += e.repeat ? 0 : 1)} />

<h2>Screen</h2>
<fieldset class="slots">
  <legend class="hidden">Slot on the keyboard</legend>
  {#each kept as last, i}
    <label class={{ chosen: slot === i }}>
      <input type="radio" name="slot" value={i} aria-label="Slot {i + 1}" aria-describedby="slot-{i}" bind:group={slot} />
      <canvas aria-hidden="true" width={WIDTH} height={HEIGHT} {@attach (c) => {
          const g = c.getContext("2d")!;
          if (last && !isEmpty(last)) paintKept(g, last.raw, 0);
          else g.clearRect(0, 0, WIDTH, HEIGHT);
        }}></canvas>
      <span><strong>Slot {i + 1}</strong><span>{i === 0 ? "Speeds up as you type" : "Plays at your speed"}</span><span id="slot-{i}">{last ? (last.whole ? (isEmpty(last) ? "Empty" : some(last.raw[1])) : "Incomplete") : "Not known"}</span></span>
    </label>
  {/each}
</fieldset>

<div class="columns">
  <div class="preview">
    {#if view}
      <div role="img" class={{ movable }} aria-label="Preview of slot {slot + 1}" {@attach (e) => {
          e.onpointerdown = (p) => e.setPointerCapture(p.pointerId);
          e.onpointermove = drag;
        }}><canvas bind:this={canvas} width={WIDTH} height={HEIGHT}></canvas></div>
      {#if view.count > 1}<button onclick={() => (playing = !playing)}>{playing ? "Pause" : "Play"}</button>{/if}
    {:else}
      <div class="blank">No preview</div>
    {/if}
  </div>

  <div class="rows">
    {#if choice}
      {const { loaded } = $derived(choice)}
      {const room = $derived(place(choice))}
      <p class="chosen">
        {choice.name}, {frames.length < loaded.frames.length ? `${frames.length} of ${some(loaded.frames.length)}` : some(frames.length)}
      </p>
      {#if loaded.total > loaded.frames.length}
        <p class="hint">The app loads only the first {loaded.frames.length} of its {loaded.total} frames.</p>
      {/if}
      {@render chips("Size", "size", [["fill", "Fill"], ["fit", "Fit"]], choice.size, (size) => edit({ size: size as Choice["size"] }))}
      <label class="row">
        <span class="name">Zoom</span>
        <input type="range" min="100" max={100 * CLOSEST} step="5" value={choice.zoom} oninput={(e) => edit({ zoom: e.currentTarget.valueAsNumber })} />
        <span aria-hidden="true">{choice.zoom}%</span>
      </label>
      {#if movable}
        <div class="row">
          <span class="name">Position</span>
          {#if room.w !== WIDTH}
            <label class="side">Across <input type="range" min="0" max="100" value={choice.across} oninput={(e) => edit({ across: e.currentTarget.valueAsNumber })} /></label>
          {/if}
          {#if room.h !== HEIGHT}
            <label class="side">Down <input type="range" min="0" max="100" value={choice.down} oninput={(e) => edit({ down: e.currentTarget.valueAsNumber })} /></label>
          {/if}
          <span class="status">or drag the preview</span>
        </div>
      {/if}
      {#if loaded.frames.length > limits[slot]}
        {@render chips("Too long", "how", [["even", "Skip frames evenly"], ["end", "Cut the end"]], choice.how, (how) => edit({ how: how as Shortening }))}
      {/if}
      {#if slot !== 0 && frames.length > 1}
        <label class="row">
          <span class="name">Time per frame</span>
          <input type="range" min={FASTEST} max={SLOWEST} step="2" value={speed} oninput={(e) => edit({ speed: e.currentTarget.valueAsNumber })} />
          <span aria-hidden="true">{speed} ms</span>
        </label>
      {/if}
    {/if}
    {#if slot === 0}
      <p class="hint"><strong>Slot 1 is different.</strong> The keyboard sets its speed: slow at rest, faster while you type. Type here to see it. The other slots play at the speed you set, and hold more frames.</p>
    {/if}
    {#if !view}
      <p class="hint">
        <strong>Tip:</strong> on a website such as Giphy, download a GIF to this PC, then select <strong>Add a file</strong> below. The app keeps a copy in your
        library and shortens it if the slot cannot hold all of it. You choose the part that shows, and nothing reaches the keyboard until you select
        Send to keyboard. The app itself never goes online. Follow the website's rules for its pictures.
      </p>
    {/if}
    {#if choice && canSave(last)}
      <label class="tick"><input type="checkbox" bind:checked={saveFirst} /> {saveLabel(slot)}</label>
    {/if}
    {#if note && canSave(last)}<p class="hint">{note}</p>{/if}
    <div class="row">
      <button class="primary" disabled={!view || working || blocked !== null} title={blocked} onclick={send}>Send to keyboard</button>
      <button disabled={(last?.whole && isEmpty(last)) || working || blocked !== null} title={blocked} onclick={clear}>Clear slot</button>
      <span class="status">{status}</span>
    </div>
    <p class="hint">
      Sending replaces slot {slot + 1} at once, without Apply. The app cannot read back what is there now.
      This slot holds {limits[slot]} frames.
      {#if view}Sending takes {duration(view.count)}.{/if}
    </p>
  </div>
</div>

<section aria-labelledby="library">
  <div class="heading">
    <h3 id="library">Library</h3>
    <button onclick={() => openPictures().catch((reason) => onproblem(String(reason)))}>Open folder</button>
  </div>
  <input bind:this={input} type="file" hidden accept="image/gif,image/png,image/jpeg" onchange={() => {
      const file = input.files?.[0];
      if (file) add(file);
      // The same file can be chosen again.
      input.value = "";
    }} />
  <div class="tiles">
    <button class="tile" disabled={working} onclick={() => input.click()}><span class="plus" aria-hidden="true">+</span><span>Add a file</span></button>
    {#each items as item (item.key)}
      <button class="tile" disabled={working} title={item.name} aria-pressed={choice?.key === item.key} onclick={() => choose(item)}>
        <canvas aria-hidden="true" width={WIDTH} height={HEIGHT} {@attach (c) => thumbnail(c, thumbs.get(item.key))}></canvas>
        <span>{item.name}</span>
      </button>
    {/each}
  </div>
  {#if !library.originals.length}
    <p class="hint">The pictures your keyboard came with are part of QK Config. With QK Config installed, they appear here.</p>
  {/if}
</section>

<style>
  h2 {
    margin: 0;
    font-size: 22px;
  }
  .slots {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
    margin-top: 12px;
  }
  .slots label {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    cursor: pointer;
  }
  .slots .chosen {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .slots label:focus-within:has(:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .slots input {
    position: absolute;
    opacity: 0;
  }
  .slots canvas {
    width: 27px;
    height: 48px;
    border-radius: 4px;
    background: var(--hover);
  }
  .slots strong,
  .slots span span {
    display: block;
  }
  .slots span span {
    color: var(--muted);
  }
  .columns {
    display: grid;
    grid-template-columns: 135px minmax(0, 1fr);
    align-items: start;
    gap: 20px;
    margin-top: 14px;
  }
  .rows {
    gap: 10px;
    padding: 14px 18px;
  }
  .rows .hint {
    margin-top: 0;
  }
  .preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }
  .preview canvas,
  .blank {
    display: block;
    box-sizing: border-box;
    width: 135px;
    height: 240px;
    border-radius: 8px;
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
  .slots .chosen {
    font-weight: inherit;
  }
  .status {
    color: var(--muted);
  }
  input[type="range"] {
    width: 240px;
    accent-color: var(--accent);
  }
  .rows .tick {
    margin-left: 0;
  }
  .side {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .side input[type="range"] {
    width: 130px;
  }
  .movable {
    cursor: move;
    touch-action: none;
  }
  .heading {
    display: flex;
    align-items: center;
    gap: 14px;
    margin: 14px 0 8px;
  }
  h3 {
    margin: 0;
    font-size: 16px;
  }
  .tiles {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 8px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 108px;
    padding: 6px;
  }
  .tile[aria-pressed="true"] {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .tile canvas,
  .plus {
    width: 45px;
    height: 80px;
    border-radius: 6px;
    background: var(--hover);
  }
  .plus {
    display: grid;
    place-items: center;
    font-size: 26px;
  }
  .tile span:last-child {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
