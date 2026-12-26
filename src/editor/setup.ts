// Builds one CodeMirror instance per note tab.

import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { foldKeymap, indentOnInput } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { search, searchKeymap } from "@codemirror/search";
import {
  ChangeSet,
  Compartment,
  EditorSelection,
  EditorState,
  Prec,
  Transaction,
  type Extension,
} from "@codemirror/state";
import {
  crosshairCursor,
  drawSelection,
  dropCursor,
  EditorView,
  keymap,
  rectangularSelection,
  tooltips,
} from "@codemirror/view";
import { completionSources } from "./complete";
import { hangingIndent } from "./hanging";
import { app, openImageViewer } from "../lib/app.svelte";
import type { TextEdit_Serialize as TextEdit } from "../lib/bindings";
import { keyboard, onKeyboardShown, TOOLBAR } from "../lib/keyboard.svelte";
import { decodeTarget } from "../lib/url";
import { frontmatterField, livePreview, noteContext, refresh, setFrontmatter, type NoteContext } from "./livepreview";
import { obsidianSyntax } from "./syntax";
import { editorHighlight, editorTheme } from "./theme";
import { tableKeymap } from "./table";
import { linkAt } from "./actions";

export interface EditorOptions {
  parent: HTMLElement;
  text: string;
  ctx: NoteContext;
  source: boolean;
  readOnly: boolean;
  spellcheck: boolean;
  frontmatter: [number, number] | null;
  /** The user changed the text; read it from the view when it is needed. */
  onChange: () => void;
  /** `mode` set by the element (a drawing preview opens in a new tab), else from the click's modifiers. */
  onLink: (target: string, e: MouseEvent, mode?: "tab") => void;
  onTag: (tag: string) => void;
  /** An `@` mention was clicked. */
  onPerson: (name: string) => void;
  onPasteFile: (file: File) => Promise<string | null>;
  onFocus: () => void;
  onMenu: (e: MouseEvent, view: EditorView) => void;
}

export interface Editor {
  view: EditorView;
  setSource: (source: boolean) => void;
  /** Reading mode: no caret and no keyboard, links open on a single tap. */
  setReadOnly: (readOnly: boolean) => void;
  setFrontmatter: (range: [number, number] | null) => void;
  /** Applies new text as one minimal change so the cursor and scroll hold. Typing that happened since
   *  `base`, the text the new one was made from, is kept. */
  applyText: (text: string, base: string) => void;
  /** Makes an edit the core worked out on `base`, together with the frontmatter range of the result, in
   *  one transaction. It counts as typed: the core gets the new text like any other change. */
  applyEdit: (edit: TextEdit, base: string) => void;
  destroy: () => void;
}

export function minimalChange(oldText: string, newText: string): { from: number; to: number; insert: string } | null {
  if (oldText === newText) return null;
  let start = 0;
  const max = Math.min(oldText.length, newText.length);
  while (start < max && oldText.charCodeAt(start) === newText.charCodeAt(start)) start++;
  let endOld = oldText.length;
  let endNew = newText.length;
  while (endOld > start && endNew > start && oldText.charCodeAt(endOld - 1) === newText.charCodeAt(endNew - 1)) {
    endOld--;
    endNew--;
  }
  return { from: start, to: endOld, insert: newText.slice(start, endNew) };
}

/** Extracts all pasted or dropped files, falling back to `items` where WebKit/mobile leave `files` empty. */
export function filesFromDataTransfer(dt: DataTransfer | null | undefined): File[] {
  if (!dt) return [];
  const files = [...(dt.files ?? [])];
  if (files.length) return files;
  const fromItems: File[] = [];
  for (const item of [...(dt.items ?? [])]) {
    if (item.kind !== "file") continue;
    const f = item.getAsFile();
    if (f) fromItems.push(f);
  }
  return fromItems;
}

const URL_RE = /^https?:\/\/\S+$/;

