// Editing commands on the focused editor. Registered in `src/commands.ts`.

import { startCompletion } from "@codemirror/autocomplete";
import {
  copyLineDown,
  deleteLine,
  indentLess,
  indentMore,
  moveLineDown,
  moveLineUp,
  redo,
  selectLine,
  undo,
} from "@codemirror/commands";
import { foldAll, syntaxTree, unfoldAll } from "@codemirror/language";
import { openSearchPanel } from "@codemirror/search";
import { EditorSelection, type ChangeSpec, type EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { app, focusedTab, notify, openLink, openSwitcherForTag, type OpenMode } from "../lib/app.svelte";
import { editors, type EditorHandle } from "./registry";
import { newTable, runTableOp } from "./tableEditor";
import { webUrl } from "../lib/url";

export function focusedEditor(): EditorHandle | undefined {
  const t = focusedTab();
  return t ? editors.get(t.id) : undefined;
}

function withView(fn: (v: EditorView) => void): void {
  const h = focusedEditor();
  if (h) {
    fn(h.view);
    h.view.focus();
  }
}

/** Wraps each selection in `mark`, or removes it when already wrapped. */
export function wrap(mark: string): void {
  withView((view) => {
    const { state } = view;
    const n = mark.length;
    view.dispatch(
      state.changeByRange((r) => {
        const before = state.sliceDoc(r.from - n, r.from);
        const after = state.sliceDoc(r.to, r.to + n);
        if (before === mark && after === mark) {
          return {
            changes: [
              { from: r.from - n, to: r.from },
              { from: r.to, to: r.to + n },
            ],
            range: EditorSelection.range(r.from - n, r.to - n),
          };
        }
        const text = state.sliceDoc(r.from, r.to);
        if (text.startsWith(mark) && text.endsWith(mark) && text.length >= 2 * n) {
          return {
            changes: { from: r.from, to: r.to, insert: text.slice(n, -n) },
            range: EditorSelection.range(r.from, r.to - 2 * n),
          };
        }
        return {
          changes: [
            { from: r.from, insert: mark },
            { from: r.to, insert: mark },
          ],
          range: EditorSelection.range(r.from + n, r.to + n),
        };
      }),
    );
  });
}

export function insertText(text: string): void {
  withView((view) => view.dispatch(view.state.replaceSelection(text)));
}

/** Types `#` or `@` for the user, after a space where the text needs one, and lists what can follow. */
export function insertTrigger(mark: "#" | "@"): void {
  withView((view) => {
    const { from } = view.state.selection.main;
    const before = view.state.sliceDoc(from - 1, from);
    view.dispatch(view.state.replaceSelection(/^[\s(]?$/.test(before) ? mark : ` ${mark}`));
    startCompletion(view);
  });
}

/** Lets the user choose pictures (on phones also take one) and links them at the cursor. */
export function insertImage(): void {
  const h = focusedEditor();
  if (!h) return;
  const input = document.createElement("input");
  input.type = "file";
  input.accept = "image/*";
  input.multiple = true;
  input.addEventListener("change", async () => {
    for (const file of input.files ?? []) await h.attach(file);
    h.view.focus();
  });
  input.click();
}

/** Pastes image(s) from the system clipboard into the focused note. */
export async function pasteImage(): Promise<void> {
  const h = focusedEditor();
  if (!h) return;
  if (!navigator.clipboard?.read) {
    notify("Clipboard image paste is not supported here", true);
    return;
  }
  let items: ClipboardItems;
  try {
    items = await navigator.clipboard.read();
  } catch {
    notify("Could not read clipboard image", true);
    return;
  }
  let found = 0;
  for (const item of items) {
    const type = item.types.find((t) => t.startsWith("image/"));
    if (!type) continue;
    const blob = await item.getType(type);
    const rawExt = (type.split("/")[1] ?? "png").split("+")[0] ?? "png";
    const ext = rawExt === "jpeg" ? "jpg" : rawExt.replace(/[^a-z0-9]/gi, "").toLowerCase() || "png";
    await h.attach(new File([blob], `image.${ext}`, { type }));
    found++;
  }
  if (!found) notify("No image in clipboard");
  h.view.focus();
}

/** Markdown web link: wraps the selection as the label with the caret in the address; a selected URL becomes the
 * address with the caret in the label; nothing selected inserts an empty link. */
export function insertLink(): void {
  withView((view) => {
    const r = view.state.selection.main;
    const text = view.state.sliceDoc(r.from, r.to);
    if (r.empty) {
      view.dispatch({ changes: { from: r.from, insert: "[]()" }, selection: { anchor: r.from + 1 } });
    } else if (webUrl(text.trim()) && !/\s/.test(text.trim())) {
      const url = text.trim();
      view.dispatch({
        changes: { from: r.from, to: r.to, insert: `[](${url})` },
        selection: { anchor: r.from + 1 },
      });
    } else {
      view.dispatch({ changes: { from: r.from, to: r.to, insert: `[${text}]()` }, selection: { anchor: r.to + 3 } });
    }
  });
}

/** `[[` wikilink to a note; the selection becomes its text. */
export function insertWikilink(): void {
  withView((view) => {
    const r = view.state.selection.main;
    if (r.empty) {
      view.dispatch({ changes: { from: r.from, insert: "[[]]" }, selection: { anchor: r.from + 2 } });
      startCompletion(view);
      return;
    }
    const text = view.state.sliceDoc(r.from, r.to);
    view.dispatch({ changes: { from: r.from, to: r.to, insert: `[[${text}]]` }, selection: { anchor: r.to + 4 } });
  });
}

const TASK = /^(\s*)([-*+]|\d+[.)])\s+\[([ xX])\]\s?/;
const LIST = /^(\s*)([-*+]|\d+[.)])\s+/;

