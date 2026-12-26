// Command registry: the one list behind the palette, keymap, native menu, mobile toolbar and hotkey settings.

import { commands as ipc } from "./lib/bindings";
import {
  app,
  closeTabById,
  focusedTab,
  newNote,
  openDaily,
  openView,
  renameInteractive,
  deletePath,
  attempt,
  openPath,
  activateTab,
  scheduleWorkspaceSave,
  newFolder,
  revealActive,
  notify,
  saveSettings,
  focusGroup,
  openOverlay,
  openDrawer,
  closeDrawer,
} from "./lib/app.svelte";
import { editors } from "./editor/registry";
import { isDark } from "./lib/theme";
import { chordOf, isMac, normalize } from "./lib/keys";
import * as ed from "./editor/actions";
import { TABLE_OPS } from "./editor/tableEditor";
import { addTab, findGroup, goBack, groups, initial, mainGroup, split, tab, type Group } from "./workspace/model";

export interface Command {
  id: string;
  title: string;
  run: () => unknown;
  /** Available only when this returns true. */
  when?: () => boolean;
  hotkey?: string[];
  /** Extra words the command palette matches, beyond the title. */
  keywords?: string;
}

const inEditor = (): boolean => ed.focusedEditor() !== undefined;
const hasDir = (): boolean => app.listing !== null;
/** Splits and panes exist only in the desktop shell. */
const canSplit = (): boolean => !app.phone;

function group(): Group | undefined {
  return app.ws ? (findGroup(app.ws, app.ws.focused) ?? mainGroup(app.ws)) : undefined;
}

function cycleTab(step: number): void {
  const g = group();
  if (!g || g.tabs.length < 2) return;
  activateTab(g.id, (g.active + step + g.tabs.length) % g.tabs.length);
}

/** Activates tab `i` (`-1` = last) in the main area: the focused split pane there, never a sidebar.
 *  One past the last opens a new tab. Focus moves to that pane. */
function gotoTab(i: number): void {
  if (!app.ws) return;
  const g = mainGroup(app.ws);
  focusGroup(g.id);
  if (i === g.tabs.length) {
    if (hasDir()) addTab(g, tab("empty"), g.tabs.length);
    return;
  }
  if (!g.tabs.length) return;
  activateTab(g.id, i < 0 ? g.tabs.length - 1 : Math.min(i, g.tabs.length - 1));
  const t = g.tabs[g.active];
  requestAnimationFrame(() => t && editors.get(t.id)?.view.focus());
}

function history(forward: boolean): void {
  const t = focusedTab();
  if (t && goBack(t, forward)) {
    if (typeof t.state.path === "string") app.activePath = t.state.path;
  }
}

/** Splits the focused pane; the new pane starts empty, ready for the switcher. */
function splitFocused(edge: "right" | "bottom"): void {
  const g = group();
  if (!app.ws || !g) return;
  split(app.ws, g.id, edge, tab("empty"));
}

function focusPane(step: number): void {
  if (!app.ws) return;
  const ids = [...groups(app.ws.main)].map((g) => g.id);
  const i = ids.indexOf(app.ws.focused);
  const next = ids[(i + step + ids.length) % ids.length];
  if (next) app.ws.focused = next;
}

/** Moves focus to the main-area pane beside the focused one, by where the panes sit on screen. */
function focusToward(dir: "left" | "right" | "up" | "down"): void {
  if (!app.ws) return;
  const rect = (id: string) => document.querySelector(`[data-pane="${id}"]`)?.getBoundingClientRect();
  const from = rect(app.ws.focused);
  if (!from) return;
  const cx = from.left + from.width / 2;
  const cy = from.top + from.height / 2;
  let best: { id: string; score: number } | null = null;
  for (const { id } of groups(app.ws.main)) {
    const r = id !== app.ws.focused && rect(id);
    if (!r) continue;
    // Must lie past the edge in that direction; prefer the nearest, then the most aligned.
    const ahead =
      dir === "left"
        ? from.left - r.right
        : dir === "right"
          ? r.left - from.right
          : dir === "up"
            ? from.top - r.bottom
            : r.top - from.bottom;
    if (ahead < -1) continue;
    const off =
      dir === "left" || dir === "right" ? Math.abs(r.top + r.height / 2 - cy) : Math.abs(r.left + r.width / 2 - cx);
    const score = ahead * 4 + off;
    if (!best || score < best.score) best = { id, score };
  }
  if (!best) return;
  focusGroup(best.id);
  const g = findGroup(app.ws, best.id);
  const t = g?.tabs[g.active];
  const editor = t && editors.get(t.id);
  if (editor) editor.view.focus();
  else (document.querySelector(`[data-pane="${best.id}"]`) as HTMLElement | null)?.focus();
}

