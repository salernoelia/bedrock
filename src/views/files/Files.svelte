<script lang="ts">
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import ArrowDownUp from "@lucide/svelte/icons/arrow-down-up";
  import ChevronsDownUp from "@lucide/svelte/icons/chevrons-down-up";
  import { commands, type FileInfo } from "../../lib/bindings";
  import {
    app,
    attempt,
    deletePath,
    modeOf,
    newFolder,
    newNote,
    openPath,
    renameInteractive,
    renamePathTo,
    saveSettings,
  } from "../../lib/app.svelte";
  import { openItems } from "../../lib/menus";
  import { basename, join, parent, within } from "../../lib/paths";
  import { showMenu } from "../../lib/menu.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import VirtualList from "../../lib/ui/VirtualList.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  interface Entry {
    path: string;
    name: string;
    depth: number;
    folder: boolean;
    file?: FileInfo;
  }

  let expanded = $state<Record<string, boolean>>({});
  let dropTarget = $state<string | null>(null);
  const rowHeight = $derived(app.touch ? 44 : 28);

  const rows = $derived.by(() => {
    const listing = app.listing;
    if (!listing) return [] as Entry[];
    const sort = app.settings?.filesSort ?? ({ key: "name", descending: false } as const);
    const children = new Map<string, { folders: string[]; files: FileInfo[] }>();
    const entry = (p: string) => {
      let e = children.get(p);
      if (!e) children.set(p, (e = { folders: [], files: [] }));
      return e;
    };
    for (const f of listing.folders) entry(parent(f)).folders.push(f);
    for (const f of listing.files) entry(parent(f.path)).files.push(f);
    const latest = new Map<string, number>();
    const mtimeOf = (folder: string): number => {
      const cached = latest.get(folder);
      if (cached !== undefined) return cached;
      const e = children.get(folder);
      const m = Math.max(0, ...(e?.files.map((f) => f.mtime) ?? []), ...(e?.folders.map(mtimeOf) ?? []));
      latest.set(folder, m);
      return m;
    };
    const dir = sort.descending ? -1 : 1;
    const byName = (a: string, b: string) =>
      basename(a).localeCompare(basename(b), undefined, { numeric: true, sensitivity: "base" }) * dir;
    const out: Entry[] = [];
    const walk = (folder: string, depth: number) => {
      const e = children.get(folder);
      if (!e) return;
      const folders = [...e.folders].sort((a, b) =>
        sort.key === "modified" ? (mtimeOf(a) - mtimeOf(b)) * dir : byName(a, b),
      );
      const files = [...e.files].sort((a, b) =>
        sort.key === "modified" ? (a.mtime - b.mtime) * dir : byName(a.path, b.path),
      );
      for (const f of folders) {
        out.push({ path: f, name: basename(f), depth, folder: true });
        if (expanded[f]) walk(f, depth + 1);
      }
      for (const f of files)
        out.push({ path: f.path, name: basename(f.path).replace(/\.md$/, ""), depth, folder: false, file: f });
    };
    walk("", 0);
    return out;
  });

  const selectedIndex = $derived(rows.findIndex((r) => r.path === app.activePath));

  function reveal() {
    const p = app.activePath;
    if (!p) return;
    let d = parent(p);
    while (d) {
      expanded[d] = true;
      d = parent(d);
    }
  }
  $effect(() => {
    const handler = () => reveal();
    window.addEventListener("bedrock:reveal", handler);
    return () => window.removeEventListener("bedrock:reveal", handler);
  });

  function click(r: Entry, e: MouseEvent) {
    if (r.folder) expanded[r.path] = !expanded[r.path];
    else void openPath(r.path, modeOf(e));
  }

  function create(make: () => Promise<void>, folder: string) {
    if (folder) expanded[folder] = true;
    void make();
  }

  function menuFor(r: Entry, e: MouseEvent) {
    const folder = r.folder ? r.path : parent(r.path);
    showMenu(e, [
      ...(r.folder ? [] : openItems(r.path)),
      { label: "New note", run: () => create(() => newNote("current", { folder }), folder) },
      { label: "New folder", run: () => create(() => newFolder(folder), folder) },
      { label: "Rename", run: () => renameInteractive(r.path) },
      ...(app.touch ? [] : [{ label: "Reveal in system files", run: () => attempt(commands.fileReveal(r.path)) }]),
      { label: "Delete", danger: true, run: () => deletePath(r.path) },
    ]);
  }

  function toggleSort() {
    if (!app.settings) return;
    const s = app.settings.filesSort;
    // name ↑ → name ↓ → modified ↓ → modified ↑
    if (s.key === "name" && !s.descending) s.descending = true;
    else if (s.key === "name") app.settings.filesSort = { key: "modified", descending: true };
    else if (s.descending) s.descending = false;
    else app.settings.filesSort = { key: "name", descending: false };
    void saveSettings();
  }

  const sortLabel = $derived.by(() => {
    const s = app.settings?.filesSort;
    if (!s) return "Sort";
    return `Sort: ${s.key === "name" ? "name" : "modified"}, ${s.descending ? "descending" : "ascending"}`;
  });

  // Moving by drag uses pointer events: HTML5 drag and drop is unreliable in webviews and on touch.
  let drag: { path: string; startY: number; active: boolean } | null = null;

  function pointerDown(r: Entry, e: PointerEvent) {
    if (e.button !== 0 || app.touch) return;
    drag = { path: r.path, startY: e.clientY, active: false };
  }

  function pointerMove(e: PointerEvent) {
    if (!drag) return;
    if (!drag.active && Math.abs(e.clientY - drag.startY) > 5) drag.active = true;
    if (!drag.active) return;
    const el = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-row]");
    const target = el?.dataset.folder === "true" ? (el.dataset.row ?? "") : el ? parent(el.dataset.row ?? "") : "";
    dropTarget = target;
  }

  async function pointerUp() {
    const d = drag;
    drag = null;
    const target = dropTarget;
    dropTarget = null;
    if (!d?.active || target === null) return;
    if (within(target, d.path) || parent(d.path) === target) return;
    await renamePathTo(d.path, join(target, basename(d.path)));
  }
