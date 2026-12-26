<script lang="ts">
  import { app } from "../lib/app.svelte";
</script>

<div class="notices" aria-live="polite">
  {#each app.notices as n (n.id)}
    <div class="notice" class:error={n.error}>{n.message}</div>
  {/each}
</div>

<style>
  .notices {
    position: fixed;
    right: var(--space-4);
    top: calc(var(--tab-height) + var(--space-2) + var(--safe-top));
    z-index: 70;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    max-width: min(360px, calc(100vw - var(--space-8)));
    pointer-events: none;
  }
  .notice {
    background: var(--bg-raised);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-surface);
    box-shadow: var(--shadow);
    padding: var(--space-2) var(--space-3);
  }
  .error {
    border-color: var(--danger);
  }
</style>