function toggleDock(side: "left" | "right"): void {
  if (!app.ws) return;
  if (app.phone) {
    if (app.drawer === side) closeDrawer();
    else openDrawer(side);
    return;
  }
  app.ws[side].collapsed = !app.ws[side].collapsed;
  scheduleWorkspaceSave();
}

function reopenClosed(): void {
  const t = app.ws?.closed.pop();
  if (app.ws && t) addTab(mainGroup(app.ws), t);
}

const activeNote = (): string | null => app.activePath;

export const commandList: Command[] = [
  {
    id: "switcher",
    title: "Quick switcher",
    hotkey: ["Mod+O"],
    when: hasDir,
    run: () => openOverlay({ kind: "switcher" }),
  },
  { id: "palette", title: "Command palette", hotkey: ["Mod+P"], run: () => openOverlay({ kind: "palette" }) },
  { id: "search", title: "Search in all files", hotkey: ["Mod+Shift+F"], when: hasDir, run: () => openView("search") },
  { id: "find", title: "Find in note", hotkey: ["Mod+F"], when: inEditor, run: () => ed.find(false) },
  {
    id: "replace",
    title: "Find and replace in note",
    hotkey: ["Mod+Alt+F", "Ctrl+H"],
    when: inEditor,
    run: () => ed.find(true),
  },
  { id: "new-note", title: "New note", hotkey: ["Mod+N"], when: hasDir, run: () => newNote("tab") },
  {
    id: "new-note-right",
    title: "New note to the right",
    hotkey: ["Mod+Shift+N"],
    when: () => hasDir() && canSplit(),
    run: () => newNote("right"),
  },
  { id: "new-drawing", title: "New drawing", when: hasDir, run: newDrawing },
  {
    id: "new-tab",
    title: "New tab",
    hotkey: ["Mod+T"],
    when: hasDir,
    run: () => app.ws && addTab(mainGroup(app.ws), tab("empty")),
  },
  {
    id: "close-tab",
    title: "Close tab",
    hotkey: ["Mod+W"],
    run: () => {
      const t = focusedTab();
      if (t) closeTabById(t.id);
    },
  },
  { id: "reopen-tab", title: "Reopen closed tab", hotkey: ["Mod+Shift+T"], run: reopenClosed },
  { id: "next-tab", title: "Next tab", hotkey: ["Ctrl+Tab"], run: () => cycleTab(1) },
  { id: "prev-tab", title: "Previous tab", hotkey: ["Ctrl+Shift+Tab"], run: () => cycleTab(-1) },
  ...[1, 2, 3, 4, 5, 6, 7, 8].map((n) => ({
    id: `tab-${n}`,
    title: `Go to tab ${n}`,
    hotkey: [`Mod+${n}`],
    run: () => gotoTab(n - 1),
  })),
  // macOS only: Ctrl+digit is free there (Cmd+digit switches tabs), elsewhere it is Mod+digit.
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => ({
    id: `goto-heading-${n}`,
    title: `Go to heading ${n}`,
    hotkey: isMac ? [`Ctrl+${n}`] : [],
    when: inEditor,
    run: () => ed.gotoHeading(n),
  })),
  { id: "tab-last", title: "Go to last tab", hotkey: ["Mod+9"], run: () => gotoTab(-1) },
  // Browser conventions plus Obsidian's: Cmd+[ / Cmd+] on macOS, Alt+arrows elsewhere; mouse buttons 4 and 5 in App.svelte.
  {
    id: "back",
    title: "Navigate back",
    hotkey: isMac ? ["Mod+["] : ["Alt+ArrowLeft"],
    run: () => history(false),
  },
  {
    id: "forward",
    title: "Navigate forward",
    hotkey: isMac ? ["Mod+]"] : ["Alt+ArrowRight"],
    run: () => history(true),
  },
  {
    id: "toggle-source",
    title: "Toggle live preview and source",
    hotkey: ["Mod+E"],
    when: inEditor,
    run: ed.toggleSource,
  },
  {
    id: "follow-link",
    title: "Follow link under cursor",
    hotkey: ["Alt+Enter"],
    when: inEditor,
    run: () => ed.followLink("current"),
  },
  {
    id: "follow-link-tab",
    title: "Open link under cursor in new tab",
    hotkey: ["Mod+Enter"],
    when: inEditor,
    run: () => ed.followLink("tab"),
  },
  {
    id: "follow-link-right",
    title: "Open link under cursor to the right",
    hotkey: ["Mod+Alt+Enter"],
    when: inEditor,
    run: () => ed.followLink("right"),
  },
  { id: "insert-link", title: "Insert link", hotkey: ["Mod+K"], when: inEditor, run: ed.insertLink },
  { id: "insert-wikilink", title: "Insert note link", when: inEditor, run: ed.insertWikilink },
  { id: "toggle-view-mode", title: "Toggle edit and view mode", when: inEditor, run: ed.toggleViewMode },
  { id: "bold", title: "Bold", hotkey: ["Mod+B"], when: inEditor, run: () => ed.wrap("**") },
  { id: "italic", title: "Italic", hotkey: ["Mod+I"], when: inEditor, run: () => ed.wrap("*") },
  { id: "strikethrough", title: "Strikethrough", when: inEditor, run: () => ed.wrap("~~") },
  { id: "highlight", title: "Highlight", when: inEditor, run: () => ed.wrap("==") },
  { id: "code", title: "Inline code", when: inEditor, run: () => ed.wrap("`") },
  { id: "toggle-checkbox", title: "Toggle checkbox", hotkey: ["Mod+L"], when: inEditor, run: ed.toggleCheckbox },
  { id: "heading", title: "Cycle heading level", when: inEditor, run: () => ed.cycleHeading() },
  ...[1, 2, 3, 4, 5, 6].map((n) => ({
    id: `heading-${n}`,
    title: `Heading ${n}`,
    when: inEditor,
    run: () => ed.cycleHeading(n),
  })),
  { id: "insert-tag", title: "Insert tag", when: inEditor, run: () => ed.insertTrigger("#") },
  // Lists and blocks
  {
    id: "bullet-list",
    title: "Toggle bullet list",
    keywords: "unordered ul dash",
    hotkey: ["Mod+Shift+8"],
    when: inEditor,
    run: () => ed.toggleBlock("bullet"),
  },
  {
    id: "numbered-list",
    title: "Toggle numbered list",
    keywords: "ordered ol number",
    hotkey: ["Mod+Shift+7"],
    when: inEditor,
    run: () => ed.toggleBlock("numbered"),
  },
  {
    id: "quote",
    title: "Toggle quote",
    keywords: "blockquote",
    hotkey: ["Mod+Shift+."],
    when: inEditor,
    run: () => ed.toggleBlock("quote"),
  },
  { id: "insert-table", title: "Insert table", keywords: "grid", when: inEditor, run: ed.insertTable },
  {
    id: "insert-code-block",
    title: "Insert code block",
    keywords: "fence snippet",
    when: inEditor,
    run: () => ed.insertBlock("```|\n\n```"),
  },
  {
    id: "insert-math-block",
    title: "Insert math block",
    keywords: "latex equation formula",
    when: inEditor,
    run: () => ed.insertBlock("$$\n|\n$$"),
  },
  {
    id: "insert-callout",
    title: "Insert callout",
    keywords: "admonition note warning",
    when: inEditor,
    run: () => ed.insertBlock("> [!note] |\n> "),
  },
  {
    id: "insert-rule",
    title: "Insert horizontal rule",
    keywords: "divider line separator hr",
    when: inEditor,
    run: () => ed.insertBlock("---\n|"),
  },
  { id: "insert-footnote", title: "Insert footnote", when: inEditor, run: ed.insertFootnote },
  { id: "insert-comment", title: "Toggle comment", keywords: "hidden %%", when: inEditor, run: () => ed.wrap("%%") },
  {
    id: "insert-embed",
    title: "Insert embed",
    keywords: "transclude image drawing",
    when: inEditor,
    run: () => ed.insertBlock("![[|]]"),
  },
  {
    id: "insert-mention",
    title: "Mention a contact",
    keywords: "@ person people",
    when: inEditor,
    run: () => ed.insertTrigger("@"),
  },
  {
    id: "insert-image",
    title: "Insert image",
    keywords: "photo picture camera attachment",
    when: inEditor,
    run: ed.insertImage,
  },
  {
    id: "paste-image",
    title: "Paste image from clipboard",
    keywords: "paste clipboard photo picture screenshot",
    when: inEditor,
    run: ed.pasteImage,
  },
  { id: "insert-date", title: "Insert today's date", when: inEditor, run: () => ed.insertNow("date") },
  { id: "insert-time", title: "Insert current time", when: inEditor, run: () => ed.insertNow("time") },
  {
    id: "insert-datetime",
    title: "Insert date and time",
    keywords: "timestamp now",
    when: inEditor,
    run: () => ed.insertNow("both"),
  },
  // Tables: on the cell last edited, or the cursor's cell in a table's markdown
  ...TABLE_OPS.map((op) => ({
    id: `table-${op.id}`,
    title: `Table: ${op.label}`,
    keywords: "table row column cell",
    when: inEditor,
    run: () => ed.tableOp(op.id),
  })),
  // Lines and text
  { id: "move-line-up", title: "Move line up", hotkey: ["Alt+ArrowUp"], when: inEditor, run: ed.moveUp },
  { id: "move-line-down", title: "Move line down", hotkey: ["Alt+ArrowDown"], when: inEditor, run: ed.moveDown },
  {
    id: "duplicate-line",
    title: "Duplicate line",
    keywords: "copy",
    hotkey: ["Mod+Shift+K"],
    when: inEditor,
    run: ed.duplicateLine,
  },
  { id: "delete-line", title: "Delete line", keywords: "remove", when: inEditor, run: ed.removeLine },
  { id: "select-line", title: "Select line", when: inEditor, run: ed.selectLines },
  { id: "join-lines", title: "Join lines", keywords: "merge", hotkey: ["Mod+J"], when: inEditor, run: ed.joinLines },
  {
    id: "sort-lines",
    title: "Sort lines A to Z",
    keywords: "alphabetical order",
    when: inEditor,
    run: () => ed.sortLines(),
  },
  {
    id: "sort-lines-desc",
    title: "Sort lines Z to A",
    keywords: "alphabetical order reverse",
    when: inEditor,
    run: () => ed.sortLines(true),
  },
  { id: "uppercase", title: "Make uppercase", keywords: "case caps", when: inEditor, run: ed.toUpper },
  { id: "lowercase", title: "Make lowercase", keywords: "case", when: inEditor, run: ed.toLower },
  { id: "titlecase", title: "Make title case", keywords: "case capitalize", when: inEditor, run: ed.toTitle },
  {
    id: "clear-formatting",
    title: "Clear formatting",
    keywords: "plain strip bold italic",
    when: inEditor,
    run: ed.clearFormatting,
  },
  { id: "fold-all", title: "Fold all headings", keywords: "collapse", when: inEditor, run: ed.foldEverything },
  { id: "unfold-all", title: "Unfold all headings", keywords: "expand", when: inEditor, run: ed.unfoldEverything },
  { id: "indent", title: "Indent", when: inEditor, run: ed.indent },
  { id: "outdent", title: "Outdent", when: inEditor, run: ed.outdent },
  { id: "undo", title: "Undo", when: inEditor, run: ed.undoEdit },
  { id: "redo", title: "Redo", when: inEditor, run: ed.redoEdit },
  {
    id: "add-property",
    title: "Add property",
    hotkey: ["Mod+;"],
    when: () => activeNote() !== null,
    run: ed.addProperty,
  },
  { id: "settings", title: "Settings", hotkey: ["Mod+,"], run: () => openOverlay({ kind: "settings" }) },
  { id: "split-right", title: "Split right", when: canSplit, hotkey: ["Mod+D"], run: () => splitFocused("right") },
  { id: "split-down", title: "Split down", when: canSplit, hotkey: ["Mod+Shift+D"], run: () => splitFocused("bottom") },
  { id: "focus-next-pane", title: "Focus next pane", when: canSplit, run: () => focusPane(1) },
  {
    id: "focus-pane-left",
    title: "Focus pane on the left",
    when: canSplit,
    hotkey: ["Mod+Alt+ArrowLeft"],
    run: () => focusToward("left"),
  },
  {
    id: "focus-pane-right",
    title: "Focus pane on the right",
    when: canSplit,
    hotkey: ["Mod+Alt+ArrowRight"],
    run: () => focusToward("right"),
  },
  {
    id: "focus-pane-up",
    title: "Focus pane above",
    when: canSplit,
    hotkey: ["Mod+Alt+ArrowUp"],
    run: () => focusToward("up"),
  },
  {
    id: "focus-pane-down",
    title: "Focus pane below",
    when: canSplit,
    hotkey: ["Mod+Alt+ArrowDown"],
    run: () => focusToward("down"),
  },
  { id: "focus-prev-pane", title: "Focus previous pane", when: canSplit, run: () => focusPane(-1) },
  { id: "toggle-left", title: "Toggle left sidebar", hotkey: ["Mod+Shift+B"], run: () => toggleDock("left") },
  { id: "toggle-right", title: "Toggle right sidebar", hotkey: ["Mod+Shift+I"], run: () => toggleDock("right") },
  { id: "today", title: "Open today's daily note", keywords: "journal date", when: hasDir, run: () => openDaily(0) },
  {
    id: "yesterday",
    title: "Open yesterday's daily note",
    keywords: "journal date previous",
    when: hasDir,
    run: () => openDaily(-1),
  },
  {
    id: "tomorrow",
    title: "Open tomorrow's daily note",
    keywords: "journal date next",
    when: hasDir,
    run: () => openDaily(1),
  },
  {
    id: "reveal-system",
    title: isMac ? "Reveal file in Finder" : "Show file in folder",
    keywords: "explorer system open folder",
    when: () => activeNote() !== null && !app.touch,
    run: () => {
      const p = activeNote();
      if (p) void attempt(ipc.fileReveal(p));
    },
  },
  {
    id: "open-external",
    title: "Open file in default app",
    keywords: "external system",
    when: () => activeNote() !== null,
    run: () => {
      const p = activeNote();
      if (p) void attempt(ipc.fileOpenExternal(p));
    },
  },
  {
    id: "copy-path",
    title: "Copy file path",
    keywords: "clipboard",
    when: () => activeNote() !== null,
    run: async () => {
      const p = activeNote();
      if (p) await navigator.clipboard.writeText(p).then(() => notify("Path copied"));
    },
  },
  {
    id: "copy-link",
    title: "Copy link to file",
    keywords: "wikilink clipboard",
    when: () => activeNote() !== null,
    run: async () => {
      const p = activeNote();
      const text = p ? await attempt(ipc.linkText(p)) : undefined;
      if (text) await navigator.clipboard.writeText(text).then(() => notify("Link copied"));
    },
  },
  {
    id: "new-folder",
    title: "New folder",
    keywords: "directory create",
    when: hasDir,
    run: () => newFolder(),
  },
  {
    id: "toggle-theme",
    title: "Toggle light and dark theme",
    keywords: "appearance mode",
    run: () => {
      const s = app.settings;
      if (!s) return;
      s.theme = isDark(s) ? "light" : "dark";
      void saveSettings();
    },
  },
  { id: "switch-directory", title: "Switch directory", run: () => openOverlay({ kind: "directories" }) },
  {
    id: "insert-template",
    title: "Insert template",
    when: inEditor,
    run: () => openOverlay({ kind: "templates", mode: "insert" }),
  },
  {
    id: "new-from-template",
    title: "New note from template",
    when: hasDir,
    run: () => openOverlay({ kind: "templates", mode: "new" }),
  },
  {
    id: "rename",
    title: "Rename file",
    when: () => activeNote() !== null,
    run: () => {
      const p = activeNote();
      if (p) void renameInteractive(p);
    },
  },
  {
    id: "delete",
    title: "Delete file",
    when: () => activeNote() !== null,
    run: () => {
      const p = activeNote();
      if (p) void deletePath(p);
    },
  },
  {
    id: "reveal",
    title: "Reveal file in files view",
    when: () => activeNote() !== null,
    run: revealActive,
  },
  { id: "reset-layout", title: "Reset layout", run: resetLayout },
  { id: "tabs", title: "Show tabs", run: () => openOverlay({ kind: "tabs" }) },
  {
    id: "sync-now",
    title: "Sync now",
    when: () => !!app.listing?.directory.sync,
    run: () => attempt(ipc.syncNow(false)),
  },
  ...[
    ["files", "Files"],
    ["search", "Search"],
    ["outline", "Outline"],
    ["backlinks", "Backlinks"],
    ["tags", "Tags"],
    ["tasks", "Tasks"],
    ["agenda", "Agenda"],
    ["daily", "Daily notes"],
    ["contacts", "Contacts"],
    ["synclog", "Sync log"],
  ].map(([view, title]) => ({
    id: `view-${view}`,
    title: `Show ${title?.toLowerCase()}`,
    keywords: "view panel sidebar",
    run: () => openView(view ?? ""),
  })),
];

