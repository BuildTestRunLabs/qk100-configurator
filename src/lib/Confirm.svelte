<script lang="ts">
  interface Props {
    title: string;
    lines: string[];
    /** A box to tick. */
    option?: { label: string; note?: string; checked: boolean };
    action: string;
    /** Gets whether the box is ticked. */
    onaction: (ticked: boolean) => void;
    onclose: () => void;
  }
  let { title, lines, option, action, onaction, onclose }: Props = $props();
  let ticked = $derived(option?.checked ?? false);
</script>

<!-- Esc and Cancel both end in onclose. -->
<dialog aria-labelledby="confirm-title" aria-describedby="confirm-lines" {onclose} {@attach (dialog) => dialog.showModal()}>
  <h3 id="confirm-title">{title}</h3>
  <div id="confirm-lines">{#each lines as line}<p>{line}</p>{/each}</div>
  {#if option}
    <label><input type="checkbox" bind:checked={ticked} /> {option.label}</label>
    {#if option.note}<p class="note">{option.note}</p>{/if}
  {/if}
  <form method="dialog">
    <button>Cancel</button>
    <button class="primary" onclick={() => onaction(ticked)}>{action}</button>
  </form>
</dialog>

<style>
  dialog {
    width: min(460px, 90vw);
    padding: 22px 24px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--panel);
    color: var(--text);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.5);
  }
  h3 {
    margin: 0 0 10px;
    font-size: 18px;
  }
  p {
    margin: 0 0 6px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 12px 0 4px;
  }
  .note {
    color: var(--muted);
  }
  form {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
