<script lang="ts">
  import { onMount } from "svelte";
  import { app, boot, scheduleWorkspaceSave } from "./lib/app.svelte";
  import { handleKey, installMenu, run } from "./commands";
  import { events } from "./lib/bindings";
  import Desktop from "./shell/desktop/Desktop.svelte";
  import Mobile from "./shell/mobile/Mobile.svelte";
  import Switcher from "./overlays/Switcher.svelte";
  import Palette from "./overlays/Palette.svelte";
  import Settings from "./overlays/Settings.svelte";
  import Dialog from "./overlays/Dialog.svelte";
  import Directories from "./overlays/Directories.svelte";
  import Templates from "./overlays/Templates.svelte";
  import Tabs from "./overlays/Tabs.svelte";
  import Notices from "./overlays/Notices.svelte";
  import ImageViewer from "./overlays/ImageViewer.svelte";
  import Menu from "./lib/ui/Menu.svelte";
  import { installLongPress } from "./lib/longpress";
  import { menu } from "./lib/menu.svelte";
  import { drag } from "./workspace/drag.svelte";

  let failed = $state("");
  onMount(() => {
    boot()
      .then(installMenu)
      .catch((e: unknown) => (failed = String(e)));
    void events.menuCommand.listen((e) => run(e.payload.id));
    return installLongPress(() => menu.open);
  });

  // Any change to the layout is persisted, debounced.
  $effect(() => {
    if (!app.ws) return;
    JSON.stringify(app.ws);
    scheduleWorkspaceSave();
  });

  const overlay = $derived(app.overlay);
</script>

<svelte:window
  onkeydowncapture={handleKey}
  onmouseup={(e) => {
    // Mouse side buttons, as in a browser.
    if (e.button === 3) run("back");
    else if (e.button === 4) run("forward");
  }}
  oncontextmenu={(e) => {
    // The webview's own menu (reload, inspect) never shows; text keeps the system edit menu, which on
    // touch screens is also how it is selected.
    const t = e.target as HTMLElement;
    if (!t.closest(app.touch ? "input, textarea, [contenteditable='true']" : "input, textarea")) e.preventDefault();
  }}
/>

{#if failed}
  <div class="failed">{failed}</div>
{:else if app.init}
  {#if app.phone}
    <Mobile />
  {:else}
    <Desktop />
  {/if}
{/if}

{#if overlay?.kind === "switcher"}
  <Switcher tag={overlay.tag} initial={overlay.query} />
{:else if overlay?.kind === "palette"}
  <Palette />
{:else if overlay?.kind === "settings"}
  <Settings />
{:else if overlay?.kind === "directories"}
  <Directories />
{:else if overlay?.kind === "templates"}
  <Templates mode={overlay.mode} />
{:else if overlay?.kind === "tabs"}
  <Tabs />
{:else if overlay?.kind === "image"}
  <ImageViewer src={overlay.src} alt={overlay.alt} />
{/if}

{#if app.dialog}
  {#key app.dialog}
    <Dialog />
  {/key}
{/if}

<Menu />
<Notices />

{#if drag.active}
  <div class="ghost" style:left="{drag.x + 12}px" style:top="{drag.y + 12}px">{drag.title}</div>
{/if}

<style>
  .failed {
    padding: var(--space-8);
    color: var(--danger);
  }
  .ghost {
    position: fixed;
    z-index: 80;
    pointer-events: none;
    background: var(--bg-raised);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-control);
    box-shadow: var(--shadow);
    padding: var(--space-1) var(--space-2);
  }
</style>
