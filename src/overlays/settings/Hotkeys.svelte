<script lang="ts">
  import { app, saveSettings } from "../../lib/app.svelte";
  import { commandList, conflicts, hotkeys } from "../../commands";
  import { chordOf, label, normalize } from "../../lib/keys";
  import SettingsGroup from "../../lib/ui/SettingsGroup.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";

  const custom = $derived(app.settings?.hotkeys ?? {});
  const clash = $derived(conflicts());
  let filter = $state("");
  /** The command waiting for its new keys. Dialogs leave Escape to it. */
  let recording = $state<string | null>(null);
  $effect(() => {
    document.body.toggleAttribute("data-recording", recording !== null);
    return () => document.body.removeAttribute("data-recording");
  });

  /** `null` goes back to the default; an empty list leaves the command without keys. */
  function assign(id: string, keys: string[] | null) {
    if (!app.settings) return;
    if (keys) app.settings.hotkeys[id] = keys;
    else delete app.settings.hotkeys[id];
    void saveSettings();
  }

  function record(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    const chord = chordOf(e);
    if (e.key !== "Escape") {
      if (!chord) return;
      assign(recording, [normalize(chord)]);
    }
    recording = null;
  }
</script>

<svelte:window onkeydowncapture={record} />

<input class="input filter" bind:value={filter} placeholder="Filter" aria-label="Filter commands" />
<SettingsGroup>
  {#each commandList.filter((c) => c.title.toLowerCase().includes(filter.toLowerCase())) as c (c.id)}
    {@const keys = hotkeys(c.id)}
    <SettingRow label={c.title}>
      <span class="hotkey" class:recording={recording === c.id}>
        <span class="keys">
          {#if recording === c.id}
            <kbd class="live">Press keys</kbd>
          {:else}
            {#each keys as k (k)}<kbd class:conflict={clash.has(normalize(k))}>{label(k)}</kbd>{/each}
          {/if}
        </span>
        <span class="hk-actions">
          <button class="btn ghost compact" onclick={() => (recording = c.id)}>
            {keys.length ? "Change" : "Set"}
          </button>
          {#if custom[c.id]}
            <button class="btn ghost compact" onclick={() => assign(c.id, null)}>Reset</button>
          {:else if keys.length}
            <button class="btn ghost compact" onclick={() => assign(c.id, [])}>Clear</button>
          {/if}
        </span>
      </span>
    </SettingRow>
  {/each}
</SettingsGroup>

<style>
  /* Stays above the scrolling hotkey list; the ring of background hides rows passing under it. */
  .filter {
    position: sticky;
    top: calc(-1 * var(--space-6));
    z-index: 1;
    box-shadow: 0 0 0 var(--space-3) var(--bg-secondary);
  }
  .filter:focus {
    box-shadow:
      0 0 0 3px var(--accent-soft),
      0 0 0 var(--space-3) var(--bg-secondary);
  }
  .hotkey {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .keys {
    display: flex;
    flex: none;
    gap: var(--space-1);
  }
  .hk-actions {
    flex: none;
    display: flex;
    justify-content: flex-end;
    gap: var(--space-1);
    width: 120px;
    visibility: hidden;
  }
  :global(.setting-row:hover) .hk-actions,
  .hotkey:focus-within .hk-actions,
  .recording .hk-actions,
  :global([data-touch]) .hk-actions {
    visibility: visible;
  }
  kbd.conflict {
    border-color: var(--danger);
    color: var(--danger);
  }
  kbd.live {
    border-color: var(--accent);
    color: var(--accent-text);
  }
  :global([data-phone]) .hk-actions {
    width: auto;
  }
</style>
