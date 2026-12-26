<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { commands, events, type NoteMeta_Serialize, type Prop } from "../../lib/bindings";
  import {
    app,
    attempt,
    fileInfo,
    focusGroup,
    modeOf,
    openLink,
    openSwitcherForTag,
    renamePathTo,
  } from "../../lib/app.svelte";
  import { relative } from "../../lib/dates";
  import { mayFocus, raiseKeyboard } from "../../lib/keyboard.svelte";
  import { listen } from "../../lib/listen";
  import { isLoose, join, parent, stem } from "../../lib/paths";
  import type { Tab } from "../../workspace/model";
  import { EditorView } from "@codemirror/view";
  import { createEditor, type Editor } from "../../editor/setup";
  import { editors } from "../../editor/registry";
  import { clearResolutions } from "../../editor/resolve";
  import { fragmentLine } from "../../editor/fragment";
  import { editorMenu } from "../../editor/menu";
  import BookOpen from "@lucide/svelte/icons/book-open";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Properties from "./Properties.svelte";
  import DayTasks from "./DayTasks.svelte";
  import { openPerson } from "../contacts/open.svelte";
  import Backlinks from "../backlinks/Backlinks.svelte";

  interface Props {
    tab: Tab;
    groupId: string;
  }
  let { tab, groupId }: Props = $props();

  const path = untrack(() => tab.state.path as string);
  const loose = isLoose(path);
  let host: HTMLDivElement | undefined = $state();
  let editor: Editor | null = null;
  let meta = $state<NoteMeta_Serialize | null>(null);
  let noteProps = $state<Prop[]>([]);
  let title = $state(stem(path));
  let titleInput: HTMLInputElement | undefined = $state();
  let propsPanel: Properties | undefined = $state();
  let ready = $state(false);
  let saving: ReturnType<typeof setTimeout> | undefined;
  /** Typed since the text was last sent to the core. */
  let dirty = false;
  /** The text as the core has it, the base for merging what it sends back. */
  let sent = "";

  const file = $derived(loose ? undefined : app.listing?.files.find((f) => f.path === path));
  const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
  const source = $derived(app.sourceMode[tab.id] ?? app.settings?.sourceModeDefault ?? false);
  const viewing = $derived(app.viewMode[tab.id] ?? false);
  function toggleView() {
    app.viewMode[tab.id] = !viewing;
  }

  function publish(m: NoteMeta_Serialize) {
    meta = m;
    noteProps = m.props;
    editor?.setFrontmatter(m.frontmatter);
    if (app.activePath === path) app.meta = m;
  }

  async function flush() {
    clearTimeout(saving);
    if (!dirty || !editor) return;
    dirty = false;
    sent = editor.view.state.doc.toString();
    const m = await attempt(commands.docUpdate(path, sent, tab.id));
    if (m) publish(m);
    else dirty = true;
  }

  function changed() {
    dirty = true;
    clearTimeout(saving);
    saving = setTimeout(() => void flush(), 150);
  }

  /** Takes over text the core changed, keeping what was typed meanwhile. */
  function receive(text: string) {
    editor?.applyText(text, sent);
    sent = text;
  }

  async function setProp(key: string, value: Prop["value"]) {
    await flush();
    const edit = await attempt(commands.propSet(path, key, value));
    // Text and frontmatter range land in one transaction, so the YAML never shows in the body.
    if (edit) editor?.applyEdit(edit, sent);
  }

  /** Saves a file to the attachments and returns the markdown that shows it. */
  async function saveAttachment(file: File): Promise<string | null> {
    if (loose) return null;
    const data = await attempt(
      new Promise<string>((resolve, reject) => {
        const r = new FileReader();
        r.onload = () => resolve(String(r.result).split(",")[1] ?? "");
        r.onerror = () => reject(r.error ?? new Error("The file could not be read"));
        r.readAsDataURL(file);
      }),
    );
    if (data === undefined) return null;
    // The clipboard and the phone's camera call every picture "image" or "blob".
    const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, "");
    const rawExt = (file.type.split("/")[1] ?? "png").split("+")[0] ?? "png";
    const ext = rawExt === "jpeg" ? "jpg" : rawExt.replace(/[^a-z0-9]/gi, "").toLowerCase() || "png";
    const name = /^((image|blob)(\.\w+)?)?$/.test(file.name) ? `Image ${stamp}.${ext}` : file.name;
    const saved = await attempt(commands.attachmentSave(name, data));
    if (!saved) return null;
    return `![[${await commands.linkText(saved).catch(() => saved)}]]`;
  }

  async function attach(file: File) {
    const link = await saveAttachment(file);
    if (link && editor) editor.view.dispatch(editor.view.state.replaceSelection(link));
  }

  /** Does what the note was opened for: shows a line or heading, and puts the caret where typing starts. */
  function arrive() {
    if (!editor || tab.state.path !== path) return;
    const { view } = editor;
    const { fragment, focus } = tab.state;
    const line =
      typeof tab.state.line === "number"
        ? tab.state.line
        : typeof fragment === "string"
          ? fragmentLine(view.state.doc, meta?.headings ?? [], fragment)
          : undefined;
    delete tab.state.line;
    delete tab.state.focus;
    if (line) {
      const pos = view.state.doc.line(Math.max(1, Math.min(line, view.state.doc.lines))).from;
      view.dispatch({
        selection: { anchor: pos },
        effects: EditorView.scrollIntoView(pos, { y: "start", yMargin: 48 }),
      });
    }
    if (focus === "props" && propsPanel?.focusFirst()) return;
    // On touch a note opens for reading; the keyboard rises only when a tap asked for it.
    if (!mayFocus() || (app.touch && !focus)) return;
    if (focus === "title" && titleInput) {
      titleInput.focus();
      titleInput.select();
    } else if (focus || app.ws?.focused === groupId) view.focus();
  }

  async function commitTitle(): Promise<boolean> {
    const next = title.trim();
    await flush();
    if (next && next !== stem(path) && (await renamePathTo(path, join(parent(path), `${next}.md`)))) return true;
    title = stem(path);
    return false;
  }

  /** Leaves the title for the text or the properties. A rename opens the note anew under its new path,
   *  so the tab carries the focus across. */
  function leaveTitle(focus: "body" | "props") {
    tab.state.focus = focus;
    raiseKeyboard();
    titleInput?.blur();
  }

  onMount(async () => {
    const data = await attempt(commands.docOpen(path));
    if (!data || !host) return;
    sent = data.text;
    editor = createEditor({
      parent: host,
      text: data.text,
      ctx: {
        path,
        root: loose ? parent(path) : (app.listing?.directory.path ?? ""),
        loose,
        dates: (p) => {
          const f = app.settings?.linkDates ? fileInfo(p) : undefined;
          return f && f.created > 0 && f.mtime > 0 ? { created: f.created, modified: f.mtime } : null;
        },
      },
      source,
      readOnly: viewing,
      spellcheck: app.settings?.spellcheck ?? true,
      frontmatter: data.meta.frontmatter,
      onChange: changed,
      onLink: (target, e, mode) => void openLink(target, path, mode ?? modeOf(e)),
      onTag: openSwitcherForTag,
      onPerson: (name) => void openPerson(name),
      onPasteFile: saveAttachment,
      onFocus: () => focusGroup(groupId),
      onMenu: (e, view) => editorMenu(e, view, path),
    });
    publish(data.meta);
    editors.set(tab.id, {
      view: editor.view,
      path,
      tabId: tab.id,
      toggleSource: () => (app.sourceMode[tab.id] = !source),
      toggleViewMode: toggleView,
      addProperty: () => void propsPanel?.addProperty(),
      attach,
    });
    ready = true;
  });

  $effect(() => listen(events.docReload, (e) => e.path === path && e.origin !== tab.id && receive(e.text)));
  $effect(() => listen(events.indexChanged, clearResolutions));
  // Again whenever the tab is sent somewhere, also within this note.
  $effect(() => {
    void tab.state;
    if (ready) untrack(arrive);
  });
  $effect(() => editor?.setSource(source));
  $effect(() => editor?.setReadOnly(viewing));
  $effect(() => {
    if (app.activePath === path && meta) app.meta = meta;
  });

  onDestroy(() => {
    clearTimeout(saving);
    // Fails only for a note that was just deleted, where nothing is left to save.
    const last = dirty && editor ? commands.docUpdate(path, editor.view.state.doc.toString(), tab.id) : null;
    void Promise.resolve(last)
      .catch(() => undefined)
      .then(() => commands.docClose(path));
    editors.delete(tab.id);
    editor?.destroy();
  });
