<script lang="ts">
  interface Props {
    count: number;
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
  let { count, blocked, saving, canUndo, canRedo, onundo, onredo, ondiscard, onapply }: Props = $props();
</script>

<span class="count" id="changes">
  {count === 0 ? "No unsaved changes" : count === 1 ? "1 unsaved change" : `${count} unsaved changes`}
</span>
{#if count > 0 && blocked}<span class="why" id="why">{blocked}</span>{/if}
<button onclick={onundo} disabled={!canUndo}>Undo</button>
<button onclick={onredo} disabled={!canRedo}>Redo</button>
<button onclick={ondiscard} disabled={count === 0}>Discard</button>
<button class="primary" onclick={onapply} disabled={count === 0 || saving || blocked !== null} aria-describedby={count > 0 && blocked ? "why" : "changes"}>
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
