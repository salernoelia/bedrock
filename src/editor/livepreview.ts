// Live preview: a construct renders unless the selection touches it. Inline constructs are decorated
// for the visible range by a view plugin; block widgets (tables, display math, diagrams, frontmatter) come
// from a state field because block decorations cannot come from plugins.

import { syntaxTree } from "@codemirror/language";
import {
  EditorSelection,
  EditorState,
  Facet,
  type Range,
  RangeSet,
  StateEffect,
  StateField,
  type Extension,
  type Transaction,
} from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { convertFileSrc } from "@tauri-apps/api/core";
import { decodeTarget } from "../lib/url";
import { resolved } from "./resolve";
import { mentionAt } from "./people";
import { rawTable, TableEditorWidget } from "./tableEditor";
import {
  BulletWidget,
  CheckboxWidget,
  CodeHeaderWidget,
  DrawingWidget,
  ImageWidget,
  LinkDateWidget,
  MathWidget,
  MermaidWidget,
  RuleWidget,
} from "./widgets";

export interface NoteContext {
  path: string;
  /** Creation and modification time of a directory file, for link dates; `null` hides them. */
  dates: (path: string) => { created: number; modified: number } | null;
  /** Absolute directory root, or the note's folder for loose files. */
  root: string;
  loose: boolean;
}

export const noteContext = Facet.define<NoteContext, NoteContext>({
  combine: (v) => v[0] ?? { path: "", root: "", loose: true, dates: () => null },
});

/** Frontmatter range from Rust (`core::extract`), the single definition of where it ends. */
export const setFrontmatter = StateEffect.define<[number, number] | null>();
export const frontmatterField = StateField.define<[number, number] | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setFrontmatter)) return e.value;
    if (!value || !tr.docChanged) return value;
    return [tr.changes.mapPos(value[0]), tr.changes.mapPos(value[1], 1)];
  },
});

/** Forces a redraw after async lookups (link resolution) finish. */
export const refresh = StateEffect.define<null>();

const enter = StateEffect.define<null>();
/** Whether the caret has been put anywhere yet. A note just opened shows no markdown at its first line. */
const entered = StateField.define<boolean>({
  create: () => false,
  update: (value, tr) => value || tr.isUserEvent("select") || tr.effects.some((e) => e.is(enter)),
  provide: () => EditorView.focusChangeEffect.of((_, focusing) => (focusing ? enter.of(null) : null)),
});

const IMAGE = /\.(png|jpe?g|gif|webp|svg|bmp|avif)$/i;

function touches(state: EditorState, from: number, to: number): boolean {
  return state.field(entered) && state.selection.ranges.some((r) => r.from <= to && r.to >= from);
}

function lineTouches(state: EditorState, from: number, to: number): boolean {
  const a = state.doc.lineAt(from).from;
  const b = state.doc.lineAt(to).to;
  return touches(state, a, b);
}

export function assetUrl(ctx: NoteContext, path: string): string {
  if (/^(https?:|data:|blob:)/.test(path)) return path;
  const abs = path.startsWith("/") || /^[A-Za-z]:/.test(path) ? path : `${ctx.root}/${path}`;
  return convertFileSrc(abs);
}

const hide = Decoration.replace({});
const lineDeco = (cls: string) => Decoration.line({ class: cls });
const markDeco = (cls: string, attrs?: Record<string, string>) => Decoration.mark({ class: cls, attributes: attrs });

