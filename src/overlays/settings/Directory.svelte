<script lang="ts">
  import { commands, type Directory_Serialize } from "../../lib/bindings";
  import { host } from "../../lib/accounts";
  import { app, attempt } from "../../lib/app.svelte";
  import Modal from "../../lib/ui/Modal.svelte";
  import SettingsGroup from "../../lib/ui/SettingsGroup.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import RemotePicker from "../RemotePicker.svelte";

  let dir = $state<Directory_Serialize | null>(app.listing ? $state.snapshot(app.listing.directory) : null);
  let choosing = $state(false);

  /** Shows the directory as the core now has it, everywhere. */
  function apply(d: Directory_Serialize) {
    dir = d;
    if (app.listing) app.listing.directory = $state.snapshot(d);
    const listed = app.init?.config.directories.find((x) => x.id === d.id);
    if (listed) Object.assign(listed, $state.snapshot(d));
  }

  async function saveDir() {
    if (!dir) return;
    const next = $state.snapshot(dir);
    if ((await attempt(commands.dirUpdate(next))) !== undefined) apply(next);
  }

  async function enableSync(account: string, path: string) {
    if (!dir) return;
    choosing = false;
    const updated = await attempt(commands.syncEnable(dir.id, account, path));
    if (updated) apply(updated);
  }

  async function disableSync() {
    if (!dir) return;
    const updated = await attempt(commands.syncDisable(dir.id));
    if (updated) apply(updated);
  }

  const accountName = (id: string) => {
    const a = app.init?.config.accounts.find((x) => x.id === id);
    return a ? ` on ${host(a)}` : "";
  };

  function setIgnore(value: string) {
    if (!dir) return;
    dir.settings.ignore = value
      .split(",")
      .map((x) => x.trim())
      .filter(Boolean);
    void saveDir();
  }

  function setSkip(value: string) {
    if (!dir?.sync) return;
    dir.sync.skipAboveMb = value ? Number(value) : null;
    void saveDir();
  }
</script>

{#if dir}
  <SettingsGroup>
    <SettingRow label="Name" description={dir.path}>
      <input class="input" bind:value={dir.name} onchange={saveDir} aria-label="Name" />
    </SettingRow>
  </SettingsGroup>
  <SettingsGroup title="Folders" note="Paths are relative to the directory. Changes apply when it is opened again.">
    <SettingRow label="New notes" description="Empty puts new notes at the top level.">
      <input class="input" bind:value={dir.settings.newNoteFolder} onchange={saveDir} aria-label="New notes" />
    </SettingRow>
    <SettingRow label="Attachments">
      <input class="input" bind:value={dir.settings.attachmentFolder} onchange={saveDir} aria-label="Attachments" />
    </SettingRow>
    <SettingRow label="Templates">
      <input class="input" bind:value={dir.settings.templatesFolder} onchange={saveDir} aria-label="Templates" />
    </SettingRow>
    <SettingRow label="Ignore" description="Comma separated patterns, for example Archive/**.">
      <input
        class="input"
        value={dir.settings.ignore.join(", ")}
        onchange={(e) => setIgnore(e.currentTarget.value)}
        aria-label="Ignore"
      />
    </SettingRow>
  </SettingsGroup>
  <SettingsGroup title="Daily notes">
    <SettingRow label="Folder">
      <input class="input" bind:value={dir.settings.dailyFolder} onchange={saveDir} aria-label="Daily notes folder" />
    </SettingRow>
    <SettingRow label="File name" description="Date format, for example YYYY-MM-DD.">
      <input class="input" bind:value={dir.settings.dailyFormat} onchange={saveDir} aria-label="Daily note file name" />
    </SettingRow>
    <SettingRow label="Template" description="A note to copy into each new daily note.">
      <input
        class="input"
        bind:value={dir.settings.dailyTemplate}
        onchange={saveDir}
        aria-label="Daily note template"
      />
    </SettingRow>
  </SettingsGroup>
  <SettingsGroup title="Sync">
    {#if dir.sync}
      <SettingRow
        label="Remote folder"
        description={`${dir.sync.remotePath ? `/${dir.sync.remotePath}` : "Top folder"}${accountName(dir.sync.account)}`}
      >
        <button class="btn" onclick={disableSync}>Turn off</button>
      </SettingRow>
      <SettingRow label="Skip large files" description="Size limit in megabytes. Empty syncs every file.">
        <input
          class="input"
          type="number"
          min="0"
          value={dir.sync.skipAboveMb ?? ""}
          onchange={(e) => setSkip(e.currentTarget.value)}
          aria-label="Skip files larger than, in megabytes"
        />
      </SettingRow>
    {:else}
      <SettingRow label="Sync with a server" description="Keep this directory in step with a folder on your server.">
        <button class="btn" onclick={() => (choosing = true)}>Choose folder</button>
      </SettingRow>
    {/if}
  </SettingsGroup>
{:else}
  <p class="muted">No directory open.</p>
{/if}

{#if choosing}
  <Modal onclose={() => (choosing = false)}>
    <RemotePicker action="Sync with this folder" onpick={enableSync} oncancel={() => (choosing = false)} />
  </Modal>
{/if}

<style>
  p {
    margin: 0;
  }
</style>
