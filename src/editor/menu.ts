// The editor's context menu: link actions, clipboard, formatting.

import type { EditorView } from "@codemirror/view";
import { app, openImageViewer, openLink, openSwitcherForTag } from "../lib/app.svelte";
import { separator, showMenu, type MenuItem } from "../lib/menu.svelte";
import { decodeTarget } from "../lib/url";
import { run } from "../commands";
import { linkAt } from "./actions";

export function editorMenu(e: MouseEvent, view: EditorView, path: string): void {
  const pos = view.posAtCoords({ x: e.clientX, y: e.clientY }) ?? view.state.selection.main.head;
  const sel = view.state.selection.main;
  if (sel.empty || pos < sel.from || pos > sel.to) view.dispatch({ selection: { anchor: pos } });
  const found = linkAt(view.state, pos);
  const hasSelection = !view.state.selection.main.empty;
  const imageEl = (e.target as HTMLElement).closest<HTMLElement>("[data-image-src]");
  const items: MenuItem[] = [];
  if (imageEl?.dataset.imageSrc) {
    const src = imageEl.dataset.imageSrc;
    const alt = imageEl.dataset.imageAlt ?? "";
    items.push({ label: "View image fullscreen", run: () => openImageViewer(src, alt) }, separator);
  }
  if (found?.link !== undefined) {
    const target = decodeTarget(found.link);
    items.push(
      { label: "Open link", run: () => openLink(target, path, "current") },
      { label: "Open link in new tab", run: () => openLink(target, path, "tab") },
      ...(app.phone ? [] : [{ label: "Open link to the right", run: () => openLink(target, path, "right") }]),
      { label: "Copy link", run: () => navigator.clipboard.writeText(target) },
      separator,
    );
  } else if (found?.tag) {
    items.push({ label: `Show notes tagged #${found.tag}`, run: () => openSwitcherForTag(found.tag ?? "") }, separator);
  }
  const selected = () => view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to);
  items.push(
    {
      label: "Cut",
      disabled: !hasSelection,
      run: async () => {
        await navigator.clipboard.writeText(selected());
        view.dispatch(view.state.replaceSelection(""));
      },
    },
    { label: "Copy", disabled: !hasSelection, run: () => navigator.clipboard.writeText(selected()) },
    {
      label: "Paste",
      run: async () => view.dispatch(view.state.replaceSelection(await navigator.clipboard.readText())),
    },
    { label: "Paste image", run: () => run("paste-image") },
    { label: "Insert image", run: () => run("insert-image") },
    { label: "Select all", run: () => view.dispatch({ selection: { anchor: 0, head: view.state.doc.length } }) },
    separator,
    { label: "Bold", run: () => run("bold") },
    { label: "Italic", run: () => run("italic") },
    { label: "Insert link", run: () => run("insert-link") },
    { label: "Toggle checkbox", run: () => run("toggle-checkbox") },
    separator,
    { label: "Add property", run: () => run("add-property") },
    { label: "Toggle source mode", run: () => run("toggle-source") },
  );
  showMenu(e, items);
  view.focus();
}
