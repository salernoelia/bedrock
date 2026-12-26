<script lang="ts">
  import { app, openPath } from "../../lib/app.svelte";
  import { editors } from "../../editor/registry";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  const headings = $derived(app.meta?.headings ?? []);
  const minLevel = $derived(Math.min(...headings.map((h) => h.level), 6));
  let current = $state(0);

  // The heading above the cursor of the active note, polled cheaply on selection changes.
  $effect(() => {
    const path = app.activePath;
    const handle = [...editors.values()].find((h) => h.path === path);
    if (!handle) return;
    const update = () => {
      const line = handle.view.state.doc.lineAt(handle.view.state.selection.main.head).number;
      let idx = -1;
      headings.forEach((h, i) => {
        if (h.line <= line) idx = i;
      });
      current = idx;
    };
    update();
    const dom = handle.view.contentDOM;
    dom.addEventListener("keyup", update);
    dom.addEventListener("mouseup", update);
    return () => {
      dom.removeEventListener("keyup", update);
      dom.removeEventListener("mouseup", update);
    };
  });
</script>

<ToolView>
  {#if headings.length === 0}
    <EmptyState message="No headings" />
  {/if}
  {#each headings as h, i (i)}
    <Row
      label={h.text}
      title={h.text}
      depth={h.level - minLevel}
      quiet
      active={i === current}
      onclick={() => app.activePath && openPath(app.activePath, "current", { line: h.line })}
    />
  {/each}
</ToolView>
