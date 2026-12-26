<script lang="ts">
  import { app, openDaily, openPath, modeOf } from "../../lib/app.svelte";
  import { openItems } from "../../lib/menus";
  import { dailyNotes } from "./notes";
  import { showMenu } from "../../lib/menu.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import ListHeading from "../../lib/ui/ListHeading.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  // Grouped by month.
  const notes = $derived(dailyNotes(app.listing));
  const monthFmt = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
  const dayFmt = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric" });
  const months = $derived.by(() => {
    const out: Array<[string, typeof notes]> = [];
    for (const n of notes) {
      const key = monthFmt.format(n.date);
      const last = out[out.length - 1];
      if (last && last[0] === key) last[1].push(n);
      else out.push([key, [n]]);
    }
    return out;
  });
</script>

<ToolView>
  {#snippet bar()}
    <button class="btn grow" onclick={() => openDaily(-1)}>Yesterday</button>
    <button class="btn primary grow" onclick={() => openDaily(0)}>Today</button>
    <button class="btn grow" onclick={() => openDaily(1)}>Tomorrow</button>
  {/snippet}
  {#if notes.length === 0}
    <EmptyState message="No daily notes yet" />
  {/if}
  {#each months as [month, items] (month)}
    <ListHeading label={month} />
    {#each items as n (n.path)}
      <Row
        prefix={dayFmt.format(n.date)}
        label={n.name}
        title={n.path}
        active={n.path === app.activePath}
        onclick={(e) => openPath(n.path, modeOf(e))}
        oncontextmenu={(e) => showMenu(e, openItems(n.path))}
      />
    {/each}
  {/each}
</ToolView>
