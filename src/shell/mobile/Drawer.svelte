<script lang="ts">
  import Settings from "@lucide/svelte/icons/settings";
  import { app, closeDrawer, openOverlay, openView } from "../../lib/app.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import { view } from "../../views/registry";
  import { groups, type Node } from "../../workspace/model";
  import type { Side } from "./swipe";

  // One dock of the workspace as a drawer. Its splits are flattened into a single row of tabs.
  interface Props {
    side: Side;
    node: Node;
    groupId: string;
    /** How much of the drawer shows, 0 to 1. */
    shown: number;
    /** Follows a finger, so it must not animate. */
    dragging: boolean;
  }
  let { side, node, groupId, shown, dragging }: Props = $props();

  const tabs = $derived([...groups(node)].flatMap((g) => g.tabs));
  const active = $derived(tabs.find((t) => t.id === app.drawerTab[side]) ?? tabs[0]);
  // No transform once open: one would confine the dialogs opened from inside to the drawer.
  const transform = $derived(shown === 1 ? null : `translateX(${(side === "left" ? shown - 1 : 1 - shown) * 100}%)`);
</script>

<aside class="drawer {side}" class:dragging inert={shown === 0} style:transform>
  <div class="tabs">
    <div class="views" role="tablist">
      {#each tabs as t (t.id)}
        {@const def = view(t.view)}
        <IconButton icon={def.icon} label={def.title} active={t === active} onclick={() => openView(t.view)} />
        {#if t === active}<span class="name">{def.title}</span>{/if}
      {/each}
    </div>
    {#if side === "left"}
      <IconButton icon={Settings} label="Settings" onclick={() => openOverlay({ kind: "settings" })} />
    {/if}
  </div>
  <div class="body">
    {#if active}
      {@const Component = view(active.view).component}
      {#key active.id}<Component tab={active} {groupId} />{/key}
    {/if}
  </div>
  {#if side === "left"}
    <button class="dir truncate" onclick={() => (closeDrawer(), openOverlay({ kind: "directories" }))}>
      {app.listing?.directory.name}
    </button>
  {/if}
</aside>

<style>
  .drawer {
    position: fixed;
    top: 0;
    bottom: 0;
    width: min(85vw, 360px);
    background: var(--bg-secondary);
    z-index: 21;
    display: flex;
    flex-direction: column;
    padding-top: var(--safe-top);
    padding-bottom: max(var(--safe-bottom), var(--keyboard-height));
    transition: transform var(--motion-sheet) ease-out;
  }
  .dragging {
    transition: none;
  }
  .left {
    left: 0;
    padding-left: var(--safe-left);
    border-radius: 0 var(--radius-surface) var(--radius-surface) 0;
  }
  .right {
    right: 0;
    padding-right: var(--safe-right);
    border-radius: var(--radius-surface) 0 0 var(--radius-surface);
  }
  .tabs {
    flex: none;
    display: flex;
    align-items: center;
    height: var(--bar);
    padding: 0 var(--space-1);
  }
  .views {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .name {
    flex: none;
    padding-right: var(--space-2);
    color: var(--accent-text);
    font-weight: var(--weight-strong);
  }
  .body {
    flex: 1;
    min-height: 0;
  }
  .dir {
    flex: none;
    border: none;
    background: none;
    height: var(--bar);
    text-align: left;
    padding: 0 var(--space-4);
    font-weight: var(--weight-strong);
  }
  .dir:active {
    background: var(--bg-active);
  }
</style>