function inlineDecorations(view: EditorView): DecorationSet {
  const { state } = view;
  const ctx = state.facet(noteContext);
  const fm = state.field(frontmatterField, false);
  const out: Range<Decoration>[] = [];
  const redraw = () => view.dispatch({ effects: refresh.of(null) });
  const text = (a: number, b: number) => state.sliceDoc(a, b);

  for (const { from, to } of view.visibleRanges) {
    syntaxTree(state).iterate({
      from,
      to,
      enter: (n) => {
        if (fm && n.from < fm[1]) return n.to > fm[1];
        const node = n.node;
        const name = n.name;
        if (name.startsWith("ATXHeading")) {
          const level = Number(name.slice(10)) || 1;
          out.push(lineDeco(`cm-h cm-h${level}`).range(state.doc.lineAt(n.from).from));
          const mark = node.getChild("HeaderMark");
          if (mark && !lineTouches(state, n.from, n.to)) {
            const end = Math.min(mark.to + 1, n.to);
            out.push(hide.range(mark.from, end));
          }
          return;
        }
        switch (name) {
          case "Emphasis":
          case "StrongEmphasis":
          case "Strikethrough":
          case "Highlight":
          case "InlineCode":
            if (!touches(state, n.from, n.to)) {
              for (const c of children(node, ["EmphasisMark", "StrikethroughMark", "HighlightMark", "CodeMark"]))
                out.push(hide.range(c.from, c.to));
            }
            if (name === "Highlight") out.push(markDeco("cm-highlight").range(n.from, n.to));
            if (name === "InlineCode") out.push(markDeco("cm-inline-code").range(n.from, n.to));
            return name !== "InlineCode";
          case "Link": {
            const marks = children(node, ["LinkMark"]);
            const url = node.getChild("URL");
            const open = marks[0];
            const mid = marks[1];
            if (!open || !mid || !url) return;
            const href = text(url.from, url.to);
            out.push(markDeco("cm-link", { "data-link": href }).range(open.to, mid.from));
            if (!touches(state, n.from, n.to)) {
              out.push(hide.range(open.from, open.to));
              out.push(hide.range(mid.from, n.to));
            }
            return false;
          }
          case "Image": {
            const url = node.getChild("URL");
            if (!url) return false;
            const src = text(url.from, url.to).replace(/^<|>$/g, "");
            const alt = text(n.from + 2, node.getChild("LinkMark", "URL")?.from ?? n.from + 2);
            const show = (path: string) =>
              Decoration.widget({ widget: new ImageWidget(assetUrl(ctx, path), null, alt), side: 1 });
            const local = /^(https?:|data:|blob:)/.test(src)
              ? src
              : ctx.loose
                ? `${ctx.root}/${decodeTarget(src)}`
                : resolved(decodeTarget(src), ctx.path, redraw);
            if (local) {
              if (touches(state, n.from, n.to)) out.push(show(local).range(n.to));
              else out.push(Decoration.replace({ widget: show(local).spec.widget }).range(n.from, n.to));
            }
            return false;
          }
          case "WikiLink":
          case "Embed": {
            wiki(state, ctx, n.from, n.to, name === "Embed", out, redraw);
            return false;
          }
          case "Tag":
            out.push(markDeco("cm-tag", { "data-tag": text(n.from + 1, n.to) }).range(n.from, n.to));
            return false;
          case "URL":
            if (node.parent?.name !== "Link" && node.parent?.name !== "Image")
              out.push(markDeco("cm-url", { "data-link": text(n.from, n.to) }).range(n.from, n.to));
            return false;
          case "Autolink": {
            const url = node.getChild("URL");
            if (url) out.push(markDeco("cm-url", { "data-link": text(url.from, url.to) }).range(n.from, n.to));
            return false;
          }
          case "Comment":
            out.push(markDeco("cm-comment").range(n.from, n.to));
            return false;
          case "InlineMath":
            if (!touches(state, n.from, n.to))
              out.push(
                Decoration.replace({ widget: new MathWidget(text(n.from + 1, n.to - 1), false) }).range(n.from, n.to),
              );
            return false;
          case "ListMark": {
            const item = node.parent;
            const list = item?.parent;
            const task = item?.getChild("Task");
            if (task) {
              if (!touches(state, n.from, task.from + 3)) out.push(hide.range(n.from, Math.min(n.to + 1, task.from)));
              return;
            }
            if (list?.name === "BulletList" && !touches(state, n.from, n.to))
              out.push(Decoration.replace({ widget: new BulletWidget() }).range(n.from, n.to));
            return;
          }
          case "TaskMarker": {
            const checked = /x/i.test(text(n.from, n.to));
            // Same span as the list mark's check above, so the dash and the box switch together.
            const mark = node.parent?.parent?.getChild("ListMark");
            if (!touches(state, mark?.from ?? n.from, n.to))
              out.push(Decoration.replace({ widget: new CheckboxWidget(checked, n.from) }).range(n.from, n.to));
            if (checked) {
              const line = state.doc.lineAt(n.from);
              if (n.to + 1 < line.to) out.push(markDeco("cm-task-done").range(n.to + 1, line.to));
            }
            return;
          }
          case "Blockquote":
            quote(state, node, out);
            return;
          case "HorizontalRule":
            if (!lineTouches(state, n.from, n.to))
              out.push(Decoration.replace({ widget: new RuleWidget() }).range(n.from, n.to));
            return;
          case "FencedCode":
            fenced(state, node, out);
            return;
          case "FootnoteReference":
            out.push(markDeco("cm-footnote").range(n.from, n.to));
            return false;
        }
        return;
      },
    });
    mentions(state, from, to, fm ?? null, out);
  }
  return Decoration.set(out, true);
}

