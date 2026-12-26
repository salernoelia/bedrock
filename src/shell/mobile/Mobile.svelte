<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import PanelRight from "@lucide/svelte/icons/panel-right";
  import Folder from "@lucide/svelte/icons/folder";
  import Search from "@lucide/svelte/icons/search";
  import CalendarDays from "@lucide/svelte/icons/calendar-days";
  import SquarePen from "@lucide/svelte/icons/square-pen";
  import Layers from "@lucide/svelte/icons/layers";
  import LayoutGrid from "@lucide/svelte/icons/layout-grid";
  import BookOpen from "@lucide/svelte/icons/book-open";
  import Pencil from "@lucide/svelte/icons/pencil";
  import { app, closeDrawer, focusGroup, newNote, openDaily, openDrawer, openOverlay } from "../../lib/app.svelte";
  import { keyboard, trackKeyboard } from "../../lib/keyboard.svelte";
  import { run } from "../../commands";
  import { activeTab, mainGroup } from "../../workspace/model";
  import { editors } from "../../editor/registry";
  import { tabTitle } from "../../views/registry";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Panes from "../../workspace/Panes.svelte";
  import SyncState from "../SyncState.svelte";
  import { handleBackButton } from "./back.svelte";
  import Drawer from "./Drawer.svelte";
  import Toolbar from "./Toolbar.svelte";
  import { drawerSwipe, type Side, type Swipe } from "./swipe";

  const ws = $derived(app.ws);
  const group = $derived(ws ? mainGroup(ws) : null);
  const current = $derived(group ? activeTab(group) : undefined);

  $effect(trackKeyboard);
  $effect(() => handleBackButton(() => (current?.back.length ?? 0) > 0));

  let swipe = $state<Swipe | null>(null);
  const shown = (side: Side) => (swipe?.side === side ? swipe.shown : app.drawer === side ? 1 : 0);

  const nav = [
    { icon: Folder, label: "Files", run: () => openDrawer("left") },
    { icon: Search, label: "Quick switcher", run: () => openOverlay({ kind: "switcher" }) },
    { icon: CalendarDays, label: "Today's note", run: () => openDaily(0) },
    { icon: SquarePen, label: "New note", run: () => newNote("current") },
    { icon: Layers, label: "Tabs", run: () => openOverlay({ kind: "tabs" }) },
    { icon: LayoutGrid, label: "Command palette", run: () => openOverlay({ kind: "palette" }) },
  ];

  // Notes and the start page run on beneath the bar; other views end above it.
  const floating = $derived(keyboard.height === 0 && (!current || current.view === "note" || current.view === "empty"));

  // A note carries its own large title; the header repeats it only once that has scrolled away.
  let main: HTMLElement | undefined = $state();
  let scrolled = $state(false);
  const measure = () => (scrolled = (main?.querySelector(".pane:not(.hidden) .note")?.scrollTop ?? 0) > 48);
  $effect(() => {
    void current?.id;
    void current?.state.path;
    measure();
  });
</script>

<svelte:window onfocus={() => group && focusGroup(group.id)} />

{#if ws && group}
  <div
    class="mobile"
    use:drawerSwipe={{
      current: () => app.drawer,
      onmove: (s) => (swipe = s),
      onsettle: (side, open) => (open ? openDrawer(side) : closeDrawer()),
    }}
  >
    <header class:lined={scrolled}>
      {#if current?.back.length}
        <IconButton icon={ChevronLeft} label="Back" onclick={() => run("back")} />
      {/if}
      <span class="title truncate" class:quiet={current?.view === "note" && !scrolled}>
        {current ? tabTitle(current) : (app.listing?.directory.name ?? "")}
      </span>
      <SyncState />
      {#if current?.view === "note"}
        {@const viewing = app.viewMode[current.id] ?? false}
        <IconButton
          icon={viewing ? Pencil : BookOpen}
          label={viewing ? "Edit note" : "View note"}
          onclick={() => editors.get(current.id)?.toggleViewMode()}
        />
      {/if}
      <IconButton icon={PanelRight} label="Views" onclick={() => openDrawer("right")} />
    </header>
    <main class:under={floating} data-pane={group.id} bind:this={main} onscrollcapture={measure}>
      <Panes {group} />
    </main>
    {#if keyboard.height > 0}
      {#if keyboard.typing}<Toolbar typing={keyboard.typing} />{/if}
    {:else}
      <nav>
        {#each nav as item (item.label)}
          <IconButton icon={item.icon} label={item.label} onclick={item.run} />
        {/each}
      </nav>
    {/if}

    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="scrim"
      class:open={app.drawer !== null}
      class:dragging={swipe !== null}
      style:opacity={Math.max(shown("left"), shown("right"))}
      onclick={closeDrawer}
    ></div>
    {#each ["left", "right"] as const as side (side)}
      <Drawer {side} node={ws[side].node} groupId={group.id} shown={shown(side)} dragging={swipe?.side === side} />
    {/each}
  </div>
{/if}

<style>
  .mobile {
    --nav-end: max(var(--safe-bottom), var(--space-3));
    background: var(--bg);
    display: flex;
    flex-direction: column;
    height: 100%;
    padding-top: var(--safe-top);
    padding-bottom: var(--keyboard-height);
    transition: padding-bottom var(--keyboard-duration) ease-out;
    padding-left: var(--safe-left);
    padding-right: var(--safe-right);
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: var(--bar);
    padding: 0 var(--space-1);
    border-bottom: var(--border) solid transparent;
    transition: border-color var(--motion-sheet);
  }
  .lined {
    border-color: var(--border-color);
  }
  .title {
    flex: 1;
    padding: 0 var(--space-3);
    font-weight: var(--weight-strong);
    transition: opacity var(--motion-sheet);
  }
  .title.quiet {
    opacity: 0;
  }
  main {
    flex: 1;
    position: relative;
    min-height: 0;
  }
  .under {
    --covered: calc(var(--bar) + var(--space-2) + var(--nav-end));
    margin-bottom: calc(var(--covered) * -1);
  }
  nav {
    flex: none;
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    height: var(--bar);
    margin: var(--space-2) var(--space-4) var(--nav-end);
    padding: 0 var(--space-1);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-pill);
    background: var(--bg-raised);
    box-shadow: var(--shadow);
  }
  nav > :global(.icon-button) {
    flex: 1;
    border-radius: var(--radius-pill);
  }
  .scrim {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    pointer-events: none;
    transition: opacity var(--motion-sheet);
    z-index: 20;
  }
  .scrim.open {
    pointer-events: auto;
  }
  .scrim.dragging {
    transition: none;
  }
</style>
