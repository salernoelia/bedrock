<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { commands, type Directory_Serialize } from "../lib/bindings";
  import { addDirectory, addRemoteDirectory, app, attempt, openDirectory, prompt } from "../lib/app.svelte";
  import { showMenu } from "../lib/menu.svelte";
  import IconButton from "../lib/ui/IconButton.svelte";
  import Modal from "../lib/ui/Modal.svelte";
  import Picker from "../lib/ui/Picker.svelte";
  import RemotePicker from "./RemotePicker.svelte";

  let query = $state("");
  let remote = $state(false);
  const dirs = $derived(
    (app.init?.config.directories ?? []).filter((d) => d.name.toLowerCase().includes(query.toLowerCase())),
  );
  const canClose = $derived(app.listing !== null);

  async function add() {
    if (app.touch) {
      const name = await prompt("Directory name");
      if (name) await addDirectory(name);
    } else await addDirectory();
  }

  async function addRemote(account: string, path: string) {
    if (await addRemoteDirectory(account, path)) app.overlay = null;
  }

  /** Unlinks a directory from the list. Its folder and files stay untouched; adding it again brings it back. */
  async function unlink(d: Directory_Serialize) {
    if ((await attempt(commands.dirRemove(d.id))) === undefined) return;
    if (app.init) app.init.config.directories = app.init.config.directories.filter((x) => x.id !== d.id);
    if (app.listing?.directory.id === d.id) {
      app.listing = null;
      app.ws = null;
    }
  }
</script>

<Modal onclose={() => (remote ? (remote = false) : canClose && (app.overlay = null))} closable={canClose || remote}>
  {#if remote}
    <RemotePicker action="Sync this folder" onpick={addRemote} oncancel={() => (remote = false)} />
  {:else}
    <Picker
      items={dirs}
      bind:query
      placeholder="Switch directory"
      onselect={(d) => openDirectory(d.id)}
      empty="No directories yet"
    >
      {#snippet row(d: Directory_Serialize)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <span
          class="truncate name"
          title={d.name}
          oncontextmenu={(e) => showMenu(e, [{ label: "Unlink", run: () => unlink(d) }])}
        >
          {d.name}
        </span>
        <span class="meta path" title={d.path}>{d.path}</span>
        <IconButton
          icon={X}
          label="Unlink (files stay)"
          onclick={(e) => {
            e.stopPropagation();
            unlink(d);
          }}
        />
      {/snippet}
      {#snippet footer()}
        <button class="btn" onclick={add}>{app.touch ? "New directory" : "Open folder"}</button>
        <button class="btn" onclick={() => (remote = true)}>From a server</button>
      {/snippet}
    </Picker>
  {/if}
</Modal>

<style>
  .name {
    flex: 0 1 auto;
    font-weight: var(--weight-strong);
  }
  /* Long paths keep their end, the part that tells directories apart. */
  .path {
    flex: 1 1 auto;
    direction: rtl;
    text-align: left;
  }
</style>
