<script lang="ts">
  import Self from "./NodeView.svelte";
  import GroupView from "./GroupView.svelte";
  import { scheduleWorkspaceSave } from "../lib/app.svelte";
  import { proportions, type Node } from "./model";

  interface Props {
    node: Node;
    dock?: boolean;
    inset?: number;
    insetRight?: number;
  }
  let { node, dock = false, inset = 0, insetRight = 0 }: Props = $props();
  let el: HTMLDivElement | undefined = $state();
  const grow = $derived(node.kind === "split" ? proportions(node.sizes.slice(0, node.children.length)) : []);

  function resize(e: PointerEvent, i: number) {
    if (node.kind !== "split" || !el) return;
    const split = node;
    const row = split.direction === "row";
    const total = row ? el.clientWidth : el.clientHeight;
    const sum = split.sizes.reduce((a, b) => a + b, 0);
    const startPos = row ? e.clientX : e.clientY;
    const a0 = split.sizes[i] ?? 1;
    const b0 = split.sizes[i + 1] ?? 1;
    const move = (ev: PointerEvent) => {
      const delta = (((row ? ev.clientX : ev.clientY) - startPos) / total) * sum;
      const min = sum * 0.1;
      const a = Math.max(min, Math.min(a0 + b0 - min, a0 + delta));
      split.sizes[i] = a;
      split.sizes[i + 1] = a0 + b0 - a;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener(
      "pointerup",
      () => {
        window.removeEventListener("pointermove", move);
        scheduleWorkspaceSave();
      },
      { once: true },
    );
  }
</script>

{#if node.kind === "group"}
  <GroupView group={node} {dock} {inset} {insetRight} />
{:else}
  <div class="split" class:column={node.direction === "column"} bind:this={el}>
    {#each node.children as child, i (child.id)}
      <div class="cell" style:flex-grow={grow[i] ?? 1}>
        <Self
          node={child}
          {dock}
          inset={i === 0 ? inset : 0}
          insetRight={node.direction === "column"
            ? i === 0
              ? insetRight
              : 0
            : i === node.children.length - 1
              ? insetRight
              : 0}
        />
      </div>
      {#if i < node.children.length - 1}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="gutter" onpointerdown={(e) => resize(e, i)}></div>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .split {
    display: flex;
    height: 100%;
    width: 100%;
  }
  .split.column {
    flex-direction: column;
  }
  .cell {
    flex-basis: 0;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .cell > :global(*) {
    flex: 1 1 0;
    min-width: 0;
  }
  .gutter {
    flex: 0 0 var(--gutter);
    cursor: col-resize;
    touch-action: none;
  }
  .column > .gutter {
    cursor: row-resize;
  }
</style>
