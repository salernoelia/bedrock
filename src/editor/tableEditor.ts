// Table editor: the markdown table rendered as a grid whose cells are edited in place. Every edit
// writes the whole table back as aligned markdown, so the file stays a standard GFM table.

import { syntaxTree } from "@codemirror/language";
import { StateEffect, StateField } from "@codemirror/state";
import { WidgetType, type EditorView } from "@codemirror/view";
import { separator, showMenu, type MenuItem } from "../lib/menu.svelte";
import { realign } from "./table";
import { inlineHtml, tableCells } from "./widgets";

type Align = "left" | "center" | "right";

export interface Table {
  rows: string[][];
  align: Align[];
}

export function parseTable(source: string): Table {
  const lines = source.split("\n").filter((l) => l.trim());
  const align = tableCells(lines[1] ?? "").map((c): Align =>
    c.startsWith(":") && c.endsWith(":") ? "center" : c.endsWith(":") ? "right" : "left",
  );
  const rows = lines.filter((_, i) => i !== 1).map(tableCells);
  const cols = Math.max(align.length, ...rows.map((r) => r.length));
  return {
    rows: rows.map((r) => Array.from({ length: cols }, (_, i) => r[i] ?? "")),
    align: Array.from({ length: cols }, (_, i) => align[i] ?? "left"),
  };
}

export function printTable(t: Table): string {
  const esc = (c: string) => c.replace(/\n/g, " ").replace(/(?<!\\)\|/g, "\\|");
  const marker = (a: Align) => (a === "center" ? ":---:" : a === "right" ? "---:" : "---");
  const lines = [t.rows[0] ?? [], t.align.map(marker), ...t.rows.slice(1)].map(
    (r, i) => `| ${(i === 1 ? r : r.map(esc)).join(" | ")} |`,
  );
  return realign(lines.join("\n"));
}

/** A table whose markdown is shown instead of the grid, chosen from the cell menu. */
export const editTableSource = StateEffect.define<number | null>();
export const rawTable = StateField.define<number | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(editTableSource)) return e.value;
    return value === null ? null : tr.changes.mapPos(value);
  },
});

/** One table operation, shared by the cell menu and the command palette. Returns the cell to focus. */
export interface TableOp {
  id: string;
  label: string;
  group: "row" | "column" | "align" | "delete";
  disabled?: (t: Table, r: number, c: number) => boolean;
  apply: (t: Table, r: number, c: number) => { row: number; col: number } | void;
}

const blank = (t: Table) => Array<string>(t.align.length).fill("");

