<script lang="ts">
  import Minus from "@lucide/svelte/icons/minus";
  import Plus from "@lucide/svelte/icons/plus";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import X from "@lucide/svelte/icons/x";
  import { app } from "../lib/app.svelte";

  let { src, alt = "" }: { src: string; alt?: string } = $props();

  const MIN_ZOOM = 0.25;
  const MAX_ZOOM = 5;
  const clamp = (z: number) => Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.round(z * 100) / 100));

  let zoom = $state(1);
  let panX = $state(0);
  let panY = $state(0);
  let dragging = $state(false);
  let pointers = new Map<number, { x: number; y: number }>();
  let dragOrigin = { x: 0, y: 0, panX: 0, panY: 0 };
  let pinchStart = { dist: 0, zoom: 1 };

  const close = () => (app.overlay = null);

  function setZoom(next: number) {
    zoom = clamp(next);
    if (zoom <= 1) {
      panX = 0;
      panY = 0;
    }
  }

  function reset() {
    zoom = 1;
    panX = 0;
    panY = 0;
  }

  function toggleZoom() {
    if (zoom > 1) reset();
    else setZoom(2);
  }

  function onwheel(e: WheelEvent) {
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
    setZoom(zoom * factor);
  }

  function pointerDistance(): number {
    const [a, b] = [...pointers.values()];
    if (!a || !b) return 0;
    return Math.hypot(b.x - a.x, b.y - a.y);
  }

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0 && e.pointerType === "mouse") return;
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    if (pointers.size === 2) {
      dragging = false;
      pinchStart = { dist: pointerDistance(), zoom };
    } else if (pointers.size === 1 && zoom > 1) {
      dragging = true;
      dragOrigin = { x: e.clientX, y: e.clientY, panX, panY };
    }
  }

  function onpointermove(e: PointerEvent) {
    if (!pointers.has(e.pointerId)) return;
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pointers.size === 2 && pinchStart.dist > 0) {
      setZoom(pinchStart.zoom * (pointerDistance() / pinchStart.dist));
    } else if (dragging && pointers.size === 1 && zoom > 1) {
      panX = dragOrigin.panX + (e.clientX - dragOrigin.x);
      panY = dragOrigin.panY + (e.clientY - dragOrigin.y);
    }
  }

  function onpointerup(e: PointerEvent) {
    pointers.delete(e.pointerId);
    if (pointers.size < 2) pinchStart.dist = 0;
    if (pointers.size === 0) dragging = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === "+" || e.key === "=") {
      e.preventDefault();
      setZoom(zoom + 0.25);
    } else if (e.key === "-") {
      e.preventDefault();
      setZoom(zoom - 0.25);
    } else if (e.key === "0") {
      e.preventDefault();
      reset();
    }
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<div
  class="viewer"
  role="dialog"
  aria-modal="true"
  aria-label={alt || "Image viewer"}
  tabindex="-1"
  onclick={(e) => {
    if (e.target === e.currentTarget) close();
  }}
>
  <header>
    <span class="caption truncate">{alt}</span>
    <div class="controls">
      <button type="button" aria-label="Zoom out" title="Zoom out" onclick={() => setZoom(zoom - 0.25)}>
        <Minus size={18} strokeWidth={1.75} />
      </button>
      <button type="button" class="pct" aria-label="Reset zoom" title="Reset zoom" onclick={reset}>
        {Math.round(zoom * 100)}%
      </button>
      <button type="button" aria-label="Zoom in" title="Zoom in" onclick={() => setZoom(zoom + 0.25)}>
        <Plus size={18} strokeWidth={1.75} />
      </button>
      {#if zoom !== 1}
        <button type="button" aria-label="Fit to screen" title="Fit to screen" onclick={reset}>
          <RotateCcw size={16} strokeWidth={1.75} />
        </button>
      {/if}
      <button type="button" aria-label="Close" title="Close" onclick={close}>
        <X size={20} strokeWidth={1.75} />
      </button>
    </div>
  </header>

  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="stage"
    class:zoomed={zoom > 1}
    class:dragging
    {onwheel}
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={onpointerup}
    onclick={(e) => {
      if (e.target === e.currentTarget) close();
    }}
  >
    <img
      {src}
      {alt}
      draggable="false"
      style:transform="translate({panX}px, {panY}px) scale({zoom})"
      ondblclick={(e) => {
        e.stopPropagation();
        toggleZoom();
      }}
    />
  </div>
</div>

<style>
  .viewer {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    flex-direction: column;
    background: var(--viewer-bg);
    color: var(--viewer-fg);
    padding: var(--safe-top) var(--safe-right) var(--safe-bottom) var(--safe-left);
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    z-index: 1;
  }
  .caption {
    min-width: 0;
    font-size: var(--size-ui);
    color: var(--viewer-fg);
  }
  .controls {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-1);
    border-radius: var(--radius-pill);
    background: var(--viewer-surface);
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: var(--control);
    height: var(--control);
    padding: 0 var(--space-1);
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--viewer-fg);
    cursor: pointer;
    font-size: var(--size-small);
    font-variant-numeric: tabular-nums;
  }
  button:hover {
    background: var(--viewer-surface-hover);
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
    overflow: hidden;
    padding: var(--space-4);
    touch-action: none;
    user-select: none;
  }
  .stage.zoomed {
    cursor: grab;
  }
  .stage.dragging {
    cursor: grabbing;
  }
  img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    transition: transform var(--motion-sheet) ease-out;
    will-change: transform;
  }
  .stage.dragging img {
    transition: none;
  }
</style>
