<script lang="ts">
  interface Props {
    count: number;
    /** A save did not finish, so Apply is useful without changes. */
    unfinished: boolean;
    /** Why Apply is off, or null. */
    blocked: string | null;
    saving: boolean;
    canUndo: boolean;
    canRedo: boolean;
    onundo: () => void;
    onredo: () => void;
    ondiscard: () => void;
    onapply: () => void;
  }
  let { count, unfinished, blocked, saving, canUndo, canRedo, onundo, onredo, ondiscard, onapply }: Props = $props();
  let pending = $derived(count > 0 || unfinished);
</script>

<span class="count" id="changes">
  {count === 0 ? "No unsaved changes" : count === 1 ? "1 unsaved change" : `${count} unsaved changes`}
</span>
{#if pending && blocked}<span class="why" id="why">{blocked}</span>{/if}
<button onclick={onundo} disabled={!canUndo}>Undo</button>
<button onclick={onredo} disabled={!canRedo}>Redo</button>
<button onclick={ondiscard} disabled={count === 0}>Discard</button>
<button class="primary" onclick={onapply} disabled={!pending || saving || blocked !== null} aria-describedby={pending && blocked ? "why" : "changes"}>
  Apply
</button>

<style>
  .count {
    margin-left: auto;
  }
  .why {
    color: var(--muted);
  }
</style>