export const TABLE_OPS: TableOp[] = [
  {
    id: "row-above",
    label: "Insert row above",
    group: "row",
    disabled: (_t, r) => r === 0,
    apply: (t, r, c) => (t.rows.splice(r, 0, blank(t)), { row: r, col: c }),
  },
  {
    id: "row-below",
    label: "Insert row below",
    group: "row",
    apply: (t, r, c) => (t.rows.splice(r + 1, 0, blank(t)), { row: r + 1, col: c }),
  },
  {
    id: "col-left",
    label: "Insert column left",
    group: "column",
    apply: (t, r, c) => (t.rows.forEach((x) => x.splice(c, 0, "")), t.align.splice(c, 0, "left"), { row: r, col: c }),
  },
  {
    id: "col-right",
    label: "Insert column right",
    group: "column",
    apply: (t, r, c) => (
      t.rows.forEach((x) => x.splice(c + 1, 0, "")),
      t.align.splice(c + 1, 0, "left"),
      { row: r, col: c + 1 }
    ),
  },
  {
    id: "row-up",
    label: "Move row up",
    group: "row",
    disabled: (_t, r) => r <= 1,
    apply: (t, r, c) => (swap(t.rows, r, r - 1), { row: r - 1, col: c }),
  },
  {
    id: "row-down",
    label: "Move row down",
    group: "row",
    disabled: (t, r) => r === 0 || r >= t.rows.length - 1,
    apply: (t, r, c) => (swap(t.rows, r, r + 1), { row: r + 1, col: c }),
  },
  {
    id: "col-left-move",
    label: "Move column left",
    group: "column",
    disabled: (_t, _r, c) => c === 0,
    apply: (t, r, c) => (t.rows.forEach((x) => swap(x, c, c - 1)), swap(t.align, c, c - 1), { row: r, col: c - 1 }),
  },
  {
    id: "col-right-move",
    label: "Move column right",
    group: "column",
    disabled: (t, _r, c) => c >= t.align.length - 1,
    apply: (t, r, c) => (t.rows.forEach((x) => swap(x, c, c + 1)), swap(t.align, c, c + 1), { row: r, col: c + 1 }),
  },
  { id: "align-left", label: "Align column left", group: "align", apply: (t, _r, c) => void (t.align[c] = "left") },
  {
    id: "align-center",
    label: "Align column center",
    group: "align",
    apply: (t, _r, c) => void (t.align[c] = "center"),
  },
  { id: "align-right", label: "Align column right", group: "align", apply: (t, _r, c) => void (t.align[c] = "right") },
  {
    id: "sort-asc",
    label: "Sort by column, A to Z",
    group: "align",
    apply: (t, _r, c) => void t.rows.splice(1, Infinity, ...sortRows(t.rows.slice(1), c, 1)),
  },
  {
    id: "sort-desc",
    label: "Sort by column, Z to A",
    group: "align",
    apply: (t, _r, c) => void t.rows.splice(1, Infinity, ...sortRows(t.rows.slice(1), c, -1)),
  },
  {
    id: "row-delete",
    label: "Delete row",
    group: "delete",
    disabled: (t, r) => r === 0 || t.rows.length <= 2,
    apply: (t, r, c) => (t.rows.splice(r, 1), { row: Math.min(r, t.rows.length - 1), col: c }),
  },
  {
    id: "col-delete",
    label: "Delete column",
    group: "delete",
    disabled: (t) => t.align.length <= 1,
    apply: (t, r, c) => (
      t.rows.forEach((x) => x.splice(c, 1)),
      t.align.splice(c, 1),
      { row: r, col: Math.max(0, c - 1) }
    ),
  },
];

function swap<T>(list: T[], a: number, b: number): void {
  const x = list[a] as T;
  list[a] = list[b] as T;
  list[b] = x;
}

function sortRows(rows: string[][], c: number, dir: 1 | -1): string[][] {
  const coll = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
  return [...rows].sort((a, b) => dir * coll.compare(a[c] ?? "", b[c] ?? ""));
}

/** Menu items for a cell, grouped by kind. */
function cellMenu(t: Table, r: number, c: number, run: (op: TableOp) => void): MenuItem[] {
  const out: MenuItem[] = [];
  let group: string | null = null;
  for (const op of TABLE_OPS) {
    if (group && op.group !== group) out.push(separator);
    group = op.group;
    out.push({ label: op.label, disabled: op.disabled?.(t, r, c), run: () => run(op) });
  }
  return out;
}

/** The cell last edited in a table grid, so palette commands know where they apply. */
let lastCell: { view: EditorView; wrap: HTMLElement; cell: HTMLElement; row: number; col: number } | null = null;