/** Nodes whose text is literal, never a mention. */
const NO_MENTIONS = new Set([
  "InlineCode",
  "FencedCode",
  "CodeBlock",
  "CodeText",
  "URL",
  "Link",
  "WikiLink",
  "Comment",
]);

/** `@Full Name` of a known contact: shown as a mention that opens the contact. */
function mentions(state: EditorState, from: number, to: number, fm: [number, number] | null, out: Range<Decoration>[]) {
  const text = state.sliceDoc(from, to);
  const tree = syntaxTree(state);
  for (const m of text.matchAll(/(?<=^|[\s(])@/g)) {
    const at = from + (m.index ?? 0);
    if (fm && at < fm[1]) continue;
    const line = state.doc.lineAt(at);
    const name = mentionAt(state.sliceDoc(at + 1, line.to));
    if (!name) continue;
    let literal = false;
    for (let n: SyntaxNode | null = tree.resolveInner(at, 1); n; n = n.parent)
      if (NO_MENTIONS.has(n.name)) literal = true;
    if (literal) continue;
    out.push(markDeco("cm-mention", { "data-person": name }).range(at, at + 1 + name.length));
  }
}

function children(node: SyntaxNode, names: string[]): SyntaxNode[] {
  const out: SyntaxNode[] = [];
  for (let c = node.firstChild; c; c = c.nextSibling) if (names.includes(c.name)) out.push(c);
  return out;
}

function wiki(
  state: EditorState,
  ctx: NoteContext,
  from: number,
  to: number,
  embed: boolean,
  out: Range<Decoration>[],
  redraw: () => void,
): void {
  const open = from + (embed ? 3 : 2);
  const close = to - 2;
  const inner = state.sliceDoc(open, close);
  const pipe = inner.indexOf("|");
  const target = (pipe < 0 ? inner : inner.slice(0, pipe)).trim();
  const alias = pipe < 0 ? null : inner.slice(pipe + 1);
  const file = target.split("#")[0] ?? "";
  const touched = touches(state, from, to);
  const path = file ? (ctx.loose ? null : resolved(file, ctx.path, redraw)) : ctx.path;

  if (embed && IMAGE.test(file)) {
    const width = alias && /^\d+(x\d+)?$/.test(alias) ? Number(alias.split("x")[0]) : null;
    const src = path ?? (ctx.loose ? `${ctx.root}/${file}` : null);
    if (src) {
      const widget = new ImageWidget(assetUrl(ctx, src), width, file);
      if (touched) out.push(Decoration.widget({ widget, side: 1 }).range(to));
      else out.push(Decoration.replace({ widget }).range(from, to));
      return;
    }
  }
  if (embed && path && /\.excalidraw(\.md)?$/i.test(path)) {
    const widget = new DrawingWidget(path, target);
    if (touched) out.push(Decoration.widget({ widget, side: 1, block: false }).range(to));
    else out.push(Decoration.replace({ widget }).range(from, to));
    return;
  }
  const dates = path && !embed ? ctx.dates(path) : null;
  if (dates) out.push(Decoration.widget({ widget: new LinkDateWidget(dates.created), side: 1 }).range(to));
  const cls = path === null ? "cm-wikilink cm-unresolved" : "cm-wikilink";
  out.push(markDeco(cls, { "data-link": target }).range(open, close));
  if (!touched) {
    out.push(hide.range(from, open));
    if (pipe >= 0) out.push(hide.range(open, open + pipe + 1));
    out.push(hide.range(close, to));
  }
}

const CALLOUT = /^\s*>\s*\[!([\w-]+)\][+-]?\s?/;

function quote(state: EditorState, node: SyntaxNode, out: Range<Decoration>[]): void {
  const first = state.doc.lineAt(node.from);
  const callout = CALLOUT.exec(first.text);
  const touched = lineTouches(state, node.from, node.to);
  for (let pos = node.from; pos <= node.to;) {
    const line = state.doc.lineAt(pos);
    const cls = callout ? `cm-callout cm-callout-${callout[1]?.toLowerCase()}` : "cm-quote";
    out.push(lineDeco(line.number === first.number && callout ? `${cls} cm-callout-title` : cls).range(line.from));
    const m = /^\s*>\s?/.exec(line.text);
    if (m && !touched) out.push(hide.range(line.from, line.from + m[0].length));
    pos = line.to + 1;
  }
  if (callout && !touched)
    out.push(hide.range(first.from + (/^\s*>\s?/.exec(first.text)?.[0].length ?? 0), first.from + callout[0].length));
}

function fenced(state: EditorState, node: SyntaxNode, out: Range<Decoration>[]): void {
  const first = state.doc.lineAt(node.from);
  const last = state.doc.lineAt(node.to);
  const info = node.getChild("CodeInfo");
  const lang = info ? state.sliceDoc(info.from, info.to).trim() : "";
  if (lang.toLowerCase() === "mermaid" && !lineTouches(state, node.from, node.to)) return;
  const code = node.getChild("CodeText");
  const touched = lineTouches(state, node.from, node.to);
  for (let n = first.number; n <= last.number; n++) {
    const line = state.doc.line(n);
    let cls = "cm-codeblock";
    if (n === first.number) cls += " cm-codeblock-first";
    if (n === last.number) cls += " cm-codeblock-last";
    out.push(lineDeco(cls).range(line.from));
  }
  if (!touched) {
    out.push(
      Decoration.replace({ widget: new CodeHeaderWidget(lang, code ? state.sliceDoc(code.from, code.to) : "") }).range(
        first.from,
        first.to,
      ),
    );
    if (last.number !== first.number && /^\s*(```|~~~)/.test(last.text)) out.push(hide.range(last.from, last.to));
  }
}

const inlinePlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = inlineDecorations(view);
    }
    update(u: ViewUpdate) {
      // Rebuilding during IME composition would move the composition DOM and break input.
      if (u.view.composing) return;
      const refreshed = u.transactions.some((t) =>
        t.effects.some((e) => e.is(refresh) || e.is(enter) || e.is(setFrontmatter)),
      );
      if (
        u.docChanged ||
        u.viewportChanged ||
        u.selectionSet ||
        refreshed ||
        syntaxTree(u.startState) !== syntaxTree(u.state)
      )
        this.decorations = inlineDecorations(u.view);
    }
  },
  { decorations: (v) => v.decorations },
);

function blockDecorations(state: EditorState): DecorationSet {
  const out: Range<Decoration>[] = [];
  const fm = state.field(frontmatterField, false);
  if (fm && fm[1] > fm[0] && fm[1] <= state.doc.length) {
    const end = Math.max(fm[0], fm[1] - (state.sliceDoc(fm[1] - 1, fm[1]) === "\n" ? 1 : 0));
    out.push(Decoration.replace({ block: true }).range(fm[0], end));
  }
  syntaxTree(state).iterate({
    enter: (n) => {
      if (fm && n.from < fm[1]) return n.to > fm[1];
      if (n.name === "Document") return true;
      const touched = lineTouches(state, n.from, n.to);
      // Tables stay a grid while the cursor passes; their markdown shows only when asked for.
      const raw = state.field(rawTable, false);
      if (n.name === "Table" && !(raw !== null && raw !== undefined && raw >= n.from && raw <= n.to && touched)) {
        out.push(
          Decoration.replace({ widget: new TableEditorWidget(state.sliceDoc(n.from, n.to)), block: true }).range(
            n.from,
            n.to,
          ),
        );
      } else if (n.name === "BlockMath" && !touched) {
        const src = state.sliceDoc(n.from, n.to).trim().replace(/^\$\$/, "").replace(/\$\$$/, "");
        out.push(Decoration.replace({ widget: new MathWidget(src.trim(), true), block: true }).range(n.from, n.to));
      } else if (n.name === "FencedCode" && !touched) {
        const info = n.node.getChild("CodeInfo");
        const code = n.node.getChild("CodeText");
        if (info && state.sliceDoc(info.from, info.to).trim().toLowerCase() === "mermaid") {
          out.push(
            Decoration.replace({
              widget: new MermaidWidget(code ? state.sliceDoc(code.from, code.to) : ""),
              block: true,
            }).range(n.from, n.to),
          );
        }
      } else if (["Blockquote", "BulletList", "OrderedList"].includes(n.name)) {
        return true;
      }
      return false;
    },
  });
  return Decoration.set(out, true);
}

const blockField = StateField.define<DecorationSet>({
  create: (s) => blockDecorations(s),
  update(deco, tr) {
    const tree = syntaxTree(tr.state) !== syntaxTree(tr.startState);
    if (tr.docChanged || tr.selection || tree || tr.effects.some((e) => e.is(enter) || e.is(setFrontmatter)))
      return blockDecorations(tr.state);
    return deco;
  },
  provide: (f) => [EditorView.decorations.from(f), EditorView.atomicRanges.of((v) => frontmatterAtomic(v.state))],
});

function frontmatterAtomic(state: EditorState): RangeSet<Decoration> {
  const fm = state.field(frontmatterField, false);
  if (!fm || fm[1] <= fm[0]) return Decoration.none;
  return Decoration.set([hide.range(fm[0], Math.min(fm[1], state.doc.length))]);
}

/** The frontmatter range after `tr`, from the new range if the transaction carries one. */
function frontmatterAfter(tr: Transaction): [number, number] | null {
  for (const e of tr.effects) if (e.is(setFrontmatter)) return e.value;
  const fm = tr.startState.field(frontmatterField, false);
  return fm ? [tr.changes.mapPos(fm[0], -1), tr.changes.mapPos(fm[1], 1)] : null;
}

/**
 * The properties panel owns the frontmatter while it is hidden here: body edits never reach into it
 * (backspace at the first line, select all and delete), and the caret never rests inside it (focus
 * arriving from the properties lands at document start, where typing would corrupt the YAML).
 * Edits that come from the panel or from disk are dispatched with `filter: false`.
 */
const protectFrontmatter: Extension = [
  EditorState.changeFilter.of((tr) => {
    const fm = tr.startState.field(frontmatterField, false);
    return fm && fm[1] > fm[0] ? [fm[0], fm[1]] : true;
  }),
  EditorState.transactionFilter.of((tr) => {
    const fm = frontmatterAfter(tr);
    if (!fm || fm[1] <= fm[0]) return tr;
    const sel = tr.newSelection;
    const inside = (n: number) => n < fm[1];
    if (!sel.ranges.some((r) => inside(r.anchor) || inside(r.head))) return tr;
    const to = Math.min(fm[1], tr.newDoc.length);
    return [
      tr,
      {
        selection: EditorSelection.create(
          sel.ranges.map((r) => EditorSelection.range(Math.max(r.anchor, to), Math.max(r.head, to))),
          sel.mainIndex,
        ),
        sequential: true,
      },
    ];
  }),
];

export const livePreview: Extension = [entered, rawTable, inlinePlugin, blockField, protectFrontmatter];
