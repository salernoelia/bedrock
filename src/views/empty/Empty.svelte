<script lang="ts">
  import { run, hotkeys } from "../../commands";
  import { app, fileInfo, openPath, modeOf } from "../../lib/app.svelte";
  import { dailyNotes } from "../daily/notes";
  import { parent, stem } from "../../lib/paths";
  import { label } from "../../lib/keys";
  import Row from "../../lib/ui/Row.svelte";
  import ListHeading from "../../lib/ui/ListHeading.svelte";

  const recent = $derived((app.ws?.recent ?? []).filter((p) => fileInfo(p)).slice(0, 5));
  const daily = $derived(dailyNotes(app.listing).slice(0, 5));
  const actions = [
    ["new-note", "New note"],
    ["today", "Today's note"],
    ["switcher", "Go to file"],
  ] as const;
</script>

<div class="start">
  <div class="block">
    {#each actions as [id, title] (id)}
      {@const key = hotkeys(id)[0]}
      <Row label={title} onclick={() => run(id)}>
        {#snippet meta()}
          {#if key && !app.touch}<kbd>{label(key)}</kbd>{/if}
        {/snippet}
      </Row>
    {/each}
  </div>
  {#if daily.length}
    <div class="block">
      <ListHeading label="Daily notes" />
      {#each daily as f (f.path)}
        <Row label={f.name} title={f.path} onclick={(e) => openPath(f.path, modeOf(e))} />
      {/each}
    </div>
  {/if}
  {#if recent.length}
    <div class="block">
      <ListHeading label="Recent" />
      {#each recent as p (p)}
        <Row label={stem(p)} meta={parent(p) || undefined} title={p} onclick={(e) => openPath(p, modeOf(e))} />
      {/each}
    </div>
  {/if}
</div>

<style>
  .start {
    height: 100%;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: safe center;
    gap: var(--space-6);
    padding: var(--space-6) var(--space-6) calc(var(--space-6) + var(--covered));
  }
  .block {
    width: min(360px, 100%);
    display: flex;
    flex-direction: column;
    flex: none;
  }
</style>
