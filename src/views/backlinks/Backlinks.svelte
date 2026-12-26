<script lang="ts">
  import { commands, type Backlink } from "../../lib/bindings";
  import { app, openPath, modeOf } from "../../lib/app.svelte";
  import { stem } from "../../lib/paths";
  import { inlineHtml } from "../../editor/widgets";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import ListHeading from "../../lib/ui/ListHeading.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  interface Props {
    notePath?: string;
    embedded?: boolean;
  }
  let { notePath, embedded = false }: Props = $props();
  const path = $derived(notePath ?? app.activePath);
  let links = $state<Backlink[]>([]);

  $effect(() => {
    void app.indexVersion;
    const p = path;
    if (!p || !app.listing) {
      links = [];
      return;
    }
    void commands
      .backlinks(p)
      .then((l) => (links = l))
      .catch(() => (links = []));
  });

  const grouped = $derived.by(() => {
    const m = new Map<string, Backlink[]>();
    for (const l of links) m.set(l.source, [...(m.get(l.source) ?? []), l]);
    return [...m];
  });

  const open = (l: Backlink, e: MouseEvent) => openPath(l.source, modeOf(e), { line: l.line });
</script>

{#snippet list()}
  {#if !path}
    <EmptyState message="No note open" />
  {:else if grouped.length === 0}
    <EmptyState message="No backlinks" />
  {:else}
    {#each grouped as [source, items] (source)}
      <Row label={stem(source)} strong title={source} onclick={(e) => openPath(source, modeOf(e))} />
      {#each items as l (l.line)}
        <Row depth={1} quiet onclick={(e) => open(l, e)}>{@html inlineHtml(l.context)}</Row>
      {/each}
    {/each}
  {/if}
{/snippet}

{#if embedded}
  <div class="embedded">
    <ListHeading label="Linked mentions" />
    {@render list()}
  </div>
{:else}
  <ToolView>{@render list()}</ToolView>
{/if}

<style>
  .embedded {
    user-select: none;
    -webkit-user-select: none;
  }
</style>