/** Runs a table operation on the last edited cell, or the cell at the cursor in a table's markdown. */
export function runTableOp(view: EditorView, id: string): boolean {
  const op = TABLE_OPS.find((o) => o.id === id);
  if (!op) return false;
  let at: { from: number; row: number; col: number } | null = null;
  if (lastCell?.view === view && lastCell.wrap.isConnected)
    at = { from: view.posAtDOM(lastCell.wrap), row: lastCell.row, col: lastCell.col };
  else {
    const head = view.state.selection.main.head;
    const before = view.state.doc.lineAt(head);
    const pipes = (before.text.slice(0, head - before.from).match(/(?<!\\)\|/g)?.length ?? 1) - 1;
    at = { from: head, row: -1, col: Math.max(0, pipes) };
  }
  let node = syntaxTree(view.state).resolveInner(Math.min(at.from + 1, view.state.doc.length), 1);
  while (node.parent && node.name !== "Table") node = node.parent;
  if (node.name !== "Table") return false;
  const source = view.state.sliceDoc(node.from, node.to);
  if (at.row < 0) {
    const idx = view.state.doc.lineAt(at.from).number - view.state.doc.lineAt(node.from).number;
    at.row = idx <= 1 ? 0 : idx - 1;
  }
  const t = parseTable(source);
  const r = Math.min(at.row, t.rows.length - 1);
  const c = Math.min(at.col, t.align.length - 1);
  // A cell still being typed in has not been written back yet.
  const typing = lastCell?.view === view && lastCell.cell === document.activeElement ? lastCell.cell : null;
  if (typing) (t.rows[r] as string[])[c] = (typing.textContent ?? "").trim();
  if (op.disabled?.(t, r, c)) return true;
  const focus = op.apply(t, r, c) ?? { row: r, col: c };
  pendingFocus = { from: node.from, ...focus };
  view.dispatch({ changes: { from: node.from, to: node.to, insert: printTable(t) } });
  queueMicrotask(() => restoreFocus(view));
  return true;
}

/** A new table with `cols` columns and `rows` body rows; the cursor lands in the first header cell. */
export function newTable(cols = 3, rows = 2): string {
  const t: Table = {
    rows: [
      Array.from({ length: cols }, (_, i) => `Column ${i + 1}`),
      ...Array.from({ length: rows }, () => Array<string>(cols).fill("")),
    ],
    align: Array<"left">(cols).fill("left"),
  };
  return printTable(t);
}

/** Where focus goes after the next rebuild: the same table, a given cell. */
let pendingFocus: { from: number; row: number; col: number } | null = null;

export class TableEditorWidget extends WidgetType {
  constructor(readonly source: string) {
    super();
  }

  override eq(o: TableEditorWidget): boolean {
    return o.source === this.source;
  }

  override ignoreEvent(): boolean {
    return true;
  }