export function toggleCheckbox(): void {
  withView((view) => {
    const { state } = view;
    const changes = [];
    const seen = new Set<number>();
    for (const r of state.selection.ranges) {
      for (let pos = r.from; pos <= r.to;) {
        const line = state.doc.lineAt(pos);
        pos = line.to + 1;
        if (seen.has(line.number)) continue;
        seen.add(line.number);
        const task = TASK.exec(line.text);
        const list = LIST.exec(line.text);
        if (task) {
          const at = line.from + task[0].indexOf("[") + 1;
          changes.push({ from: at, to: at + 1, insert: task[3] === " " ? "x" : " " });
        } else if (list) {
          changes.push({ from: line.from + list[0].length, insert: "[ ] " });
        } else {
          const indent = /^\s*/.exec(line.text)?.[0].length ?? 0;
          changes.push({ from: line.from + indent, insert: "- [ ] " });
        }
      }
    }
    dispatchKeepingText(view, changes);
  });
}

/** Applies line-prefix changes; a cursor at or before an inserted marker lands after it, ready to type. */
function dispatchKeepingText(view: EditorView, changes: ChangeSpec[]): void {
  const set = view.state.changes(changes);
  view.dispatch({ changes: set, selection: view.state.selection.map(set, 1) });
}

const QUOTE = /^(\s*)>\s?/;

/** Lines touched by the selection, once each. */
function selectedLines(state: EditorState) {
  const out = new Map<number, ReturnType<EditorState["doc"]["line"]>>();
  for (const r of state.selection.ranges)
    for (let pos = r.from; pos <= r.to;) {
      const line = state.doc.lineAt(pos);
      out.set(line.number, line);
      pos = line.to + 1;
    }
  return [...out.values()];
}

/** Turns the selected lines into a bullet, numbered or quote block, or back to plain lines. */
export function toggleBlock(kind: "bullet" | "numbered" | "quote"): void {
  withView((view) => {
    const lines = selectedLines(view.state);
    const has = (t: string) =>
      kind === "quote" ? QUOTE.test(t) : kind === "bullet" ? /^\s*[-*+]\s/.test(t) : /^\s*\d+[.)]\s/.test(t);
    const remove = lines.every((l) => has(l.text) || !l.text.trim());
    const changes: ChangeSpec[] = [];
    let n = 0;
    for (const line of lines) {
      if (!line.text.trim() && lines.length > 1) continue;
      if (kind === "quote") {
        const q = QUOTE.exec(line.text);
        if (remove && q) changes.push({ from: line.from + (q[1]?.length ?? 0), to: line.from + q[0].length });
        else if (!remove) changes.push({ from: line.from, insert: "> " });
        continue;
      }
      const list = LIST.exec(line.text);
      const indent = (list?.[1] ?? /^\s*/.exec(line.text)?.[0] ?? "").length;
      const task = TASK.exec(line.text);
      const end = task ? line.from + task[0].length : list ? line.from + list[0].length : line.from + indent;
      if (remove) changes.push({ from: line.from + indent, to: end });
      else changes.push({ from: line.from + indent, to: end, insert: kind === "bullet" ? "- " : `${++n}. ` });
    }
    dispatchKeepingText(view, changes);
  });
}

