<script lang="ts">
  import { captureKeys } from "./capture";
  import { codeFromKey, label } from "./keycodes";

  interface Props {
    /** Codes the drawn keys send, without Fn. */
    codes: number[];
    held: ReadonlySet<number>;
    seen: ReadonlySet<number>;
    onchange: (held: ReadonlySet<number>, seen: ReadonlySet<number>) => void;
    onstop: () => void;
  }
  let { codes, held, seen, onchange, onstop }: Props = $props();

  const LEAVE_AFTER = 1500;
  let last = $state("");
  let timer: ReturnType<typeof setTimeout> | undefined;
  let tested = $derived(codes.filter((c) => seen.has(c)).length);

  $effect(() => {
    const stop = captureKeys(
      (event, down) => {
        const code = codeFromKey(event.code);
        if (event.code === "Escape" && !event.repeat) {
          clearTimeout(timer);
          if (down) timer = setTimeout(onstop, LEAVE_AFTER);
        }
        last = code === undefined ? event.code || "a key without a name" : label(code);
        if (code === undefined || event.repeat) return;
        const now = new Set(held);
        if (down) now.add(code);
        else now.delete(code);
        // Print Screen only reports its release.
        onchange(now, new Set([...seen, code]));
      },
      () => {
        clearTimeout(timer);
        onchange(new Set(), seen);
      },
    );
    return () => {
      clearTimeout(timer);
      stop();
    };
  });
</script>

<section aria-label="Key test">
  <div>
    <p>{#if last}Last key: <strong>{last}</strong>{:else}Press any key. It lights up above.{/if}</p>
    <p>{tested} of {codes.length} keys tested</p>
    <button onclick={onstop}>Stop test</button>
  </div>
  <p class="note">
    Nothing you press here has any effect. Hold Esc to stop without the mouse. Fn does not light up, because it never reaches the PC,
    and Windows keeps some combinations, such as Ctrl + Alt + Del, for itself.
  </p>
</section>

<style>
  section {
    padding: 14px 18px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
  }
  div {
    display: flex;
    align-items: center;
    gap: 24px;
  }
  p {
    margin: 0;
  }
  div p:first-child {
    flex: 1;
  }
  .note {
    margin-top: 10px;
    color: var(--muted);
  }
</style>
