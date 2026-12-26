<script lang="ts">
  // The tabs of a group, stacked with the active one in front. Shared by both shells, so a view that
  // fails is contained the same way everywhere.
  import { reportError } from "../lib/errors";
  import { view } from "../views/registry";
  import Empty from "../views/empty/Empty.svelte";
  import type { Group } from "./model";

  let { group, dock = false }: { group: Group; dock?: boolean } = $props();
</script>

{#each group.tabs as t, i (t.id)}
  {@const Component = view(t.view).component}
  <div class="pane" class:hidden={i !== group.active}>
    {#key `${t.view}:${String(t.state.path ?? "")}`}
      <svelte:boundary onerror={(e) => reportError(e)}>
        <Component tab={t} groupId={group.id} />
        {#snippet failed(_error, reset)}
          <div class="failed">
            <span>This view failed to load.</span><button class="btn" onclick={reset}>Reload</button>
          </div>
        {/snippet}
      </svelte:boundary>
    {/key}
  </div>
{/each}
{#if group.tabs.length === 0 && !dock}
  <div class="pane"><Empty /></div>
{/if}

<style>
  .pane {
    position: absolute;
    inset: 0;
  }
  .hidden {
    display: none;
  }
  .failed {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }
</style>