/** Inserts `text` on its own line(s) at the cursor; `|` marks where the cursor goes. */
export function insertBlock(text: string): void {
  withView((view) => {
    const r = view.state.selection.main;
    const line = view.state.doc.lineAt(r.from);
    const before = line.text.slice(0, r.from - line.from).trim() ? "\n" : "";
    const after = view.state.sliceDoc(r.to, line.to).trim() ? "\n" : "";
    const caret = text.indexOf("|");
    const clean = text.replace("|", "");
    const insert = before + clean + after;
    const anchor = r.from + before.length + (caret >= 0 ? caret : clean.length);
    view.dispatch({ changes: { from: r.from, to: r.to, insert }, selection: { anchor }, scrollIntoView: true });
  });
}

export function insertTable(): void {
  const table = newTable();
  // Cursor in the first header cell, after "| ".
  insertBlock(`${table.slice(0, 2)}|${table.slice(2)}\n`);
}

export function tableOp(id: string): void {
  withView((view) => void runTableOp(view, id));
}

/** Inserts the next free footnote marker at the cursor and its definition at the end of the note. */
export function insertFootnote(): void {
  withView((view) => {
    const doc = view.state.doc.toString();
    let n = 1;
    while (doc.includes(`[^${n}]`)) n++;
    const head = view.state.selection.main.head;
    const end = view.state.doc.length;
    const tail = `${doc.endsWith("\n") ? "" : "\n"}\n[^${n}]: `;
    view.dispatch({
      changes: [
        { from: head, insert: `[^${n}]` },
        { from: end, insert: tail },
      ],
      selection: { anchor: end + `[^${n}]`.length + tail.length },
      scrollIntoView: true,
    });
  });
}

/** Rewrites each selection (the word at the cursor when empty) with `fn`. */
function transformSelection(fn: (s: string) => string): void {
  withView((view) => {
    const { state } = view;
    view.dispatch(
      state.changeByRange((r) => {
        const range = r.empty ? (state.wordAt(r.head) ?? r) : r;
        const text = fn(state.sliceDoc(range.from, range.to));
        return {
          changes: { from: range.from, to: range.to, insert: text },
          range: EditorSelection.range(range.from, range.from + text.length),
        };
      }),
    );
  });
}

export const toUpper = () => transformSelection((s) => s.toUpperCase());
export const toLower = () => transformSelection((s) => s.toLowerCase());
export const toTitle = () =>
  transformSelection((s) =>
    s.toLowerCase().replace(/(^|[\s(-])(\p{L})/gu, (_m, a: string, b: string) => a + b.toUpperCase()),
  );

/** Removes bold, italic, strikethrough, highlight and inline code marks from the selection. */
export const clearFormatting = () =>
  transformSelection((s) =>
    s
      .replace(/(\*\*|__)(.+?)\1/g, "$2")
      .replace(/(~~|==)(.+?)\1/g, "$2")
      .replace(/(?<![\w*])[*_](.+?)[*_](?![\w*])/g, "$1")
      .replace(/`([^`]+)`/g, "$1"),
  );

/** Sorts the selected lines alphabetically (numbers in order), or in reverse. */
export function sortLines(desc = false): void {
  withView((view) => {
    const lines = selectedLines(view.state);
    const first = lines[0];
    const last = lines[lines.length - 1];
    if (!first || !last || lines.length < 2) return;
    const coll = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
    const sorted = lines.map((l) => l.text).sort((a, b) => (desc ? -1 : 1) * coll.compare(a.trim(), b.trim()));
    view.dispatch({ changes: { from: first.from, to: last.to, insert: sorted.join("\n") } });
  });
}

/** Joins the selected lines (or this line and the next) into one. */
export function joinLines(): void {
  withView((view) => {
    const lines = selectedLines(view.state);
    const first = lines[0];
    let last = lines[lines.length - 1];
    if (!first || !last) return;
    if (first.number === last.number && last.number < view.state.doc.lines) last = view.state.doc.line(last.number + 1);
    const text = view.state
      .sliceDoc(first.from, last.to)
      .split("\n")
      .map((l, i) => (i ? l.trim() : l.trimEnd()))
      .join(" ");
    view.dispatch({ changes: { from: first.from, to: last.to, insert: text } });
  });
}

export const moveUp = () => withView((v) => moveLineUp(v));
export const moveDown = () => withView((v) => moveLineDown(v));
export const duplicateLine = () => withView((v) => copyLineDown(v));
export const removeLine = () => withView((v) => deleteLine(v));
export const selectLines = () => withView((v) => selectLine(v));
export const foldEverything = () => withView((v) => foldAll(v));
export const unfoldEverything = () => withView((v) => unfoldAll(v));

/** Today's date or the time now, in ISO form, at the cursor. */
export function insertNow(what: "date" | "time" | "both"): void {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  const date = `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
  const time = `${p(d.getHours())}:${p(d.getMinutes())}`;
  insertText(what === "date" ? date : what === "time" ? time : `${date} ${time}`);
}

