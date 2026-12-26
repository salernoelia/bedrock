<script lang="ts">
  import { app, openView } from "../lib/app.svelte";
  import { sync } from "../lib/sync.svelte";

  const LABEL = { idle: "", running: "Syncing", error: "Sync failed", confirm: "Confirm sync", offline: "Offline" };
</script>

{#if app.listing?.directory.sync && sync.state !== "idle"}
  <button class="sync" class:error={sync.state === "error"} title={sync.message} onclick={() => openView("synclog")}>
    {LABEL[sync.state]}
  </button>
{/if}

<style>
  .sync {
    border: none;
    background: none;
    color: var(--text-muted);
    font-size: var(--size-small);
    padding: 0 var(--space-1);
    cursor: pointer;
    white-space: nowrap;
  }
  .error {
    color: var(--danger);
  }
</style>
