<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { commands } from "../../lib/bindings";
  import { app, attempt } from "../../lib/app.svelte";
  import { basename } from "../../lib/paths";
  import type { Tab } from "../../workspace/model";
  import { resolveEmbeds, type BinaryFile } from "./files";
  import type { Mounted } from "./island";

  interface Props {
    tab: Tab;
  }
  let { tab }: Props = $props();
  const path = untrack(() => tab.state.path as string);
  let host: HTMLDivElement | undefined = $state();
  let mounted: Mounted | null = null;
  let error = $state("");
  let base: Record<string, unknown> = {};
  let plugin = false;
  let known = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: (() => Promise<void>) | null = null;

  function dataOf(url: string): string {
    return url.split(",")[1] ?? "";
  }

  function schedule(elements: readonly unknown[], files: Record<string, BinaryFile>) {
    clearTimeout(timer);
    pending = async () => {
      pending = null;
      const scene: Record<string, unknown> = { ...base, elements };
      const images: [string, string, string][] = [];
      if (plugin) {
        scene.files = {};
        for (const [id, f] of Object.entries(files)) {
          if (known.has(id)) continue;
          const ext = f.mimeType.split("/")[1]?.replace("svg+xml", "svg") ?? "png";
          images.push([id, `Pasted image ${id.slice(0, 8)}.${ext}`, dataOf(f.dataURL)]);
          known.add(id);
        }
      } else {
        scene.files = files;
      }
      const saved = await attempt(commands.drawingSave(path, JSON.stringify(scene, null, plugin ? "\t" : 2), images));
      if (saved?.scene) base = { ...base, ...JSON.parse(saved.scene), elements: undefined };
    };
    timer = setTimeout(() => void pending?.(), 800);
  }

  onMount(() => {
    void (async () => {
      try {
        const data = await commands.drawingLoad(path);
        plugin = data.plugin;
        const scene = JSON.parse(data.scene) as Record<string, unknown>;
        base = { ...scene };
        delete base.elements;
        const embedded = plugin ? await resolveEmbeds(path, data.embeds) : {};
        known = new Set([...Object.keys((scene.files as object) ?? {}), ...data.embeds.map((e) => e.id)]);
        const { mount } = await import("./island");
        if (!host) return;
        const dark = document.documentElement.dataset.theme === "dark";
        mounted = mount(
          host,
          {
            elements: (scene.elements as unknown[]) ?? [],
            appState: scene.appState as Record<string, unknown>,
            files: { ...((scene.files as Record<string, BinaryFile>) ?? {}), ...embedded },
          },
          dark,
          schedule,
        );
      } catch (e) {
        error = `Could not open ${basename(path)}: ${String((e as { message?: string }).message ?? e)}`;
      }
    })();
  });

  onDestroy(() => {
    clearTimeout(timer);
    void pending?.();
    mounted?.unmount();
  });
</script>

<div class="drawing" class:dark={app.settings?.theme === "dark"}>
  {#if error}
    <div class="error">{error}</div>
  {/if}
  <div class="host" bind:this={host}></div>
</div>

<style>
  .drawing {
    height: 100%;
    position: relative;
  }
  .host {
    position: absolute;
    inset: 0;
  }
  .error {
    padding: var(--space-4);
    color: var(--danger);
  }
</style>
