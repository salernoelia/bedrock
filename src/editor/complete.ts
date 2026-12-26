// Autocomplete: `[[` files and aliases, `[[note#` headings, `#` tags, `@` contacts. Matching happens in Rust.

import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { commands } from "../lib/bindings";

async function linkCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const before = ctx.matchBefore(/!?\[\[[^\]\n]*$/);
  if (!before) return null;
  const open = before.text.indexOf("[[") + 2;
  const query = before.text.slice(open);
  const from = before.from + open;
  const hash = query.indexOf("#");
  if (hash >= 0) {
    const file = query.slice(0, hash);
    const path = file ? await commands.resolveLink(file, "").catch(() => null) : null;
    if (!path) return null;
    const headings = await commands.noteHeadings(path).catch(() => []);
    return {
      from: from + hash + 1,
      options: headings.map((h) => ({ label: h.text, type: "heading", detail: `H${h.level}` })),
      validFor: /^[^\]#|]*$/,
    };
  }
  const matches = await commands.switcherFiles(query).catch(() => []);
  const options: Completion[] = await Promise.all(
    matches.slice(0, 20).map(async (m) => {
      const text = await commands.linkText(m.file.path).catch(() => m.file.path.replace(/\.md$/, ""));
      const label = m.alias ?? m.file.path.replace(/\.md$/, "");
      return {
        label,
        detail: m.alias ? m.file.path : undefined,
        apply: (view, _c, f, t) => {
          const after = view.state.sliceDoc(t, t + 2);
          const insert = m.alias ? `${text}|${m.alias}` : text;
          view.dispatch({
            changes: { from: f, to: t, insert: after === "]]" ? insert : `${insert}]]` },
            selection: { anchor: f + insert.length + 2 },
          });
        },
      } satisfies Completion;
    }),
  );
  return { from, options, filter: false };
}

/** `#` lists the known tags at once and narrows them while typing. */
async function tagCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const before = ctx.matchBefore(/(^|[\s(])#[\p{L}\p{N}_\-/]*$/u);
  if (!before) return null;
  const from = before.from + before.text.indexOf("#") + 1;
  const query = ctx.state.sliceDoc(from, ctx.pos);
  const tags = await commands.switcherTags(query).catch(() => []);
  // The tag as typed leads, so Enter keeps it; alone it would only stand between Enter and a new line.
  const typed = (name: string) => name.toLowerCase() === query.toLowerCase();
  if (!tags.some((t) => !typed(t.name))) return null;
  const options = [...tags.filter((t) => typed(t.name)), ...tags.filter((t) => !typed(t.name))];
  return { from, options: options.map((t) => ({ label: t.name, detail: String(t.count) })), filter: false };
}

/** `@` mentions a contact; the query may hold spaces ("@Jasmin H") until nothing matches. */
async function personCompletions(ctx: CompletionContext): Promise<CompletionResult | null> {
  const before = ctx.matchBefore(/(^|[\s(])@[\p{L}\p{N}_.' -]{0,40}$/u);
  if (!before) return null;
  const at = before.text.indexOf("@");
  const query = before.text.slice(at + 1);
  const found = await commands.contacts(query.trim() || null, null).catch(() => []);
  if (!found.length) return null;
  return {
    from: before.from + at + 1,
    options: found.slice(0, 20).map((c) => ({
      label: c.full_name,
      detail: c.org ?? c.emails[0] ?? undefined,
      type: "person",
    })),
    filter: false,
  };
}

export const completionSources = [linkCompletions, tagCompletions, personCompletions];
