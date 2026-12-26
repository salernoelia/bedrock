<script lang="ts">
  import type { Component } from "svelte";
  import { label as chordLabel } from "../keys";

  interface Props {
    icon: Component<{ size?: number; strokeWidth?: number }>;
    label: string;
    hotkey?: string;
    active?: boolean;
    onclick: (e: MouseEvent) => void;
  }
  let { icon: Icon, label, hotkey, active = false, onclick }: Props = $props();
  const title = $derived(hotkey ? `${label} (${chordLabel(hotkey)})` : label);
</script>

<button class="icon-button" class:active {title} aria-label={label} {onclick}>
  <Icon size={16} strokeWidth={1.75} />
</button>

<style>
  .icon-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--icon-button);
    height: var(--icon-button);
    padding: 0;
    border: none;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
    flex: none;
  }
  .icon-button :global(svg) {
    width: var(--icon);
    height: var(--icon);
  }
  .icon-button:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .icon-button:active {
    background: var(--bg-active);
  }
  .icon-button.active {
    color: var(--accent-text);
  }
</style>
