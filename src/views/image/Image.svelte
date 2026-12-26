<script lang="ts">
  import { untrack } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { app } from "../../lib/app.svelte";
  import { basename, isLoose } from "../../lib/paths";
  import type { Tab } from "../../workspace/model";

  let { tab }: { tab: Tab } = $props();
  const path = untrack(() => tab.state.path as string);
  const src = $derived(convertFileSrc(isLoose(path) ? path : `${app.listing?.directory.path ?? ""}/${path}`));
</script>

<div class="image"><img {src} alt={basename(path)} /></div>

<style>
  .image {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: auto;
    padding: var(--space-4);
  }
  img {
    max-width: 100%;
    max-height: 100%;
  }
</style>
