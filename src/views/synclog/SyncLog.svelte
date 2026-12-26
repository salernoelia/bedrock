<script lang="ts">
  import { commands } from "../../lib/bindings";
  import { app, attempt } from "../../lib/app.svelte";
  import { sync } from "../../lib/sync.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit", second: "2-digit" });
</script>

{#if !app.listing?.directory.sync}
  <ToolView><EmptyState message="Sync is off for this directory. Turn it on in settings." /></ToolView>
{:else}
  <ToolView>
    {#snippet bar()}
      <span class="grow truncate muted" title={sync.message}>{sync.message || "Up to date"}</span>
      {#if sync.state === "confirm"}
        <button class="btn danger" onclick={() => attempt(commands.syncNow(true))}>Apply deletions</button>
      {/if}
      <button class="btn" onclick={() => attempt(commands.syncNow(false))}>Sync now</button>
    {/snippet}
    {#if sync.log.length === 0}
      <EmptyState message="Nothing synced yet" />
    {/if}
    {#each [...sync.log].reverse() as e (e.at + e.message)}
      <div class="entry" class:error={e.error}><span class="meta">{time.format(e.at)}</span>{e.message}</div>
    {/each}
  </ToolView>
{/if}

<style>
  .entry {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-height: var(--row);
    padding: var(--space-1) var(--space-2);
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
  .entry .meta {
    flex: none;
  }
  .error {
    color: var(--danger);
  }
</style>
