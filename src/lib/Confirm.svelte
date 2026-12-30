<script lang="ts">
  interface Props {
    title: string;
    lines: string[];
    action: string;
    onaction: () => void;
    onclose: () => void;
  }
  let { title, lines, action, onaction, onclose }: Props = $props();
</script>

<!-- Esc and Cancel both end in onclose. -->
<dialog aria-labelledby="confirm-title" {onclose} {@attach (dialog) => dialog.showModal()}>
  <h3 id="confirm-title">{title}</h3>
  {#each lines as line}<p>{line}</p>{/each}
  <form method="dialog">
    <button>Cancel</button>
    <button class="primary" onclick={onaction}>{action}</button>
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
  form {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
