<script lang="ts">
  import { app, prompt, saveSettings } from "../lib/app.svelte";
  import Modal from "../lib/ui/Modal.svelte";
  import SettingsGroup from "../lib/ui/SettingsGroup.svelte";
  import SettingRow from "../lib/ui/SettingRow.svelte";
  import Accounts from "./settings/Accounts.svelte";
  import Directory from "./settings/Directory.svelte";
  import Hotkeys from "./settings/Hotkeys.svelte";

  type Section = "General" | "Editor" | "Properties" | "Hotkeys" | "Directory" | "Accounts";
  const sections: Section[] = [
    "General",
    "Editor",
    "Properties",
    ...(app.phone ? [] : (["Hotkeys"] as const)),
    "Directory",
    "Accounts",
  ];
  // Phones start on the list of sections and push into one; desktop shows a section beside the list.
  let section = $state<Section | null>(app.phone ? null : "General");
  const s = $derived(app.settings);
  const save = () => void saveSettings();

  async function addProperty() {
    if (!s) return;
    const name = (await prompt("Property name"))?.trim();
    if (name && !s.permanentProps.includes(name)) {
      s.permanentProps.push(name);
      save();
    }
  }
</script>

<Modal onclose={() => (app.overlay = null)} wide>
  <div class="settings" class:paged={section !== null}>
    <nav aria-label="Settings sections">
      {#if app.phone}
        <h2>Settings</h2>
        <SettingsGroup>
          {#each sections as name (name)}
            <SettingRow label={name} onclick={() => (section = name)} />
          {/each}
        </SettingsGroup>
      {:else}
        {#each sections as name (name)}
          <button class:active={section === name} onclick={() => (section = name)}>{name}</button>
        {/each}
      {/if}
      <p class="version">Bedrock {app.init?.version}</p>
    </nav>
    {#if section}
      <div class="body">
        {#if app.phone}
          <button class="back" onclick={() => (section = null)}>All settings</button>
        {/if}
        <h2>{section}</h2>
        {#if s}
          {#if section === "General"}
            <SettingsGroup>
              <SettingRow label="Theme" description="System follows the light or dark setting of the device.">
                <select class="input" bind:value={s.theme} onchange={save} aria-label="Theme">
                  <option value="system">System</option>
                  <option value="light">Light</option>
                  <option value="dark">Dark</option>
                </select>
              </SettingRow>
              <SettingRow label="Accent color" description="Links, tags, the cursor and primary buttons.">
                {#if s.accent}
                  <button class="btn ghost compact" onclick={() => ((s.accent = ""), save())}>Use default</button>
                {/if}
                <input
                  class="color"
                  type="color"
                  aria-label="Accent color"
                  value={s.accent || getComputedStyle(document.documentElement).getPropertyValue("--accent-hex").trim()}
                  onchange={(e) => ((s.accent = e.currentTarget.value), save())}
                />
              </SettingRow>
            </SettingsGroup>
          {:else if section === "Editor"}
            <SettingsGroup title="Text">
              <SettingRow label="Font" description="Any installed font family. Empty uses the system font.">
                <input class="input" bind:value={s.editorFont} onchange={save} aria-label="Font" />
              </SettingRow>
              <SettingRow label="Font size" description="In pixels, from 10 to 32.">
                <input
                  class="input"
                  type="number"
                  min="10"
                  max="32"
                  bind:value={s.editorFontSize}
                  onchange={save}
                  aria-label="Font size"
                />
              </SettingRow>
              <SettingRow label="Spellcheck" toggle>
                <input type="checkbox" bind:checked={s.spellcheck} onchange={save} />
              </SettingRow>
            </SettingsGroup>
            <SettingsGroup title="Notes">
              <SettingRow
                label="Open in source mode"
                description="Show the markdown as written instead of the preview."
                toggle
              >
                <input type="checkbox" bind:checked={s.sourceModeDefault} onchange={save} />
              </SettingRow>
              <SettingRow label="Linked mentions" description="List the notes that link here under each note." toggle>
                <input type="checkbox" bind:checked={s.linkedMentions} onchange={save} />
              </SettingRow>
              <SettingRow label="Creation date after links" description="Show when a linked note was created." toggle>
                <input type="checkbox" bind:checked={s.linkDates} onchange={save} />
              </SettingRow>
            </SettingsGroup>
          {:else if section === "Properties"}
            <SettingsGroup
              title="Always shown"
              note="Shown on every note. A note's file changes only when a value is entered."
            >
              {#each s.permanentProps as p, i (p)}
                <SettingRow label={p}>
                  <button
                    class="btn ghost compact"
                    onclick={() => ((s.permanentProps = s.permanentProps.filter((_, j) => j !== i)), save())}
                  >
                    Remove
                  </button>
                </SettingRow>
              {/each}
              {#snippet after()}
                <button class="btn" onclick={addProperty}>Add property</button>
              {/snippet}
            </SettingsGroup>
          {:else if section === "Hotkeys"}
            <Hotkeys />
          {:else if section === "Directory"}
            <Directory />
          {:else if section === "Accounts"}
            <Accounts />
          {/if}
        {/if}
      </div>
    {/if}
  </div>
</Modal>

<style>
  .settings {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  nav {
    flex: 0 0 188px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-4) var(--space-3);
    background: var(--bg-secondary);
    border-right: var(--border) solid var(--border-color);
    overflow-y: auto;
  }
  /* Bottom of the section list, visible from every section. */
  .version {
    margin: auto 0 0;
    padding: var(--space-3) var(--space-3) 0;
    color: var(--text-faint);
    font-size: var(--size-small);
  }
  :global([data-phone]) .version {
    margin-top: 0;
    text-align: center;
  }
  nav > button {
    flex: none;
    height: var(--control);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: none;
    color: var(--text-muted);
    text-align: left;
    cursor: pointer;
  }
  nav > button:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  nav > button.active {
    background: var(--bg-active);
    color: var(--text);
  }
  .body {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: var(--space-6) var(--space-8) var(--space-8);
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    background: var(--bg-secondary);
  }
  .body > :global(*) {
    flex: none;
    width: 100%;
    max-width: 640px;
  }
  h2 {
    margin: 0;
    font-size: var(--size-h4);
    font-weight: var(--weight-strong);
  }
  .body > h2 {
    margin-bottom: calc(var(--space-2) - var(--space-6));
  }
  p {
    margin: 0;
  }
  .back {
    align-self: flex-start;
    width: auto;
    height: var(--control);
    padding: 0;
    border: none;
    background: none;
    color: var(--accent-text);
    cursor: pointer;
  }
  .color {
    width: var(--control);
    height: var(--chip);
    padding: 0;
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-control);
    background: none;
    cursor: pointer;
  }
  /* Phone: the section list fills the sheet; choosing one pushes its page over it. */
  :global([data-phone]) .settings {
    flex-direction: column;
  }
  :global([data-phone]) nav {
    flex: 1;
    gap: var(--space-4);
    padding: var(--space-4);
    border-right: none;
  }
  :global([data-phone]) .paged nav {
    display: none;
  }
  :global([data-phone]) .body {
    padding: var(--space-2) var(--space-4) var(--space-6);
    gap: var(--space-4);
  }
</style>
