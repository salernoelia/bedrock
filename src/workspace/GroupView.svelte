<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import Plus from "@lucide/svelte/icons/plus";
  import {
    app,
    activateTab,
    closeTabById,
    focusGroup,
    renameInteractive,
    revealActive,
    attempt,
  } from "../lib/app.svelte";
  import { commands } from "../lib/bindings";
  import { separator, showMenu } from "../lib/menu.svelte";
  import { addTab, tab as newTab, split, type Group } from "./model";
  import { tabTitle, view } from "../views/registry";
  import { beginDrag, drag } from "./drag.svelte";
  import Panes from "./Panes.svelte";

  interface Props {
    group: Group;
    dock: boolean;
    /** Room in px for window controls and sidebar toggles over the strip. */
    inset?: number;
    insetRight?: number;
  }
  let { group, dock, inset = 0, insetRight = 0 }: Props = $props();
  const focused = $derived(app.ws?.focused === group.id);
  // Only a split main area has more than one pane to tell apart.
  const isSplit = $derived(!dock && app.ws?.main.kind !== "group");

  function closeAll(ids: string[]) {
    ids.forEach((x) => closeTabById(x));
  }

  function menu(e: MouseEvent, id: string) {
    const index = group.tabs.findIndex((x) => x.id === id);
    const t = group.tabs[index];
    if (!t || !app.ws) return;
    const ws = app.ws;
    const path = typeof t.state.path === "string" ? t.state.path : null;
    showMenu(e, [
      { label: "Close", run: () => closeTabById(id) },
      { label: "Close others", run: () => closeAll(group.tabs.filter((x) => x.id !== id).map((x) => x.id)) },
      {
        label: "Close tabs to the right",
        disabled: index === group.tabs.length - 1,
        run: () => closeAll(group.tabs.slice(index + 1).map((x) => x.id)),
      },
      { label: "Close all", run: () => closeAll(group.tabs.map((x) => x.id)) },
      separator,
      { label: "Split right", run: () => split(ws, group.id, "right", newTab(t.view, { ...t.state })) },
      { label: "Split down", run: () => split(ws, group.id, "bottom", newTab(t.view, { ...t.state })) },
      ...(path
        ? [
            separator,
            { label: "Rename", run: () => renameInteractive(path) },
            { label: "Reveal in files", run: revealActive },
            { label: "Copy path", run: () => navigator.clipboard.writeText(path) },
            ...(app.touch ? [] : [{ label: "Reveal in system files", run: () => attempt(commands.fileReveal(path)) }]),
          ]
        : []),
    ]);
  }

  function stripMenu(e: MouseEvent) {
    if ((e.target as HTMLElement).closest("[data-tab]")) return;
    showMenu(e, [
      { label: "New tab", run: () => addTab(group, newTab("empty")) },
      { label: "Close all", disabled: !group.tabs.length, run: () => closeAll(group.tabs.map((x) => x.id)) },
    ]);
  }
</script>

