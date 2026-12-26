<script lang="ts">
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import Redo2 from "@lucide/svelte/icons/redo-2";
  import IndentIncrease from "@lucide/svelte/icons/indent-increase";
  import IndentDecrease from "@lucide/svelte/icons/indent-decrease";
  import SquareCheck from "@lucide/svelte/icons/square-check";
  import List from "@lucide/svelte/icons/list";
  import Heading from "@lucide/svelte/icons/heading";
  import Bold from "@lucide/svelte/icons/bold";
  import Italic from "@lucide/svelte/icons/italic";
  import Highlighter from "@lucide/svelte/icons/highlighter";
  import Brackets from "@lucide/svelte/icons/brackets";
  import Link from "@lucide/svelte/icons/link";
  import Hash from "@lucide/svelte/icons/hash";
  import Image from "@lucide/svelte/icons/image";
  import ClipboardPaste from "@lucide/svelte/icons/clipboard-paste";
  import Code from "@lucide/svelte/icons/code";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { command, run } from "../../commands";
  import { hideKeyboard, keepFocus } from "../../lib/keyboard.svelte";

  let { typing }: { typing: "text" | "table" } = $props();

  const text = [
    ["undo", Undo2],
    ["redo", Redo2],
    ["toggle-checkbox", SquareCheck],
    ["bullet-list", List],
    ["insert-image", Image],
    ["paste-image", ClipboardPaste],
    ["indent", IndentIncrease],
    ["outdent", IndentDecrease],
    ["heading", Heading],
    ["bold", Bold],
    ["italic", Italic],
    ["highlight", Highlighter],
    ["insert-wikilink", Brackets],
    ["insert-tag", Hash],
    ["insert-link", Link],
    ["code", Code],
  ] as const;
  // Words, because no icon tells a new row from a new column at a glance.
  const table = [
    ["table-row-below", "Add row"],
    ["table-col-right", "Add column"],
    ["table-row-up", "Move up"],
    ["table-row-down", "Move down"],
    ["table-row-delete", "Delete row"],
    ["table-col-delete", "Delete column"],
  ] as const;
</script>

<!-- Buttons act on release, so a swipe along the bar scrolls it and never presses one. -->
<div class="toolbar" role="toolbar" aria-label="Formatting" tabindex="-1" use:keepFocus>
  <div class="scroll">
    {#if typing === "table"}
      {#each table as [id, label] (id)}
        <button class="words" onclick={() => run(id)}>{label}</button>
      {/each}
    {:else}
      {#each text as [id, Icon] (id)}
        <button aria-label={command(id)?.title} onclick={() => run(id)}><Icon size={20} strokeWidth={1.75} /></button>
      {/each}
    {/if}
  </div>
  <button class="hide" aria-label="Hide keyboard" onclick={hideKeyboard}>
    <ChevronDown size={20} strokeWidth={1.75} />
  </button>
</div>

<style>
  .toolbar {
    flex: none;
    display: flex;
    height: var(--toolbar);
    margin: var(--space-1) var(--space-2) var(--space-2);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-pill);
    background: var(--bg-raised);
    box-shadow: var(--shadow-low);
    overflow: hidden;
  }
  .scroll {
    flex: 1;
    min-width: 0;
    display: flex;
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior: contain;
    touch-action: pan-x;
    scrollbar-width: none;
  }
  button {
    flex: none;
    min-width: var(--control);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: none;
    color: var(--text-muted);
  }
  .words {
    padding: 0 var(--space-3);
  }
  .hide {
    border-left: var(--border) solid var(--border-color);
  }
  button:active {
    background: var(--bg-active);
    color: var(--text);
  }
</style>
