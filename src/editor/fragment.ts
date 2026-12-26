// Finds the line a link's fragment points to: `#Heading`, `#Parent#Heading` or `#^block-id`.

import type { Text } from "@codemirror/state";
import type { Heading } from "../lib/bindings";

export function fragmentLine(doc: Text, headings: Heading[], fragment: string): number | undefined {
  if (fragment.startsWith("^")) {
    for (let i = 1; i <= doc.lines; i++) if (doc.line(i).text.trimEnd().endsWith(` ${fragment}`)) return i;
    return undefined;
  }
  const name = fragment.split("#").at(-1)?.trim().toLowerCase();
  return headings.find((h) => h.text.toLowerCase() === name)?.line;
}