/** Sets heading level `level`, or cycles 1→6→none when omitted. */
export function cycleHeading(level?: number): void {
  withView((view) => {
    const line = view.state.doc.lineAt(view.state.selection.main.head);
    const m = /^(#{1,6})\s/.exec(line.text);
    const current = m?.[1]?.length ?? 0;
    const next = level ?? (current >= 6 ? 0 : current + 1);
    const target = level !== undefined && current === level ? 0 : next;
    view.dispatch({
      changes: {
        from: line.from,
        to: line.from + (m ? m[0].length : 0),
        insert: target ? `${"#".repeat(target)} ` : "",
      },
    });
  });
}

export function indent(): void {
  withView((v) => indentMore(v));
}

export function outdent(): void {
  withView((v) => indentLess(v));
}

export function undoEdit(): void {
  withView((v) => undo(v));
}

export function redoEdit(): void {
  withView((v) => redo(v));
}

export function find(replace: boolean): void {
  withView((v) => {
    openSearchPanel(v);
    if (replace) setTimeout(() => v.dom.querySelector<HTMLInputElement>(".cm-search input[name=replace]")?.focus(), 0);
  });
}

export function toggleSource(): void {
  focusedEditor()?.toggleSource();
}

export function toggleViewMode(): void {
  focusedEditor()?.toggleViewMode();
}

export function addProperty(): void {
  focusedEditor()?.addProperty();
}

/** The link or tag at `pos`: a wikilink target, a markdown link URL, or `#tag`. */
export function linkAt(state: EditorState, pos: number): { link?: string; tag?: string } | null {
  let node = syntaxTree(state).resolveInner(pos, -1);
  for (let n: typeof node | null = node; n; n = n.parent) {
    if (n.name === "WikiLink" || n.name === "Embed") {
      const inner = state.sliceDoc(n.from + (n.name === "Embed" ? 3 : 2), n.to - 2);
      return { link: inner.split("|")[0]?.trim() ?? "" };
    }
    if (n.name === "Link" || n.name === "Image") {
      const url = n.getChild("URL");
      return url ? { link: state.sliceDoc(url.from, url.to).replace(/^<|>$/g, "") } : null;
    }
    if (n.name === "URL") return { link: state.sliceDoc(n.from, n.to) };
    if (n.name === "Tag") return { tag: state.sliceDoc(n.from + 1, n.to) };
    node = n;
  }
  return null;
}

export function followLink(mode: OpenMode): void {
  const h = focusedEditor();
  if (!h) return;
  const found = linkAt(h.view.state, h.view.state.selection.main.head);
  if (found?.tag) openSwitcherForTag(found.tag);
  else if (found?.link !== undefined) void openLink(found.link, h.path, mode);
}

export const editorActive = (): boolean => app.activePath !== null && focusedEditor() !== undefined;

/** Moves the cursor to the `n`th heading of the focused note (1-based), in document order. */
export function gotoHeading(n: number): void {
  const h = app.meta?.headings[n - 1];
  withView((view) => {
    if (!h) return;
    const line = view.state.doc.line(Math.min(h.line, view.state.doc.lines));
    view.dispatch({ selection: { anchor: line.to }, scrollIntoView: true });
  });
}
