<script lang="ts">
  import type { Snippet } from "svelte";

  // What a list or view shows when there is nothing in it, or why it cannot show anything.
  interface Props {
    message: string;
    tone?: "default" | "danger";
    /** Centered in the available space, for content views rather than sidebar lists. */
    center?: boolean;
    /** An action under the message, e.g. a button. */
    children?: Snippet;
  }
  let { message, tone = "default", center = false, children }: Props = $props();
</script>

<div class="empty" class:danger={tone === "danger"} class:center>
  <p>{message}</p>
  {#if children}{@render children()}{/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-3);
    padding: var(--space-2);
    color: var(--text-faint);
  }
  .center {
    height: 100%;
    align-items: center;
    justify-content: center;
    text-align: center;
    color: var(--text-muted);
  }
  p {
    margin: 0;
    line-height: var(--line-ui);
    overflow-wrap: anywhere;
  }
  .danger {
    color: var(--danger);
  }
</style>
