<script lang="ts">
  import { untrack } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import Maximize2 from "@lucide/svelte/icons/maximize-2";
  import Minus from "@lucide/svelte/icons/minus";
  import Plus from "@lucide/svelte/icons/plus";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import { app, openImageViewer } from "../../lib/app.svelte";
  import { basename, isLoose } from "../../lib/paths";
  import type { Tab } from "../../workspace/model";

  let { tab }: { tab: Tab } = $props();
  const path = untrack(() => tab.state.path as string);
  const alt = basename(path);
  const src = $derived(convertFileSrc(isLoose(path) ? path : `${app.listing?.directory.path ?? ""}/${path}`));

  let zoom = $state(1);
  const clamp = (z: number) => Math.max(0.25, Math.min(5, Math.round(z * 100) / 100));
  const setZoom = (next: number) => (zoom = clamp(next));
  const fullscreen = () => openImageViewer(src, alt);
</script>

<div class="image-view">
  <div class="bar">
    <span class="name truncate">{alt}</span>
    <div class="controls">
      <button type="button" aria-label="Zoom out" title="Zoom out" onclick={() => setZoom(zoom - 0.25)}>
        <Minus size={16} strokeWidth={1.75} />
      </button>
      <button type="button" class="pct" aria-label="Reset zoom" title="Reset zoom" onclick={() => (zoom = 1)}>
        {Math.round(zoom * 100)}%
      </button>
      <button type="button" aria-label="Zoom in" title="Zoom in" onclick={() => setZoom(zoom + 0.25)}>
        <Plus size={16} strokeWidth={1.75} />
      </button>
      {#if zoom !== 1}
        <button type="button" aria-label="Fit to screen" title="Fit to screen" onclick={() => (zoom = 1)}>
          <RotateCcw size={15} strokeWidth={1.75} />
        </button>
      {/if}
      <button type="button" aria-label="View fullscreen" title="View fullscreen" onclick={fullscreen}>
        <Maximize2 size={16} strokeWidth={1.75} />
      </button>
    </div>
  </div>
  <div class="stage">
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
    <img
      {src}
      {alt}
      class:zoomed={zoom > 1}
      style:transform={zoom === 1 ? undefined : `scale(${zoom})`}
      onclick={fullscreen}
    />
  </div>
</div>

<style>
  .image-view {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4);
    border-bottom: var(--border) solid var(--border-color);
    background: var(--bg);
  }
  .name {
    min-width: 0;
    font-size: var(--size-ui);
    color: var(--text-muted);
  }
  .controls {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: var(--icon-button);
    height: var(--icon-button);
    padding: 0 var(--space-1);
    border: none;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    font-size: var(--size-small);
    font-variant-numeric: tabular-nums;
  }
  button:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .pct {
    padding: 0 var(--space-2);
  }
  .stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: auto;
    padding: var(--space-4);
  }
  img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    cursor: zoom-in;
    transform-origin: center center;
    border-radius: var(--radius-control);
  }
  img.zoomed {
    transform-origin: top left;
  }
</style>
