<script lang="ts" generics="T">
  import type { Snippet } from "svelte";
  import VirtualList from "./VirtualList.svelte";

  interface Props {
    items: T[];
    query: string;
    placeholder: string;
    row: Snippet<[T, boolean]>;
    onselect: (item: T, e: KeyboardEvent | MouseEvent) => void;
    onkey?: (e: KeyboardEvent) => boolean;
    empty?: string;
    footer?: Snippet;
  }
  let { items, query = $bindable(), placeholder, row, onselect, onkey, empty = "No results", footer }: Props = $props();
  let selected = $state(0);
  // Only keyboard moves scroll the list; hovering just highlights.
  let scrollTo = $state(0);
  const rowHeight = $derived(document.documentElement.hasAttribute("data-touch") ? 48 : 36);

  const VISIBLE = 10;
  const PAD = 4;
  $effect(() => {
    void items;
    selected = 0;
    scrollTo = 0;
  });

  function key(e: KeyboardEvent) {
    if (e.isComposing || onkey?.(e)) return;
    if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n"))
      scrollTo = selected = Math.min(items.length - 1, selected + 1);
    else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) scrollTo = selected = Math.max(0, selected - 1);
    else if (e.key === "Enter") {
      const item = items[selected];
      if (item !== undefined) onselect(item, e);
    } else return;
    e.preventDefault();
  }
</script>

<input
  class="query"
  bind:value={query}
  {placeholder}
  onkeydown={key}
  spellcheck="false"
  autocomplete="off"
  autocapitalize="off"
  autocorrect="off"
  enterkeyhint="go"
/>
<div
  class="list"
  class:filled={items.length > 0}
  style:height="{items.length ? Math.min(items.length, VISIBLE) * rowHeight + 2 * PAD : 0}px"
  style:padding="{PAD}px"
>
  <VirtualList {items} {rowHeight} selected={scrollTo}>
    {#snippet line(item: T, i: number)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="item"
        class:selected={i === selected}
        style:height="{rowHeight}px"
        role="option"
        aria-selected={i === selected}
        tabindex="-1"
        onmousemove={() => (selected = i)}
        onclick={(e) => onselect(item, e)}
      >
        {@render row(item, i === selected)}
      </div>
    {/snippet}
  </VirtualList>
</div>
{#if items.length === 0 && empty}
  <div class="empty">{empty}</div>
{/if}
{#if footer}
  <div class="footer">{@render footer()}</div>
{/if}

<style>
  .query {
    flex: none;
    border: none;
    border-bottom: var(--border) solid var(--border-color);
    background: transparent;
    height: var(--bar);
    padding: 0 var(--space-4);
    font-size: var(--size-input);
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }
  .query::placeholder {
    color: var(--text-faint);
  }
  .list {
    flex: none;
    box-sizing: border-box;
  }
  :global(.phone) .list.filled {
    flex: 1 1 auto;
    height: auto !important;
    min-height: 0;
  }
  .item {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-2);
    box-sizing: border-box;
    border-radius: var(--radius-control);
    cursor: pointer;
    overflow: hidden;
    white-space: nowrap;
  }
  .item.selected {
    background: var(--bg-active);
  }
  /* Touch has no keyboard selection: rows only respond to the press. */
  :global(:root[data-touch]) .item.selected {
    background: none;
  }
  :global(:root[data-touch]) .item:active {
    background: var(--bg-active);
  }
  .empty {
    padding: var(--space-4);
    color: var(--text-muted);
  }
  .footer {
    flex: none;
    border-top: var(--border) solid var(--border-color);
    padding: var(--space-3) var(--space-4);
    align-items: center;
    color: var(--text-muted);
    font-size: var(--size-small);
    display: flex;
    gap: var(--space-4);
  }
</style>
