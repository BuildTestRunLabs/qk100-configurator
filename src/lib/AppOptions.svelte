<script lang="ts">
  import type { Options } from "./api";

  interface Props {
    options: Options;
    onoption: (change: Partial<Options>) => void;
  }
  let { options, onoption }: Props = $props();

  const choices = [
    { name: "Close to the tray", option: "closeToTray", needsTray: true },
    { name: "Minimise to the tray", option: "minimiseToTray", needsTray: true },
    { name: "Start with Windows", option: "startWithWindows", needsTray: false },
  ] as const;
</script>

<fieldset class="rows">
  <legend class="hidden">This app</legend>
  <div class="row">
    <span class="name">This app</span>
    {#each choices as { name, option, needsTray }}
      <label class="tick">
        <input
          type="checkbox"
          checked={options[option]}
          disabled={needsTray && !options.tray}
          onchange={(event) => onoption({ [option]: event.currentTarget.checked })}
        />{name}
      </label>
    {/each}
  </div>
  <p class="hint">
    In the tray, the app keeps running without a window. Select its icon by the Windows clock to open it, or right-click the icon to exit.
    With Windows, it starts in the tray.
  </p>
</fieldset>
