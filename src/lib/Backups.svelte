<script lang="ts">
  import { listBackups, type BackupInfo } from "./api";

  interface Props {
    /** The list is read again after a save, which adds a backup. */
    saving: boolean;
    /** Whether everything a backup holds can be compared with the keyboard. */
    ready: boolean;
    onfactory: () => void;
    onbackup: (file: string) => void;
  }
  let { saving, ready, onfactory, onbackup }: Props = $props();

  let backups = $state.raw<BackupInfo[]>([]);
  $effect(() => {
    if (!saving) listBackups().then((b) => (backups = b));
  });

  const when = (created: number) => new Date(created).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "medium" });
</script>

<section aria-label="Restore">
  <div>
    <p>Puts the keys of all four layers in your unsaved changes. Nothing is sent until you press Apply.</p>
    <button onclick={onfactory}>Restore default keys</button>
  </div>
  <h3>Backups of keys, lights and settings, saved before each Apply</h3>
  <div class="list" role="group" aria-label="Backups">
    {#each backups as b (b.file)}
      <button disabled={!ready} title={ready ? undefined : "The lights and settings are not read yet"} onclick={() => onbackup(b.file)}>{when(b.created)}</button>
    {:else}
      <p>No backups yet</p>
    {/each}
  </div>
</section>

<style>
  section {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  div:first-child {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  p,
  h3 {
    margin: 0;
  }
  h3 {
    font-size: inherit;
  }
  .list {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 6px;
    min-height: 0;
    padding: 3px;
    overflow-y: auto;
  }
</style>
