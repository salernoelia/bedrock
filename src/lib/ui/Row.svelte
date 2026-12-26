<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";

  // The one list row: files, outline, tags, search hits, tasks, events, contacts, recent notes.
  // Single line, truncating label, optional trailing meta. Other attributes (data-*, oncontextmenu,
  // onpointerdown) go to the row element.
  interface Props extends Omit<HTMLAttributes<HTMLDivElement>, "children" | "onclick" | "title"> {
    /** Main text; truncates with an ellipsis. */
    label?: string;
    /** Rich label content instead of `label` (highlights, inline markup). */
    children?: Snippet;
    /** Fixed-width leading text inside the clickable area, e.g. a time or a weekday. */
    prefix?: string;
    /** Trailing secondary content inside the clickable area: a count, a date, a folder, a hotkey. */
    meta?: string | Snippet;
    /** Controls before the clickable area, e.g. a checkbox. */
    lead?: Snippet;
    /** Controls after the clickable area, e.g. a close button. */
    trailing?: Snippet;
    /** Tree nesting level; each level indents by `--indent`. */
    depth?: number;
    /** Tree rows: open state of the caret. Leave undefined for rows without children. */
    expanded?: boolean;
    /** Tree rows without children still reserve the caret space so names line up. */
    leaf?: boolean;
    ontoggle?: () => void;
    active?: boolean;
    /** Accent tint, e.g. a drop target. */
    highlight?: boolean;
    /** Muted text until hovered, for navigation lists such as the file tree and outline. */
    quiet?: boolean;
    strong?: boolean;
    faint?: boolean;
    done?: boolean;
    /** Fixed pixel height, required inside a VirtualList. */
    height?: number;
    title?: string;
    onclick?: (e: MouseEvent) => void;
  }
  let {
    label = "",
    children,
    prefix,
    meta,
    lead,
    trailing,
    depth = 0,
    expanded,
    leaf = false,
    ontoggle,
    active = false,
    highlight = false,
    quiet = false,
    strong = false,
    faint = false,
    done = false,
    height,
    title,
    onclick,
    ...rest
  }: Props = $props();
  const tree = $derived(expanded !== undefined || leaf);
</script>

{#snippet body()}
  {#if prefix}<span class="prefix">{prefix}</span>{/if}
  <span class="label">
    {#if children}{@render children()}{:else}{label}{/if}
  </span>
  {#if typeof meta === "string"}<span class="meta">{meta}</span>{:else if meta}{@render meta()}{/if}
{/snippet}

<div
  class="row"
  class:active
  class:highlight
  class:quiet
  class:strong
  class:faint
  class:done
  class:tree
  style:height={height ? `${height}px` : undefined}
  style:--depth={depth}
  {...rest}
>
  {#if tree}
    {#if expanded !== undefined}
      <button
        class="caret"
        class:open={expanded}
        tabindex="-1"
        aria-label={expanded ? "Collapse" : "Expand"}
        onclick={(e) => (ontoggle ? ontoggle() : onclick?.(e))}
      >
        <ChevronRight size={14} />
      </button>
    {:else}
      <span class="caret"></span>
    {/if}
  {/if}
  {#if lead}<span class="lead">{@render lead()}</span>{/if}
  {#if onclick}
    <button class="main" {title} aria-expanded={expanded} {onclick}>{@render body()}</button>
  {:else}
    <span class="main static" {title}>{@render body()}</span>
  {/if}
  {#if trailing}<span class="trailing">{@render trailing()}</span>{/if}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    min-height: var(--row);
    min-width: 0;
    padding-left: calc(var(--depth) * var(--indent));
    border-radius: var(--radius-control);
    color: var(--text);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row:has(> .static):hover {
    background: none;
  }
  .row.active {
    background: var(--bg-active);
  }
  .row.highlight {
    background: var(--accent-soft);
  }
  .quiet {
    color: var(--text-muted);
  }
  .quiet:hover,
  .quiet.active {
    color: var(--text);
  }
  .strong {
    font-weight: var(--weight-strong);
  }
  .faint,
  .faint:hover {
    color: var(--text-faint);
  }
  .done .label {
    color: var(--text-faint);
    text-decoration: line-through;
  }
  .caret {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--indent);
    height: var(--row);
    margin-left: var(--space-1);
    padding: 0;
    border: none;
    background: none;
    color: var(--text-faint);
    cursor: pointer;
  }
  span.caret {
    cursor: default;
  }
  .caret.open :global(svg) {
    transform: rotate(90deg);
  }
  .lead {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding-left: var(--space-2);
  }
  .main {
    flex: 1 1 auto;
    align-self: stretch;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    border: none;
    border-radius: inherit;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .main.static {
    cursor: default;
  }
  .tree .main {
    padding-left: var(--space-1);
  }
  .prefix {
    flex: none;
    width: var(--prefix-width, 64px);
    color: var(--text-muted);
    font-size: var(--size-small);
    font-weight: normal;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .label {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .main .meta {
    font-weight: normal;
  }
  .trailing {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding-right: var(--space-1);
  }
</style>
