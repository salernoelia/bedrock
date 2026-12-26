<script lang="ts">
  import type { Snippet } from "svelte";

  // A titled group of setting rows on one surface, as in the system settings apps.
  interface Props {
    title?: string;
    /** Muted note under the group, for what applies to all of its rows. */
    note?: string;
    children: Snippet;
    /** Content after the group's surface, such as add buttons. */
    after?: Snippet;
  }
  let { title, note, children, after }: Props = $props();
</script>

<section class="group">
  {#if title}<h3>{title}</h3>{/if}
  <div class="surface">{@render children()}</div>
  {#if note}<p class="note">{note}</p>{/if}
  {#if after}<div class="after">{@render after()}</div>{/if}
</section>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }
  h3 {
    margin: 0;
    padding: 0 var(--space-1);
    font-size: var(--size-ui);
    font-weight: var(--weight-strong);
    color: var(--text);
  }
  .surface {
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--bg);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-surface);
    overflow: hidden;
  }
  .surface:empty {
    display: none;
  }
  .note {
    margin: 0;
    padding: 0 var(--space-1);
    color: var(--text-muted);
    font-size: var(--size-small);
    line-height: var(--line-ui);
  }
  .after {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