  toDOM(view: EditorView): HTMLElement {
    const table = parseTable(this.source);
    const wrap = document.createElement("div");
    wrap.className = "cm-table-wrap";
    const grid = document.createElement("table");
    grid.className = "cm-table";
    wrap.append(grid);

    const from = () => view.posAtDOM(wrap);
    const write = (next: Table, focus?: { row: number; col: number }) => {
      const at = from();
      // Keep whatever followed the last row (newline, blank line): it separates the table from the next block.
      const text = printTable(next) + (/\s*$/.exec(this.source)?.[0] ?? "");
      if (focus) pendingFocus = { from: at, ...focus };
      if (text !== this.source) view.dispatch({ changes: { from: at, to: at + this.source.length, insert: text } });
      else if (focus) restoreFocus(view);
    };
    const clone = (): Table => ({ rows: table.rows.map((r) => [...r]), align: [...table.align] });

    table.rows.forEach((row, r) => {
      const tr = grid.insertRow();
      row.forEach((cell, c) => {
        const td = document.createElement(r === 0 ? "th" : "td");
        td.style.textAlign = table.align[c] ?? "left";
        td.dataset.row = String(r);
        td.dataset.col = String(c);
        td.innerHTML = inlineHtml(cell) || "<br>";
        td.contentEditable = "true";
        td.spellcheck = true;
        // Raw markdown while editing, rendered otherwise.
        td.addEventListener("focus", () => {
          lastCell = { view, wrap, cell: td, row: r, col: c };
          td.textContent = cell;
          caretToEnd(td);
        });
        const commit = (focus?: { row: number; col: number }) => {
          const value = (td.textContent ?? "").trim();
          const next = clone();
          (next.rows[r] as string[])[c] = value;
          write(next, focus);
        };
        td.addEventListener("blur", () => {
          if (!pendingFocus) commit();
        });
        td.addEventListener("keydown", (e) => {
          const cols = row.length;
          if (e.key.toLowerCase() === "a" && (e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey) {
            // The browser would select the whole note around the cell, and the next key replace it.
            e.preventDefault();
            getSelection()?.selectAllChildren(td);
          } else if (e.key === "Tab") {
            e.preventDefault();
            let nr = r;
            let nc = c + (e.shiftKey ? -1 : 1);
            if (nc >= cols) [nr, nc] = [r + 1, 0];
            if (nc < 0) [nr, nc] = [r - 1, cols - 1];
            if (nr < 0) return;
            if (nr >= table.rows.length) {
              const next = clone();
              (next.rows[r] as string[])[c] = (td.textContent ?? "").trim();
              next.rows.push(Array(cols).fill(""));
              pendingFocus = { from: from(), row: nr, col: nc };
              write(next, { row: nr, col: nc });
              return;
            }
            pendingFocus = { from: from(), row: nr, col: nc };
            commit({ row: nr, col: nc });
          } else if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            const nr = r + 1;
            const next = clone();
            (next.rows[r] as string[])[c] = (td.textContent ?? "").trim();
            if (nr >= next.rows.length) next.rows.push(Array(cols).fill(""));
            pendingFocus = { from: from(), row: nr, col: c };
            write(next, { row: nr, col: c });
          } else if (e.key === "Escape") {
            e.preventDefault();
            td.blur();
            view.focus();
          }
        });
        td.addEventListener("contextmenu", (e) => {
          const t = clone();
          showMenu(e, [
            ...cellMenu(t, r, c, (op) => {
              const focus = op.apply(t, r, c);
              write(t, focus ?? undefined);
            }),
            separator,
            {
              label: "Edit as markdown",
              run: () => {
                const at = from();
                view.dispatch({ effects: editTableSource.of(at), selection: { anchor: at + 2 } });
                view.focus();
              },
            },
          ]);
        });
        tr.append(td);
      });
    });

    const addRow = document.createElement("button");
    addRow.className = "cm-table-add cm-table-add-row";
    addRow.title = "Add row";
    addRow.textContent = "+";
    addRow.addEventListener("mousedown", (e) => {
      e.preventDefault();
      const t = clone();
      t.rows.push(Array(table.align.length).fill(""));
      write(t, { row: t.rows.length - 1, col: 0 });
    });
    const addCol = document.createElement("button");
    addCol.className = "cm-table-add cm-table-add-col";
    addCol.title = "Add column";
    addCol.textContent = "+";
    addCol.addEventListener("mousedown", (e) => {
      e.preventDefault();
      const t = clone();
      t.rows.forEach((x) => x.push(""));
      t.align.push("left");
      write(t, { row: 0, col: t.align.length - 1 });
    });
    wrap.append(addCol, addRow);
    if (pendingFocus) queueMicrotask(() => restoreFocus(view));
    return wrap;
  }
}

function caretToEnd(el: HTMLElement): void {
  const range = document.createRange();
  range.selectNodeContents(el);
  range.collapse(false);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

function restoreFocus(view: EditorView): void {
  const f = pendingFocus;
  if (!f) return;
  pendingFocus = null;
  requestAnimationFrame(() => {
    const { node } = view.domAtPos(Math.min(f.from, view.state.doc.length));
    const el = node instanceof HTMLElement ? node : node.parentElement;
    const wrap =
      el?.closest(".cm-table-wrap") ??
      el?.querySelector?.(".cm-table-wrap") ??
      (el?.nextElementSibling?.classList.contains("cm-table-wrap") ? el.nextElementSibling : null);
    const cell = wrap?.querySelector<HTMLElement>(`[data-row="${f.row}"][data-col="${f.col}"]`);
    if (!cell) return;
    cell.focus();
  });
}
