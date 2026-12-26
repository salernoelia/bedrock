// Hanging indent for list items: wrapped lines of a bullet, numbered or task item start under its
// first word, at every nesting depth. The marker's width is measured as rendered (bullet widget,
// "12.", checkbox, indentation), so it holds for any font and whether the marker shows as source.

import { type Extension, type Range, RangeSet, StateEffect, StateField } from "@codemirror/state";
import { syntaxTree } from "@codemirror/language";
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";

/** Indentation, list marker and an optional task box: everything before the item's text. */
const PREFIX = /^(\s*)([-*+]|\d{1,9}[.)])[ \t]+(\[[ xX]\][ \t]+)?/;

/** Line start → rendered prefix width in px. */
const setHang = StateEffect.define<Map<number, number>>();

const hangField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(deco, tr) {
    for (const e of tr.effects)
      if (e.is(setHang)) {
        const out: Range<Decoration>[] = [];
        for (const [from, w] of [...e.value].sort((a, b) => a[0] - b[0]))
          out.push(
            Decoration.line({
              class: "cm-hang",
              attributes: { style: `padding-left:calc(var(--space-1) + ${w}px);text-indent:-${w}px` },
            }).range(from),
          );
        return RangeSet.of(out);
      }
    return tr.docChanged ? deco.map(tr.changes) : deco;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const measurer = ViewPlugin.fromClass(
  class {
    constructor(view: EditorView) {
      this.schedule(view);
    }
    update(u: ViewUpdate) {
      // Own effects change nothing measurable; everything else may move a marker.
      if (u.transactions.some((t) => t.effects.some((e) => e.is(setHang))) && !u.docChanged) return;
      if (u.docChanged || u.viewportChanged || u.geometryChanged || u.selectionSet) this.schedule(u.view);
    }
    schedule(view: EditorView) {
      view.requestMeasure({
        key: this,
        read: (v) => {
          const widths = new Map<number, number>();
          for (const { from, to } of v.visibleRanges) {
            for (let pos = from; pos <= to;) {
              const line = v.state.doc.lineAt(pos);
              const m = PREFIX.exec(line.text);
              if (m) {
                // The first row starts at the line box's left + padding + text-indent, whatever
                // indent is applied now; a widget at the line start would hide that edge.
                const el = v.domAtPos(line.from).node;
                const box = (el instanceof HTMLElement ? el : el.parentElement)?.closest<HTMLElement>(".cm-line");
                const text = v.coordsAtPos(line.from + m[0].length, 1);
                if (box && text) {
                  const cs = getComputedStyle(box);
                  const start =
                    box.getBoundingClientRect().left + parseFloat(cs.paddingLeft) + parseFloat(cs.textIndent);
                  const w = Math.round(text.left - start);
                  if (w > 0) widths.set(line.from, w);
                }
              }
              pos = line.to + 1;
            }
          }
          return { widths, ranges: v.visibleRanges.map((r) => [r.from, r.to] as const) };
        },
        write: ({ widths, ranges }, v) => {
          const current = new Map<number, number>();
          v.state.field(hangField).between(0, v.state.doc.length, (from, _to, d) => {
            const style = (d.spec as { attributes?: { style?: string } }).attributes?.style ?? "";
            const w = Number(/text-indent:-(\d+)px/.exec(style)?.[1]);
            if (w) current.set(from, w);
          });
          // Lines scrolled out of view keep their last indent, so their height never jumps.
          const next = new Map([...current].filter(([from]) => !ranges.some(([a, b]) => from >= a && from <= b)));
          for (const [k, w] of widths) next.set(k, w);
          const same = current.size === next.size && [...next].every(([k, w]) => current.get(k) === w);
          if (!same) queueMicrotask(() => v.dispatch({ effects: setHang.of(next) }));
        },
      });
    }
  },
);

/** Nesting depth of the list item whose marker is at `pos`: 0 for a top-level item. */
function depth(view: EditorView, pos: number): number {
  let n = 0;
  for (let node = syntaxTree(view.state).resolveInner(pos, 1).node; node; node = node.parent!)
    if (node.name === "BulletList" || node.name === "OrderedList") n++;
    else if (!node.parent) break;
  return Math.max(0, n - 1);
}

function indents(view: EditorView): DecorationSet {
  const out: Range<Decoration>[] = [];
  for (const { from, to } of view.visibleRanges) {
    for (let pos = from; pos <= to;) {
      const line = view.state.doc.lineAt(pos);
      const m = PREFIX.exec(line.text);
      const lead = m?.[1]?.length ?? 0;
      if (m && lead > 0) {
        const level = depth(view, line.from + lead);
        // Two spaces or a tab per level render far narrower than they read in source; each level
        // gets the same clear step, whichever whitespace the file uses.
        if (level > 0)
          out.push(
            Decoration.mark({
              class: "cm-list-indent",
              attributes: { style: `width:calc(${level} * var(--list-indent))` },
            }).range(line.from, line.from + lead),
          );
      }
      pos = line.to + 1;
    }
  }
  return Decoration.set(out, true);
}

const indentPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = indents(view);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state))
        this.decorations = indents(u.view);
    }
  },
  { decorations: (p) => p.decorations },
);

export const hangingIndent: Extension = [
  indentPlugin,
  hangField,
  measurer,
  EditorView.baseTheme({
    // Only the line's own first row hangs; widgets inside (bullet, box, chips) keep their layout.
    ".cm-hang *": { textIndent: "0" },
    ".cm-list-indent": { display: "inline-block", overflow: "hidden", verticalAlign: "top" },
  }),
];