export function createEditor(o: EditorOptions): Editor {
  const preview = new Compartment();
  const access = new Compartment();
  const reading = (ro: boolean): Extension => [EditorView.editable.of(!ro), EditorState.readOnly.of(ro)];
  const external = { applying: false };

  const handlers = EditorView.domEventHandlers({
    mousedown(e, view) {
      const el = (e.target as HTMLElement).closest<HTMLElement>("[data-link],[data-tag],[data-person]");
      if (!el || e.button !== 0) return false;
      const pos = view.posAtDOM(el);
      // Clicking a link whose markdown is shown edits it, as in Obsidian.
      const reading = view.state.readOnly;
      if (
        !reading &&
        view.state.selection.ranges.some((r) => r.from <= pos + 1 && r.to >= pos) &&
        !(e.metaKey || e.ctrlKey)
      )
        return false;
      e.preventDefault();
      if (el.dataset.tag) o.onTag(el.dataset.tag);
      else if (el.dataset.person) o.onPerson(el.dataset.person);
      else if (el.dataset.link !== undefined)
        o.onLink(decodeTarget(el.dataset.link), e, el.dataset.open === "tab" ? "tab" : undefined);
      return true;
    },
    paste(e, view) {
      const files = filesFromDataTransfer(e.clipboardData);
      if (files.length) {
        e.preventDefault();
        void Promise.all(files.map((f) => o.onPasteFile(f))).then((links) => {
          const text = links.filter((l): l is string => !!l).join("\n");
          if (text) view.dispatch(view.state.replaceSelection(text));
        });
        return true;
      }
      const text = e.clipboardData?.getData("text/plain") ?? "";
      const sel = view.state.selection.main;
      if (!sel.empty && URL_RE.test(text.trim()) && !linkAt(view.state, sel.from)) {
        e.preventDefault();
        const label = view.state.sliceDoc(sel.from, sel.to);
        view.dispatch(view.state.replaceSelection(`[${label}](${text.trim()})`));
        return true;
      }
      return false;
    },
    drop(e, view) {
      const files = filesFromDataTransfer(e.dataTransfer);
      if (!files.length) return false;
      e.preventDefault();
      const pos = view.posAtCoords({ x: e.clientX, y: e.clientY }) ?? view.state.selection.main.head;
      void Promise.all(files.map((f) => o.onPasteFile(f))).then((links) => {
        const text = links.filter((l): l is string => !!l).join("\n");
        if (text) view.dispatch({ changes: { from: pos, insert: text } });
      });
      return true;
    },
    focus() {
      o.onFocus();
    },
    contextmenu(e, view) {
      // On touch a long press selects text, and the system shows its own menu for it.
      if (app.touch) return false;
      o.onMenu(e, view);
      return true;
    },
  });

  const extensions: Extension[] = [
    noteContext.of(o.ctx),
    frontmatterField,
    history(),
    drawSelection(),
    dropCursor(),
    rectangularSelection(),
    crosshairCursor(),
    indentOnInput(),
    closeBrackets(),
    EditorState.allowMultipleSelections.of(true),
    EditorView.lineWrapping,
    hangingIndent,
    markdown({ base: markdownLanguage, codeLanguages: languages, extensions: obsidianSyntax, addKeymap: false }),
    editorHighlight,
    editorTheme,
    search({ top: true }),
    // The window does not shrink for the iOS keyboard; suggestions must stay above it and the bar.
    tooltips({
      position: "fixed",
      tooltipSpace: () => {
        const covered = keyboard.height ? keyboard.height + TOOLBAR : 0;
        return { top: 0, left: 0, right: innerWidth, bottom: innerHeight - covered };
      },
    }),
    autocompletion({ override: completionSources, icons: false, activateOnTyping: true }),
    Prec.high(keymap.of([...tableKeymap, ...markdownKeymap])),
    keymap.of([
      ...closeBracketsKeymap,
      ...completionKeymap,
      ...searchKeymap,
      ...historyKeymap,
      ...foldKeymap,
      indentWithTab,
      ...defaultKeymap,
    ]),
    EditorView.contentAttributes.of({
      spellcheck: String(o.spellcheck),
      autocorrect: "on",
      autocapitalize: "sentences",
    }),
    preview.of(o.source ? [] : livePreview),
    access.of(reading(o.readOnly)),
    handlers,
    EditorView.updateListener.of((u) => {
      if (u.docChanged && !external.applying) o.onChange();
    }),
  ];

  const view = new EditorView({
    parent: o.parent,
    state: EditorState.create({ doc: o.text, extensions }),
  });
  if (o.frontmatter) view.dispatch({ effects: setFrontmatter.of(o.frontmatter) });
  // Settings that change rendering (link dates) redraw every editor.
  const redraw = () => view.dispatch({ effects: refresh.of(null) });
  window.addEventListener("bedrock:redraw", redraw);
  const onViewImage = (e: Event) => {
    const detail = (e as CustomEvent<{ src: string; alt: string }>).detail;
    if (detail?.src) openImageViewer(detail.src, detail.alt ?? "");
  };
  view.dom.addEventListener("bedrock:view-image", onViewImage);
  // When the keyboard rises the editor shrinks under the caret; bring the caret back into view.
  const stopKeyboard = onKeyboardShown(() => {
    if (!view.hasFocus) return;
    const head = view.state.selection.main.head;
    view.dispatch({ effects: EditorView.scrollIntoView(head, { y: "nearest", yMargin: 48 }) });
  });

  /** A change made to `base`, moved past whatever has been typed since. */
  const carried = (base: string, change: { from: number; to: number; insert: string }): ChangeSet => {
    const typed = minimalChange(base, view.state.doc.toString());
    const changes = ChangeSet.of(change, base.length);
    return typed ? changes.map(ChangeSet.of(typed, base.length)) : changes;
  };

  return {
    view,
    setSource(source) {
      view.dispatch({ effects: preview.reconfigure(source ? [] : livePreview) });
      // The frontmatter hides again: a caret left inside it would type into the YAML.
      const fm = view.state.field(frontmatterField, false);
      if (!source && fm && fm[1] > fm[0]) {
        const to = Math.min(fm[1], view.state.doc.length);
        const sel = view.state.selection;
        if (sel.ranges.some((r) => r.anchor < to || r.head < to))
          view.dispatch({
            selection: EditorSelection.create(
              sel.ranges.map((r) => EditorSelection.range(Math.max(r.anchor, to), Math.max(r.head, to))),
              sel.mainIndex,
            ),
          });
      }
    },
    setReadOnly(readOnly) {
      view.dispatch({ effects: access.reconfigure(reading(readOnly)) });
      if (readOnly) (view.contentDOM.ownerDocument.activeElement as HTMLElement | null)?.blur?.();
    },
    setFrontmatter(range) {
      const current = view.state.field(frontmatterField, false);
      if (JSON.stringify(current) !== JSON.stringify(range)) view.dispatch({ effects: setFrontmatter.of(range) });
    },
    applyText(text, base) {
      const change = minimalChange(base, text);
      if (!change) return;
      external.applying = true;
      try {
        // From disk: the file is the truth, frontmatter included, and not an undo step.
        view.dispatch({
          changes: carried(base, change),
          filter: false,
          annotations: Transaction.addToHistory.of(false),
        });
      } finally {
        external.applying = false;
      }
    },
    applyEdit({ from, to, insert, frontmatter }, base) {
      view.dispatch({
        changes: carried(base, { from, to, insert }),
        effects: setFrontmatter.of(frontmatter),
        // The panel owns the frontmatter: not an undo step, so body undo never rewrites properties.
        filter: false,
        annotations: Transaction.addToHistory.of(false),
      });
    },
    destroy() {
      window.removeEventListener("bedrock:redraw", redraw);
      view.dom.removeEventListener("bedrock:view-image", onViewImage);
      stopKeyboard();
      view.destroy();
    },
  };
}
