// Contact names for `@` mentions: plain `@Full Name` text in the note, recognized by matching the
// longest known name. Loaded once, refreshed when contacts change; editors redraw on each refresh.

import { commands, events } from "../lib/bindings";

let names: string[] = [];
let started = false;

async function load(): Promise<void> {
  const list = await commands.contacts(null, null).catch(() => []);
  names = [...new Set(list.map((c) => c.full_name.trim()).filter(Boolean))].sort((a, b) => b.length - a.length);
  window.dispatchEvent(new CustomEvent("bedrock:redraw"));
}

/** Known names, longest first. Starts loading on first use. */
export function people(): string[] {
  if (!started) {
    started = true;
    void load();
    void events.calChanged.listen(() => void load());
  }
  return names;
}

/** The contact name `text` starts with, if any: case-insensitive, ending at a word boundary. */
export function mentionAt(text: string): string | null {
  const lower = text.toLowerCase();
  for (const n of people()) {
    if (!lower.startsWith(n.toLowerCase())) continue;
    const next = text.charAt(n.length);
    if (!next || !/[\p{L}\p{N}_]/u.test(next)) return text.slice(0, n.length);
  }
  return null;
}