</script>

<svelte:window onpointermove={pointerMove} onpointerup={pointerUp} />

<ToolView
  align="center"
  scroll={false}
  highlight={dropTarget === ""}
  oncontextmenu={(e) =>
    showMenu(e, [
      { label: "New note", run: () => newNote("current", { folder: "" }) },
      { label: "New folder", run: () => newFolder() },
    ])}
>
  {#snippet bar()}
    <IconButton icon={FilePlus} label="New note" onclick={() => newNote("current")} />
    <IconButton icon={FolderPlus} label="New folder" onclick={() => newFolder()} />
    <IconButton icon={ArrowDownUp} label={sortLabel} onclick={toggleSort} />
    <IconButton icon={ChevronsDownUp} label="Collapse all" onclick={() => (expanded = {})} />
  {/snippet}
  {#if app.listing && rows.length === 0}
    <EmptyState message="No files yet" />
  {/if}
  <VirtualList items={rows} {rowHeight} selected={selectedIndex}>
    {#snippet line(r: Entry)}
      <Row
        label={r.name}
        height={rowHeight}
        depth={r.depth}
        expanded={r.folder ? !!expanded[r.path] : undefined}
        leaf={!r.folder}
        quiet
        faint={!!r.file && r.file.kind !== "note"}
        active={r.path === app.activePath}
        highlight={r.folder && dropTarget === r.path}
        title={r.name}
        data-row={r.path}
        data-folder={r.folder}
        onclick={(e) => click(r, e)}
        oncontextmenu={(e) => menuFor(r, e)}
        onpointerdown={(e) => pointerDown(r, e)}
      />
    {/snippet}
  </VirtualList>
</ToolView>
