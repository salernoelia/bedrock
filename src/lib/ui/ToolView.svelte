<script lang="ts">
  import type { Snippet } from "svelte";

  // The frame of every sidebar view: an optional fixed bar and a body that owns the scrolling.
  interface Props {
    children: Snippet;
    /** Controls above the content; they never scroll away. Items wrap; `.grow` and `.full` size them. */
    bar?: Snippet;
    /** Horizontal placement of the bar's items. */
    align?: "start" | "center" | "end";
    /** False when the content scrolls itself (a VirtualList). */
    scroll?: boolean;
    oncontextmenu?: (e: MouseEvent) => void;
    /** Highlights the body, e.g. as a drop target. */
    highlight?: boolean;
  }
  let { children, bar, align = "start", scroll = true, oncontextmenu, highlight = false }: Props = $props();
</script>

<div class="tool-view">
  {#if bar}
    <div class="bar {align}">{@render bar()}</div>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" class:scroll class:barless={!bar} class:highlight {oncontextmenu}>
    {@render children()}
  </div>
</div>

<style>
  .tool-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
  }
  .bar {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2);
    min-width: 0;
  }
  .bar.center {
    justify-content: center;
    gap: var(--space-1);
  }
  .bar.end {
    justify-content: flex-end;
  }
  .body {
    flex: 1 1 auto;
    min-height: 0;
    min-width: 0;
    padding: 0 var(--space-2) var(--space-2);
    overflow: hidden;
  }
  .body.barless {
    padding-top: var(--space-2);
  }
  .body.scroll {
    overflow-y: auto;
  }
  .body:not(.scroll) {
    display: flex;
    flex-direction: column;
    padding-bottom: 0;
  }
  .body.highlight {
    background: var(--accent-soft);
  }
</style>
