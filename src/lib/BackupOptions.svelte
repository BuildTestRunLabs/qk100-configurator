<script lang="ts">
  import type { BackupInfo } from "./api";

  interface Props {
    /** Null until known. */
    backups: BackupInfo[] | null;
    /** How many to keep. Null: all. */
    keep: number | null;
    /** The user is being asked about deleting some. */
    asking: boolean;
    disabled: boolean;
    onkeep: (keep: number | null) => void;
    onopen: () => void;
  }
  let { backups, keep, asking, disabled, onkeep, onopen }: Props = $props();

  let all = $state(true);
  let typed = $state("100");
  // Shows the choice in use again after Cancel.
  $effect(() => {
    if (!asking) show();
  });

  function show() {
    all = keep === null;
    if (keep !== null) typed = String(keep);
  }

  function choose(everything: boolean) {
    const number = Number(typed);
    if (!everything && !(number >= 1)) return show();
    all = everything;
    typed = String(number || 100);
    if ((all ? null : number) !== keep) onkeep(all ? null : number);
  }

  let size = $derived(Math.ceil((backups ?? []).reduce((sum, b) => sum + b.bytes, 0) / 1024));
</script>

<div class="rows">
  <div class="row">
    <fieldset disabled={disabled || !backups}>
      <legend class="name">Backups</legend>
      <label class="chip"><input type="radio" name="backups" checked={all} onchange={() => choose(true)} /><span>Keep all</span></label>
      <label class="chip"><input type="radio" name="backups" checked={!all} onchange={() => choose(false)} /><span>Keep the newest</span></label>
      <input
        type="text"
        inputmode="numeric"
        maxlength="3"
        aria-label="Backups to keep"
        disabled={all}
        bind:value={() => typed, (text) => (typed = text.replace(/\D/g, ""))}
        onchange={() => choose(false)}
      />
    </fieldset>
    <button onclick={onopen}>Open backup folder</button>
    {#if backups}<span class="count">{backups.length === 1 ? "1 backup" : `${backups.length} backups`}, {size.toLocaleString()} KB</span>{/if}
  </div>
  <p class="hint">Saved before each Apply. A number deletes the oldest after a save, never your pictures.</p>
</div>

<style>
  fieldset {
    display: contents;
  }
  legend {
    padding: 0;
  }
  input[type="text"] {
    width: 3ch;
    padding: 5px 10px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--key);
    color: inherit;
    font: inherit;
    text-align: center;
  }
  input[type="text"]:disabled {
    color: var(--muted);
  }
  .count {
    color: var(--muted);
  }
</style>
