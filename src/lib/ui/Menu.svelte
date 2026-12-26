<script lang="ts">
  import { app } from "../app.svelte";
  import { closeMenu, menu } from "../menu.svelte";

  // A popover at the pointer; on phones a sheet at the bottom, within reach of the thumb.
  const MARGIN = 4;
  let el: HTMLDivElement | undefined = $state();
  let pos = $state({ x: 0, y: 0 });

  $effect(() => {
    if (!menu.open || !el) return;
    const r = el.getBoundingClientRect();
    const fit = (at: number, size: number, space: number) => Math.max(MARGIN, Math.min(at, space - size - MARGIN));
    pos = { x: fit(menu.x, r.width, innerWidth), y: fit(menu.y, r.height, innerHeight) };
    el.focus({ preventScroll: true });
  });

  function pick(run: () => unknown) {
    closeMenu();
    void run();
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") closeMenu();
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const items = [...(el?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      const next = e.key === "ArrowDown" ? at + 1 : at < 0 ? -1 : at - 1;
      items.at(next % items.length)?.focus();
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window
  onmousedown={(e) => menu.open && !el?.contains(e.target as Node) && !app.phone && closeMenu()}
  onblur={closeMenu}
/>

{#if menu.open}
  {#if app.phone}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="scrim" onclick={closeMenu}></div>
  {/if}
  <div
    class="menu"
    class:sheet={app.phone}
    role="menu"
    tabindex="-1"
    bind:this={el}
    style:left={app.phone ? undefined : `${pos.x}px`}
    style:top={app.phone ? undefined : `${pos.y}px`}
    onkeydown={keydown}
  >
    {#each menu.items as item, i (i)}
      {#if "separator" in item}
        <div class="sep" role="separator"></div>
      {:else}
        <button role="menuitem" class:danger={item.danger} disabled={item.disabled} onclick={() => pick(item.run)}>
          {item.label}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 60;
    min-width: 200px;
    padding: var(--space-1);
    background: var(--bg-raised);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-surface);
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    /* Longer than the window (table menus on small screens): scrolls instead of running off it. */
    max-height: calc(100vh - 2 * var(--space-1));
    overflow-y: auto;
    outline: none;
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: var(--scrim);
  }
  .sheet {
    left: var(--space-2);
    right: var(--space-2);
    bottom: calc(max(var(--safe-bottom), var(--keyboard-height)) + var(--space-2));
    max-height: 70vh;
    animation: rise var(--motion-sheet) ease-out;
  }
  @keyframes rise {
    from {
      transform: translateY(100%);
    }
  }
  button {
    flex: none;
    text-align: left;
    border: none;
    background: transparent;
    padding: 0 var(--space-3);
    height: var(--control);
    border-radius: var(--radius-control);
    cursor: pointer;
  }
  button:hover,
  button:focus-visible {
    background: var(--bg-active);
    outline: none;
  }
  .danger {
    color: var(--danger);
  }
  button:disabled {
    color: var(--text-faint);
    cursor: default;
    background: none;
  }
  .sep {
    flex: none;
    height: 1px;
    background: var(--border-color);
    margin: var(--space-1) var(--space-2);
  }
</style>