<div class="group" class:focused class:dock class:split={isSplit}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="strip"
    oncontextmenu={stripMenu}
    style:padding-left={inset ? `${inset}px` : null}
    style:padding-right={insetRight ? `${insetRight}px` : null}
    data-strip={group.id}
    data-tauri-drag-region
  >
    {#each group.tabs as t, i (t.id)}
      {@const def = view(t.view)}
      {@const Icon = def.icon}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="tab"
        class:active={i === group.active}
        class:icon-tab={dock && !def.content}
        class:drop-before={drag.active &&
          drag.target?.group === group.id &&
          drag.target.edge === "center" &&
          drag.target.index === i}
        data-tab={t.id}
        title={tabTitle(t)}
        onpointerdown={(e) => {
          activateTab(group.id, i);
          beginDrag(e, t.id, tabTitle(t));
        }}
        onauxclick={(e) => e.button === 1 && closeTabById(t.id)}
        oncontextmenu={(e) => menu(e, t.id)}
      >
        {#if dock && !def.content}
          <Icon size={16} strokeWidth={1.75} />
        {:else}
          <span class="label">{tabTitle(t)}</span>
          <button
            class="close"
            aria-label="Close"
            onpointerdown={(e) => e.stopPropagation()}
            onclick={() => closeTabById(t.id)}
          >
            <X size={14} />
          </button>
        {/if}
      </div>
    {/each}
    {#if drag.active && drag.target?.group === group.id && drag.target.edge === "center" && drag.target.index === group.tabs.length}
      <span class="drop-end"></span>
    {/if}
    {#if !dock}
      <button class="new" aria-label="New tab" title="New tab" onclick={() => addTab(group, newTab("empty"))}>
        <Plus size={16} strokeWidth={1.75} />
      </button>
    {/if}
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="content" data-pane={group.id} onpointerdown={() => focusGroup(group.id)}>
    <Panes {group} {dock} />
    {#if drag.active && drag.target?.group === group.id && drag.target.edge !== "center"}
      <div class="drop drop-{drag.target.edge}"></div>
    {:else if drag.active && drag.target?.group === group.id && drag.target.index === undefined}
      <div class="drop drop-center"></div>
    {/if}
  </div>
</div>

<style>
  .group {
    display: flex;
    flex-direction: column;
    height: 100%;
    width: 100%;
    min-width: 0;
    min-height: 0;
  }
  .strip {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    height: var(--tab-height);
    padding: 0 var(--space-1);
    overflow-x: auto;
    flex: none;
    scrollbar-width: none;
  }
  .dock .strip {
    padding: 0 var(--space-2);
  }
  .tab {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    height: calc(var(--tab-height) - var(--space-3));
    max-width: 220px;
    min-width: 0;
    padding: 0 var(--space-1) 0 var(--space-3);
    border-radius: var(--radius-control);
    color: var(--text-muted);
    cursor: default;
    flex: 0 1 auto;
  }
  .tab:hover {
    background: var(--bg-hover);
  }
  .tab.active {
    background: var(--bg-raised);
    box-shadow: var(--shadow-low);
    color: var(--text);
  }
  /* In a split only the focused pane's tab is raised. */
  .split:not(.focused) .tab.active {
    background: var(--bg-hover);
    box-shadow: none;
    color: var(--text-muted);
  }
  .icon-tab {
    height: calc(var(--icon) + var(--space-2) * 1.5);
    width: calc(var(--icon) + var(--space-2) * 1.5);
    padding: 0;
    justify-content: center;
  }
  .icon-tab.active {
    background: var(--bg-active);
    box-shadow: none;
  }
  .tab {
    position: relative;
  }
  /* Insertion marker: a straight line between tabs, never part of the tab's rounded shape. */
  .drop-before::before,
  .drop-end::before {
    content: "";
    position: absolute;
    left: -2px;
    top: var(--space-1);
    bottom: var(--space-1);
    width: 2px;
    border-radius: 0;
    background: var(--accent);
  }
  .drop-end {
    position: relative;
    width: 0;
    align-self: stretch;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
  }
  .close,
  .new {
    display: inline-flex;
    border: none;
    background: none;
    padding: 2px;
    border-radius: var(--radius-small);
    color: var(--text-faint);
    cursor: pointer;
  }
  .close {
    visibility: hidden;
  }
  .tab:hover .close,
  .tab.active .close {
    visibility: visible;
  }
  .close:hover,
  .new:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .new {
    align-self: center;
    margin-left: var(--space-1);
  }
  .content {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background: var(--bg);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-surface);
  }
  .dock .content {
    background: none;
    border: none;
    border-radius: 0;
  }
  .drop {
    position: absolute;
    background: var(--accent-soft);
    border: 2px solid var(--accent);
    pointer-events: none;
  }
  .drop-left {
    inset: 0 50% 0 0;
  }
  .drop-right {
    inset: 0 0 0 50%;
  }
  .drop-top {
    inset: 0 0 50% 0;
  }
  .drop-bottom {
    inset: 50% 0 0 0;
  }
  .drop-center {
    inset: 0;
  }
</style>