</script>

<div class="note">
  <button
    class="mode"
    title={viewing ? "Edit note" : "View note"}
    aria-label={viewing ? "Edit note" : "View note"}
    aria-pressed={viewing}
    onclick={toggleView}
  >
    {#if viewing}<Pencil size={16} strokeWidth={1.75} />{:else}<BookOpen size={16} strokeWidth={1.75} />{/if}
  </button>
  {#if !loose}
    <input
      class="title"
      bind:this={titleInput}
      bind:value={title}
      aria-label="File name"
      spellcheck="false"
      readonly={viewing}
      autocapitalize="sentences"
      enterkeyhint="next"
      onkeydown={(e) => {
        if (e.isComposing) return;
        if (e.key === "Enter") leaveTitle("body");
        else if (e.key === "Tab" && !e.shiftKey && !source) leaveTitle("props");
        else if (e.key === "Escape") {
          title = stem(path);
          leaveTitle("body");
        } else return;
        e.preventDefault();
      }}
      onblur={() => void commitTitle().then((renamed) => !renamed && tab.state.focus && arrive())}
    />
  {/if}
  {#if file && file.created > 0 && file.mtime > 0}
    <div class="dates">
      <span>Created {dateTime.format(new Date(file.created))}</span>
      <span aria-hidden="true">·</span>
      <span>Modified {relative(file.mtime)}</span>
    </div>
  {/if}
  {#if !source}
    <Properties bind:this={propsPanel} props={noteProps} {path} onset={setProp} readonly={viewing} />
  {/if}
  {#if !loose}
    <DayTasks {path} />
  {/if}
  <div class="editor" bind:this={host}></div>
  {#if !loose && app.settings?.linkedMentions}
    <div class="mentions note-panel">
      <Backlinks notePath={path} embedded />
    </div>
  {/if}
</div>

<style>
  .note {
    position: relative;
    height: 100%;
    overflow-y: auto;
    padding: 0 var(--space-6) var(--covered);
  }
  /* Pinned to the pane's top right while the note scrolls; the title and dates leave room for it. */
  .mode {
    position: sticky;
    top: var(--space-2);
    z-index: 2;
    float: right;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--control);
    height: var(--control);
    margin: var(--space-2) calc(var(--space-3) * -1) calc(var(--control) * -1) 0;
    padding: 0;
    border: none;
    border-radius: var(--radius-control);
    background: var(--bg);
    color: var(--text-muted);
    cursor: pointer;
  }
  /* On phones the toggle lives in the app header. */
  :global([data-phone]) .mode {
    display: none;
  }
  :global([data-phone]) .title {
    padding-right: var(--space-1);
  }
  .mode:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .title {
    display: block;
    width: 100%;
    max-width: var(--editor-width);
    margin: var(--space-6) auto var(--space-2);
    padding: 0 calc(var(--control) + var(--space-1)) 0 var(--space-1);
    border: none;
    background: transparent;
    font-family: var(--font-editor);
    font-size: var(--size-h1);
    font-weight: var(--weight-strong);
    line-height: 1.3;
    outline: none;
    /* Large capitals carry a wider left side-bearing; pull the ink onto the text column. */
    text-indent: -0.05em;
  }
  :global([data-phone]) .note {
    padding-inline: var(--space-4);
  }
  :global([data-phone]) .title {
    margin-top: var(--space-4);
  }
  .dates {
    max-width: var(--editor-width);
    margin: 0 auto var(--space-2);
    padding: 0 var(--space-1);
    display: flex;
    gap: var(--space-2);
    color: var(--text-faint);
    font-size: var(--size-small);
  }
  .editor {
    min-height: 50%;
  }
  .mentions {
    margin-bottom: var(--space-8);
    border-top: var(--border) solid var(--border-color);
    padding-top: var(--space-2);
  }
</style>