/** Restores the default docks and keeps the open notes in one main group. */
function resetLayout(): void {
  if (!app.ws) return;
  const fresh = initial();
  const notes = [...groups(app.ws.main)].flatMap((g) => g.tabs);
  const main = mainGroup(fresh);
  main.tabs = notes;
  main.active = 0;
  fresh.recent = app.ws.recent;
  app.ws = fresh;
  scheduleWorkspaceSave();
}

async function newDrawing(): Promise<void> {
  const folder = app.listing?.directory.settings.newNoteFolder ?? "";
  const path = await attempt(ipc.drawingCreate(folder));
  if (path) await openPath(path, "tab");
}

const byId = new Map(commandList.map((c) => [c.id, c]));

export const command = (id: string): Command | undefined => byId.get(id);

export function hotkeys(id: string): string[] {
  return app.settings?.hotkeys[id] ?? byId.get(id)?.hotkey ?? [];
}

export function available(c: Command): boolean {
  return !c.when || c.when();
}

export function run(id: string): void {
  const c = byId.get(id);
  if (c && available(c)) void c.run();
}

let index: Map<string, string[]> | null = null;
let indexFor: unknown = null;

function chordIndex(): Map<string, string[]> {
  const overrides = app.settings?.hotkeys;
  if (index && indexFor === overrides) return index;
  index = new Map();
  for (const c of commandList)
    for (const k of hotkeys(c.id)) {
      const n = normalize(k);
      index.set(n, [...(index.get(n) ?? []), c.id]);
    }
  indexFor = overrides;
  return index;
}

