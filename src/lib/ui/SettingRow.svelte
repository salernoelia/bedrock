<script lang="ts">
  import type { Snippet } from "svelte";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";

  // One setting: label (and an optional description under it) on the left, its control on the right.
  // `toggle` makes the whole row a label for a checkbox control; `onclick` makes it a navigation row.
  interface Props {
    label: string;
    description?: string;
    /** The control, right-aligned. Text inputs take `--setting-control` width. */
    children?: Snippet;
    /** Leading decoration that carries information, such as a calendar's color. */
    lead?: Snippet;
    toggle?: boolean;
    onclick?: () => void;
    tone?: "default" | "accent" | "danger";
  }
  let { label, description, children, lead, toggle = false, onclick, tone = "default" }: Props = $props();
</script>

{#snippet body()}
  {#if lead}<span class="lead">{@render lead()}</span>{/if}
  <span class="text">
    <span class="label" class:accent={tone === "accent"} class:danger={tone === "danger"} title={label}>{label}</span>
    {#if description}<span class="description">{description}</span>{/if}
  </span>
  {#if children}<span class="control">{@render children()}</span>{/if}
{/snippet}

{#if onclick}
  <button class="setting-row nav" {onclick}>
    {@render body()}
    <span class="chevron"><ChevronRight size={16} /></span>
  </button>
{:else if toggle}
  <label class="setting-row toggle">{@render body()}</label>
{:else}
  <div class="setting-row">{@render body()}</div>
{/if}

<style>
  .setting-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-height: var(--setting-row);
    min-width: 0;
    padding: var(--space-2) var(--space-3);
    border: none;
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
  }
  .setting-row + :global(.setting-row) {
    border-top: var(--border) solid var(--border-color);
  }
  .toggle,
  .nav {
    cursor: pointer;
  }
  .nav {
    width: 100%;
  }
  .nav:hover,
  .toggle:hover {
    background: var(--bg-hover);
  }
  .lead {
    flex: none;
    display: flex;
    align-items: center;
  }
  .text {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .accent {
    color: var(--accent-text);
  }
  .danger {
    color: var(--danger);
  }
  .description {
    color: var(--text-muted);
    font-size: var(--size-small);
    line-height: var(--line-ui);
    overflow-wrap: anywhere;
  }
  .control {
    flex: none;
    min-width: 0;
    max-width: 60%;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
  }
  .control > :global(.input:not(select):not([type="number"]):not([type="color"])) {
    width: var(--setting-control);
    max-width: 100%;
  }
  .control > :global(select.input) {
    max-width: var(--setting-control);
  }
  .control > :global(.input[type="number"]) {
    width: 96px;
  }
  .chevron {
    flex: none;
    display: inline-flex;
    color: var(--text-faint);
  }
  /* Phone: a text field goes under its label at full width, as in the system settings. */
  :global([data-phone])
    .setting-row:has(> .control > :global(.input:not(select):not([type="number"]):not([type="color"]))) {
    flex-wrap: wrap;
    row-gap: var(--space-2);
  }
  :global([data-phone])
    .setting-row:has(> .control > :global(.input:not(select):not([type="number"]):not([type="color"])))
    .control {
    flex: 1 1 100%;
    max-width: none;
  }
  :global([data-phone]) .control > :global(.input:not(select):not([type="number"]):not([type="color"])) {
    width: 100%;
  }
</style>
