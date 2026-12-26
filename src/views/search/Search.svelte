<script lang="ts">
  import CaseSensitive from "@lucide/svelte/icons/case-sensitive";
  import Regex from "@lucide/svelte/icons/regex";
  import { commands, type FileHits, type Hit } from "../../lib/bindings";
  import { app, errorMessage, openPath, modeOf } from "../../lib/app.svelte";
  import { mayFocus } from "../../lib/keyboard.svelte";
  import { parent, stem } from "../../lib/paths";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";
  import VirtualList from "../../lib/ui/VirtualList.svelte";

  let text = $state("");
  let caseSensitive = $state(false);
  let regex = $state(false);
  /** The last answer. It stays on screen until the next one, so typing never makes the list flicker. */
  let found = $state.raw<{ files: FileHits[]; more: boolean } | null>(null);
  let error = $state("");
  let input: HTMLInputElement | undefined = $state();
  let asked = 0;

  $effect(() => {
    const query = { text: text.trim(), caseSensitive, regex };
    void app.indexVersion;
    const mine = ++asked;
    if (query.text) void run(query, mine);
    else {
      found = null;
      error = "";
    }
  });

  async function run(query: { text: string; caseSensitive: boolean; regex: boolean }, mine: number) {
    try {
      const results = await commands.search(query);
      if (mine !== asked || !results) return;
      found = results;
      error = "";
    } catch (e) {
      if (mine === asked) error = errorMessage(e);
    }
  }

  // One flat list, so only the rows on screen exist however many there are.
  type Line = { path: string; hit?: Hit } | null;
  const rows = $derived.by(() => {
    const lines = (found?.files ?? []).flatMap((f): Line[] => [
      { path: f.path },
      ...f.hits.map((hit) => ({ path: f.path, hit })),
    ]);
    // `null` ends a list that was cut short.
    return found?.more ? [...lines, null] : lines;
  });
  const rowHeight = $derived(app.touch ? 44 : 28);

  const open = ({ path, hit }: NonNullable<Line>, e: MouseEvent) =>
    openPath(path, modeOf(e), hit ? { line: hit.line } : {});

  function parts({ text, ranges }: Hit): Array<[string, boolean]> {
    const out: Array<[string, boolean]> = [];
    let at = 0;
    for (const [a, b] of ranges) {
      if (a > at) out.push([text.slice(at, a), false]);
      out.push([text.slice(a, b), true]);
      at = b;
    }
    out.push([text.slice(at), false]);
    return out;
  }

  $effect(() => {
    void app.searchRequests;
    if (!mayFocus()) return;
    input?.focus();
    input?.select();
  });
</script>

<ToolView scroll={false}>
  {#snippet bar()}
    <input
      class="input grow"
      bind:this={input}
      bind:value={text}
      placeholder="Search"
      aria-label="Search"
      spellcheck="false"
      autocomplete="off"
      autocapitalize="off"
      autocorrect="off"
      enterkeyhint="search"
      onkeydown={(e) => e.key === "Enter" && app.touch && input?.blur()}
    />
    <IconButton
      icon={CaseSensitive}
      label="Match case"
      active={caseSensitive}
      onclick={() => (caseSensitive = !caseSensitive)}
    />
    <IconButton icon={Regex} label="Regular expression" active={regex} onclick={() => (regex = !regex)} />
  {/snippet}
  {#if error}
    <EmptyState message={error} tone="danger" />
  {:else if found && rows.length === 0}
    <EmptyState message="No matches" />
  {:else}
    <VirtualList items={rows} {rowHeight}>
      {#snippet line(r: Line)}
        {#if !r}
          <Row label="More matches not shown" faint height={rowHeight} />
        {:else if r.hit}
          <Row depth={1} quiet height={rowHeight} onclick={(e) => open(r, e)}>
            {#each parts(r.hit) as [t, m], i (i)}{#if m}<mark>{t}</mark>{:else}{t}{/if}{/each}
          </Row>
        {:else}
          <Row
            label={stem(r.path)}
            meta={parent(r.path) || undefined}
            strong
            height={rowHeight}
            title={r.path}
            onclick={(e) => open(r, e)}
          />
        {/if}
      {/snippet}
    </VirtualList>
  {/if}
</ToolView>