/** Chords bound to more than one command, for the settings page. */
export function conflicts(): Map<string, string[]> {
  return new Map([...chordIndex()].filter(([, ids]) => ids.length > 1));
}

/** Global keydown in the capture phase: the registry wins over CodeMirror's defaults. */
export function handleKey(e: KeyboardEvent): void {
  if (e.isComposing) return;
  const chord = chordOf(e);
  if (!chord) return;
  const ids = chordIndex().get(chord);
  if (!ids) return;
  const c = ids.map((id) => byId.get(id)).find((c) => c && available(c));
  if (!c) return;
  // Overlays own the keyboard except for the commands that open overlays.
  if (app.overlay && !["palette", "switcher", "settings"].includes(c.id)) return;
  e.preventDefault();
  e.stopPropagation();
  void c.run();
}

/** The macOS menu bar, from the registry. `-` separates groups. */
export const menuSections: Array<{ title: string; items: string[] }> = [
  {
    title: "File",
    items: [
      "new-note",
      "new-note-right",
      "new-drawing",
      "new-from-template",
      "-",
      "today",
      "yesterday",
      "tomorrow",
      "-",
      "switcher",
      "switch-directory",
      "-",
      "rename",
      "delete",
      "-",
      "close-tab",
      "reopen-tab",
    ],
  },
  {
    title: "View",
    items: [
      "palette",
      "search",
      "-",
      "toggle-left",
      "toggle-right",
      "toggle-source",
      "-",
      "split-right",
      "split-down",
      "-",
      "view-files",
      "view-outline",
      "view-backlinks",
      "view-tags",
      "view-daily",
      "view-tasks",
      "view-agenda",
      "view-synclog",
      "-",
      "reset-layout",
    ],
  },
  { title: "Go", items: ["back", "forward", "-", "next-tab", "prev-tab", "focus-next-pane", "focus-prev-pane"] },
];

export async function installMenu(): Promise<void> {
  const sections = menuSections.map((s) => ({
    title: s.title,
    items: s.items.map((id) => (id === "-" ? { id, title: "" } : { id, title: byId.get(id)?.title ?? id })),
  }));
  await ipc.menuSet(sections).catch(() => undefined);
}
