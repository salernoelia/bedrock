<script lang="ts">
  import { app, activateTab, closeTabById } from "../lib/app.svelte";
  import { run } from "../commands";
  import { activeTab, allGroups, areaOf, mainGroup, type Tab } from "../workspace/model";
  import { tabTitle } from "../views/registry";
  import Modal from "../lib/ui/Modal.svelte";
  import Picker from "../lib/ui/Picker.svelte";
  import X from "@lucide/svelte/icons/x";

  let query = $state("");
  const tabs = $derived.by(() => {
    const ws = app.ws;
    if (!ws) return [] as Array<{ tab: Tab; group: string; index: number }>;
    return [...allGroups(ws)]
      .filter((g) => areaOf(ws, g.id) === "main")
      .flatMap((g) => g.tabs.map((tab, index) => ({ tab, group: g.id, index })))
      .filter((t) => tabTitle(t.tab).toLowerCase().includes(query.toLowerCase()));
  });
  const current = $derived(app.ws ? activeTab(mainGroup(app.ws))?.id : undefined);

  function closeAll() {
    for (const t of tabs) closeTabById(t.tab.id);
    app.overlay = null;
  }
</script>

<Modal onclose={() => (app.overlay = null)}>
  <Picker
    items={tabs}
    bind:query
    placeholder="Find a tab"
    empty={query ? "No results" : "No open tabs"}
    onselect={(t) => ((app.overlay = null), activateTab(t.group, t.index))}
  >
    {#snippet row(t: { tab: Tab; group: string; index: number })}
      <span class="truncate grow" class:current={t.tab.id === current}>{tabTitle(t.tab)}</span>
      <button
        class="close"
        tabindex="-1"
        aria-label="Close tab"
        onclick={(e) => (e.stopPropagation(), closeTabById(t.tab.id))}
      >
        <X size={16} strokeWidth={1.75} />
      </button>
    {/snippet}
    {#snippet footer()}
      <button class="btn grow" disabled={!tabs.length} onclick={closeAll}>Close all</button>
      <button class="btn primary grow" onclick={() => ((app.overlay = null), run("new-tab"))}>New tab</button>
    {/snippet}
  </Picker>
</Modal>

<style>
  .current {
    color: var(--accent-text);
    font-weight: var(--weight-strong);
  }
  .close {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    align-self: stretch;
    width: var(--control);
    margin-right: calc(-1 * var(--space-3));
    border: none;
    background: none;
    color: var(--text-muted);
    cursor: pointer;
  }
  .close:hover {
    color: var(--text);
  }
</style>
