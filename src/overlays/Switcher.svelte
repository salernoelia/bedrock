<script lang="ts">
  import { untrack } from "svelte";
  import Plus from "@lucide/svelte/icons/plus";
  import { commands, type FileInfo, type Match_Serialize, type TagCount } from "../lib/bindings";
  import { app, fileInfo, newNote, openPath, saveSettings, type OpenMode } from "../lib/app.svelte";
  import { stem } from "../lib/paths";
  import { isMac, label } from "../lib/keys";
  import Modal from "../lib/ui/Modal.svelte";
  import Picker from "../lib/ui/Picker.svelte";

  interface Props {
    tag?: string;
    initial?: string;
  }
  let { tag: initialTag, initial = "" }: Props = $props();

  type Item =
    | { kind: "file"; match: Match_Serialize }
    | { kind: "tag"; tag: TagCount }
    | { kind: "tagged"; file: FileInfo }
    | { kind: "create"; title: string };

  // Seeded once from the props the overlay opened with.
  let query = $state(untrack(() => initial));
  let tag = $state<string | null>(untrack(() => initialTag ?? null));
  /** `null` until the first answer, so an empty list never flashes. */
  let items = $state<Item[] | null>(null);
  let seq = 0;

  const close = () => (app.overlay = null);
  const sort = $derived(app.settings?.switcherTagSort ?? ({ key: "modified", descending: true } as const));

  $effect(() => {
    const q = query;
    const t = tag;
    void sort.key;
    void sort.descending;
    const mine = ++seq;
    void load(q, t).then((r) => mine === seq && (items = r));
  });

  async function load(q: string, t: string | null): Promise<Item[]> {
    if (t !== null) {
      const files = await commands.tagFiles(t, $state.snapshot(sort)).catch(() => []);
      const lq = q.toLowerCase();
      return files.filter((f) => f.path.toLowerCase().includes(lq)).map((file) => ({ kind: "tagged", file }));
    }
    if (q.startsWith("#")) {
      const tags = await commands.switcherTags(q.slice(1)).catch(() => []);
      return tags.map((tag) => ({ kind: "tag", tag }));
    }
    const file = (f: FileInfo): Item => ({ kind: "file", match: { file: f, alias: null, indices: [] } });
    if (!q) {
      const recent = (app.ws?.recent ?? []).map(fileInfo).filter((f): f is FileInfo => !!f);
      if (recent.length) return recent.map(file);
      const files = $state.snapshot(app.listing?.files ?? []);
      return files
        .sort((a, b) => b.mtime - a.mtime)
        .slice(0, 20)
        .map(file);
    }
    const matches = await commands.switcherFiles(q).catch(() => []);
    // Recently opened files lead among the matches, in the matcher's order otherwise.
    const recent = app.ws?.recent ?? [];
    const rank = (p: string) => {
      const i = recent.indexOf(p);
      return i < 0 ? recent.length : i;
    };
    const top = matches.slice(0, 5).sort((a, b) => rank(a.file.path) - rank(b.file.path));
    const found: Item[] = [...top, ...matches.slice(5)].map((match) => ({ kind: "file", match }));
    const title = q.trim();
    const taken = matches.some((m) => stem(m.file.path).toLowerCase() === title.toLowerCase());
    if (title && !taken) found.push({ kind: "create", title });
    return found;
  }

  function mode(e: KeyboardEvent | MouseEvent): OpenMode {
    const mod = isMac ? e.metaKey : e.ctrlKey;
    if (mod && e.altKey) return "right";
    return mod ? "tab" : "current";
  }

  function select(item: Item, e: KeyboardEvent | MouseEvent) {
    if (item.kind === "tag") {
      tag = item.tag.name;
      query = "";
      return;
    }
    close();
    if (item.kind === "create") void newNote(mode(e), { title: item.title });
    else void openPath(item.kind === "file" ? item.match.file.path : item.file.path, mode(e));
  }

  function key(e: KeyboardEvent): boolean {
    if (e.key === "Enter" && e.shiftKey && query.trim() && tag === null && !query.startsWith("#")) {
      e.preventDefault();
      close();
      void newNote(mode(e), { title: query.trim() });
      return true;
    }
    if (e.key === "Backspace" && !query && tag !== null) {
      e.preventDefault();
      query = `#${tag}`;
      tag = null;
      return true;
    }
    return false;
  }

  function toggleSort() {
    if (!app.settings) return;
    const s = app.settings.switcherTagSort;
    if (s.key === "modified" && s.descending) s.descending = false;
    else if (s.key === "modified") app.settings.switcherTagSort = { key: "name", descending: false };
    else if (!s.descending) s.descending = true;
    else app.settings.switcherTagSort = { key: "modified", descending: true };
    void saveSettings();
  }

  function highlighted(text: string, indices: number[]): Array<[string, boolean]> {
    const set = new Set(indices);
    const out: Array<[string, boolean]> = [];
    [...text].forEach((ch, i) => {
      const m = set.has(i);
      const last = out[out.length - 1];
      if (last && last[1] === m) last[0] += ch;
      else out.push([ch, m]);
    });
    return out;
  }

  const display = (p: string) => p.replace(/\.md$/i, "");
</script>

<Modal onclose={close}>
  {#if tag !== null}
    <div class="crumb">
      <span class="chip tag"><span class="chip-label">{tag}</span></span><button
        class="btn ghost compact"
        onclick={toggleSort}
      >
        {sort.key === "modified" ? "Modified" : "Name"}
        {sort.descending ? "↓\uFE0E" : "↑\uFE0E"}
      </button>
    </div>
  {/if}
  <Picker
    items={items ?? []}
    bind:query
    placeholder={tag !== null ? "Filter notes" : "Find a file, or # for tags"}
    onselect={select}
    onkey={key}
    footer={app.touch ? undefined : hints}
    empty={items ? "No results" : ""}
  >
    {#snippet row(item: Item)}
      {#if item.kind === "file"}
        {@const m = item.match}
        <span class="truncate grow primary">
          {#each highlighted(m.alias ?? display(m.file.path), m.indices) as [t, hit], i (i)}{#if hit}<b>
                {t}
              </b>{:else}{t}{/if}{/each}
        </span>
        {#if m.alias}<span class="meta">{display(m.file.path)}</span>{/if}
      {:else if item.kind === "tag"}
        <span class="truncate grow">#{item.tag.name}</span><span class="meta">{item.tag.count}</span>
      {:else if item.kind === "create"}
        <Plus size={16} strokeWidth={1.75} /><span class="truncate grow">Create “{item.title}”</span>
      {:else}
        <span class="truncate grow">{display(item.file.path)}</span>
        <span class="meta">{new Date(item.file.mtime ?? 0).toLocaleDateString()}</span>
      {/if}
    {/snippet}
  </Picker>
</Modal>

<!-- Keyboard hints mean nothing on a touch screen. -->
{#snippet hints()}
  <span>{label("Enter")} open</span><span>{label("Mod+Enter")} new tab</span><span>{label("Shift+Enter")} create</span>
{/snippet}

<style>
  .crumb {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4) 0;
  }
  .primary b {
    color: var(--accent-text);
    font-weight: var(--weight-strong);
  }
</style>
