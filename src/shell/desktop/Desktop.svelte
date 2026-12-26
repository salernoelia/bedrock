<script lang="ts">
  import PanelLeft from "@lucide/svelte/icons/panel-left";
  import PanelRight from "@lucide/svelte/icons/panel-right";
  import Settings from "@lucide/svelte/icons/settings";
  import { app, saveWorkspace } from "../../lib/app.svelte";
  import { run, hotkeys } from "../../commands";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import NodeView from "../../workspace/NodeView.svelte";
  import SyncState from "../SyncState.svelte";

  const ws = $derived(app.ws);
  const mac = $derived(app.init?.platform === "macos");
  // The left toggle sits beside the traffic lights on macOS; strips under a toggle leave room for it.
  const left = $derived(mac ? 116 : 40);
  const right = 40;

  function resizeDock(e: PointerEvent, side: "left" | "right") {
    if (!app.ws) return;
    const dock = app.ws[side];
    const start = e.clientX;
    const size0 = dock.size;
    const move = (ev: PointerEvent) => {
      const delta = side === "left" ? ev.clientX - start : start - ev.clientX;
      dock.size = Math.max(180, Math.min(window.innerWidth * 0.45, size0 + delta));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener(
      "pointerup",
      // Saved at once: a quit right after resizing must not lose the width.
      () => (window.removeEventListener("pointermove", move), void saveWorkspace()),
      { once: true },
    );
  }
</script>

{#if ws}
  <div class="desktop">
    <div class="toggles" class:mac>
      <IconButton
        icon={PanelLeft}
        label="Toggle left sidebar"
        hotkey={hotkeys("toggle-left")[0]}
        onclick={() => run("toggle-left")}
      />
    </div>
    {#if !ws.left.collapsed}
      <aside class="dock" style:width="{ws.left.size}px">
        <div class="dock-body"><NodeView node={ws.left.node} dock inset={left} /></div>
        <footer>
          <button class="dir" onclick={() => (app.overlay = { kind: "directories" })} title="Switch directory">
            {app.listing?.directory.name ?? "Open directory"}
          </button>
          <SyncState />
          <IconButton
            icon={Settings}
            label="Settings"
            hotkey={hotkeys("settings")[0]}
            onclick={() => run("settings")}
          />
        </footer>
      </aside>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="resizer" onpointerdown={(e) => resizeDock(e, "left")}></div>
    {/if}
    <main class:left-edge={ws.left.collapsed} class:right-edge={ws.right.collapsed}>
      <NodeView node={ws.main} inset={ws.left.collapsed ? left : 0} insetRight={ws.right.collapsed ? right : 0} />
    </main>
    {#if !ws.right.collapsed}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="resizer" onpointerdown={(e) => resizeDock(e, "right")}></div>
      <aside class="dock" style:width="{ws.right.size}px">
        <div class="dock-body"><NodeView node={ws.right.node} dock insetRight={right} /></div>
      </aside>
    {/if}
    <div class="toggles right">
      <IconButton
        icon={PanelRight}
        label="Toggle right sidebar"
        hotkey={hotkeys("toggle-right")[0]}
        onclick={() => run("toggle-right")}
      />
    </div>
  </div>
{/if}

<style>
  .desktop {
    display: flex;
    height: 100%;
    position: relative;
  }
  .toggles {
    position: absolute;
    top: calc((var(--tab-height) - 28px) / 2);
    left: var(--space-1);
    z-index: 5;
  }
  .toggles.mac {
    left: 76px;
  }
  .toggles.right {
    left: auto;
    right: var(--space-1);
  }
  .dock {
    display: flex;
    flex-direction: column;
    flex: none;
    min-width: 0;
  }
  .dock-body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  main {
    flex: 1;
    min-width: 0;
    display: flex;
    padding-bottom: var(--gutter);
  }
  .left-edge {
    padding-left: var(--gutter);
  }
  .right-edge {
    padding-right: var(--gutter);
  }
  .resizer {
    flex: 0 0 var(--gutter);
    cursor: col-resize;
    touch-action: none;
  }
  footer {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-2) var(--space-2);
  }
  .dir {
    flex: 1;
    min-width: 0;
    text-align: left;
    border: none;
    background: none;
    height: var(--row);
    padding: 0 var(--space-2);
    border-radius: var(--radius-control);
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: var(--weight-strong);
  }
  .dir:hover {
    background: var(--bg-hover);
  }
</style>
