// Table editing: Tab and Shift-Tab move between cells and realign the columns.

import { syntaxTree } from "@codemirror/language";
import type { KeyBinding } from "@codemirror/view";
import type { EditorView } from "@codemirror/view";
import { tableCells } from "./widgets";

/** Pads every column to its widest cell. */
export function realign(source: string): string {
  const rows = source.split("\n").map(tableCells);
  const cols = Math.max(...rows.map((r) => r.length));
  const widths = Array.from({ length: cols }, (_, c) =>
    Math.max(3, ...rows.map((r, i) => (i === 1 ? 3 : (r[c] ?? "").length))),
  );
  return rows
    .map((r, i) => {
      const cells = Array.from({ length: cols }, (_, c) => {
        const cell = r[c] ?? "";
        if (i !== 1) return cell.padEnd(widths[c] ?? 3);
        const left = cell.startsWith(":");
        const right = cell.endsWith(":");
        const dashes = "-".repeat((widths[c] ?? 3) - Number(left) - Number(right));
        return `${left ? ":" : ""}${dashes}${right ? ":" : ""}`;
      });
      return `| ${cells.join(" | ")} |`;
    })
    .join("\n");
}

function move(view: EditorView, dir: 1 | -1): boolean {
  const { state } = view;
  const head = state.selection.main.head;
  let table = syntaxTree(state).resolveInner(head, -1);
  while (table.parent && table.name !== "Table") table = table.parent;
  if (table.name !== "Table") return false;
  const source = state.sliceDoc(table.from, table.to);
  const aligned = realign(source);
  const before = source.slice(0, head - table.from).split("\n");
  const lineIdx = before.length - 1;
  const cellIdx = Math.max(0, (before[lineIdx]?.match(/(?<!\\)\|/g)?.length ?? 1) - 1);
  const lines = aligned.split("\n");
  const cols = tableCells(lines[0] ?? "").length;
  let row = lineIdx;
  let col = cellIdx + dir;
  if (col >= cols) {
    col = 0;
    row++;
  } else if (col < 0) {
    col = cols - 1;
    row--;
  }
  if (row === 1) row += dir;
  const insert = row >= lines.length ? `${aligned}\n| ${Array(cols).fill("   ").join(" | ")} |` : aligned;
  if (row < 0) return true;
  const outLines = insert.split("\n");
  let pos = table.from;
  for (let i = 0; i < row; i++) pos += (outLines[i]?.length ?? 0) + 1;
  const line = outLines[row] ?? "";
  let pipes = 0;
  let at = 0;
  for (let i = 0; i < line.length; i++) {
    if (line[i] === "|") {
      if (pipes === col) {
        at = i + 2;
        break;
      }
      pipes++;
    }
  }
  view.dispatch({
    changes: { from: table.from, to: table.to, insert },
    selection: { anchor: Math.min(pos + at, table.from + insert.length) },
  });
  return true;
}

export const tableKeymap: KeyBinding[] = [
  { key: "Tab", run: (v) => move(v, 1) },
  { key: "Shift-Tab", run: (v) => move(v, -1) },
];
