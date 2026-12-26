<script lang="ts">
  import { commands, type TagCount } from "../../lib/bindings";
  import { app, openSwitcherForTag, saveSettings } from "../../lib/app.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  let tags = $state<TagCount[]>([]);
  let open = $state<Record<string, boolean>>({});

  $effect(() => {
    void app.indexVersion;
    if (!app.listing) return;
    void commands
      .tags()
      .then((t) => (tags = t))
      .catch(() => (tags = []));
  });

  interface Node {
    name: string;
    full: string;
    count: number;
    children: Node[];
  }

  const tree = $derived.by(() => {
    const root: Node[] = [];
    for (const t of tags) {
      let level = root;
      let full = "";
      for (const part of t.name.split("/")) {
        full = full ? `${full}/${part}` : part;
        let n = level.find((x) => x.name.toLowerCase() === part.toLowerCase());
        if (!n) {
          n = { name: part, full, count: 0, children: [] };
          level.push(n);
        }
        if (full.toLowerCase() === t.name.toLowerCase()) n.count += t.count;
        level = n.children;
      }
    }
    const byCount = app.settings?.tagsSortByCount ?? false;
    const total = (n: Node): number => n.count + n.children.reduce((s, c) => s + total(c), 0);
    const sort = (nodes: Node[]) => {
      nodes.sort((a, b) => (byCount ? total(b) - total(a) : a.name.localeCompare(b.name)));
      nodes.forEach((n) => sort(n.children));
    };
    sort(root);
    return root;
  });

  function toggleSort() {
    if (!app.settings) return;
    app.settings.tagsSortByCount = !app.settings.tagsSortByCount;
    void saveSettings();
  }
</script>

{#snippet node(n: Node, depth: number)}
  <Row
    label={n.name}
    title={n.full}
    meta={n.count ? String(n.count) : undefined}
    {depth}
    expanded={n.children.length ? !!open[n.full] : undefined}
    leaf={!n.children.length}
    ontoggle={() => (open[n.full] = !open[n.full])}
    onclick={() => openSwitcherForTag(n.full)}
  />
  {#if open[n.full]}
    {#each n.children as c (c.full)}
      {@render node(c, depth + 1)}
    {/each}
  {/if}
{/snippet}

<ToolView align="end">
  {#snippet bar()}
    <button class="btn ghost compact" onclick={toggleSort}>
      {app.settings?.tagsSortByCount ? "By count" : "By name"}
    </button>
  {/snippet}
  {#if tree.length === 0}
    <EmptyState message="No tags" />
  {/if}
  {#each tree as n (n.full)}
    {@render node(n, 0)}
  {/each}
</ToolView>
