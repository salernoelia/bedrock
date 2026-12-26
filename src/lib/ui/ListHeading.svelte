<script lang="ts">
  import type { Snippet } from "svelte";

  // A group label inside a list (a day, a month, a task section). Sentence case, never uppercase.
  interface Props {
    label: string;
    tone?: "default" | "danger";
    /** Right-aligned content, such as a count or a small action. */
    trailing?: Snippet;
  }
  let { label, tone = "default", trailing }: Props = $props();
</script>

<div class="list-heading" class:danger={tone === "danger"}>
  <span class="truncate">{label}</span>
  {#if trailing}<span class="trailing">{@render trailing()}</span>{/if}
</div>

<style>
  .list-heading {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--row);
    padding: 0 var(--space-2);
    color: var(--text-muted);
  }
  .list-heading:not(:first-child) {
    margin-top: var(--space-2);
  }
  .danger {
    color: var(--danger);
  }
  .trailing {
    margin-left: auto;
    flex: none;
    display: flex;
    align-items: center;
  }
</style>
