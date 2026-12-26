// Editor look, built only from design tokens.

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import { markTags } from "./syntax";

export const editorTheme = EditorView.theme({
  "&": { color: "var(--text)", backgroundColor: "transparent", fontSize: "var(--size-editor)", height: "auto" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--font-editor)", lineHeight: "var(--line-editor)", overflow: "visible" },
  ".cm-content": {
    maxWidth: "var(--editor-width)",
    margin: "0 auto",
    padding: "var(--space-4) 0 40vh",
    caretColor: "var(--accent)",
  },
  ".cm-line": { padding: "0 var(--space-1)" },
  ".cm-cursor": { borderLeftColor: "var(--accent)", borderLeftWidth: "2px" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
    backgroundColor: "var(--accent-soft) !important",
  },
  // The selection is drawn on a layer behind the text by default, where line backgrounds (code
  // blocks, callouts) hide it. Above them, the translucent colour still lets the text through.
  ".cm-selectionLayer": { zIndex: "1 !important", pointerEvents: "none" },
  ".cm-activeLine": { backgroundColor: "transparent" },
  ".cm-gutters": { display: "none" },
  ".cm-h": { fontWeight: "var(--weight-strong)", lineHeight: "1.3" },
  ".cm-h1": { fontSize: "var(--size-h1)", paddingTop: "var(--space-4) !important" },
  ".cm-h2": { fontSize: "var(--size-h2)", paddingTop: "var(--space-3) !important" },
  ".cm-h3": { fontSize: "var(--size-h3)", paddingTop: "var(--space-2) !important" },
  ".cm-h4": { fontSize: "var(--size-h4)" },
  ".cm-link, .cm-wikilink, .cm-url": { color: "var(--accent-text)", cursor: "pointer", textDecoration: "none" },
  ".cm-unresolved": { opacity: "0.65" },
  ".cm-link-date": {
    color: "var(--text-faint)",
    fontSize: "0.8em",
    marginLeft: "var(--space-2)",
    fontVariantNumeric: "tabular-nums",
  },
  // Same pill as the tag values in the properties panel.
  ".cm-mention": {
    color: "var(--accent-text)",
    fontWeight: "var(--weight-strong)",
    cursor: "pointer",
  },
  ".cm-tag": {
    color: "var(--accent-text)",
    backgroundColor: "var(--accent-soft)",
    borderRadius: "var(--radius-pill)",
    padding: "1px var(--space-2)",
    fontSize: "0.875em",
    cursor: "pointer",
  },
  ".cm-highlight": { backgroundColor: "var(--bg-highlight)" },
  ".cm-inline-code": {
    fontFamily: "var(--font-mono)",
    fontSize: "0.88em",
    backgroundColor: "var(--bg-code)",
    borderRadius: "var(--radius-small)",
    padding: "1px 4px",
  },
  ".cm-comment": { color: "var(--text-faint)" },
  ".cm-footnote": { color: "var(--text-muted)", fontSize: "0.85em", verticalAlign: "super" },
  ".cm-bullet": { color: "var(--text-muted)", display: "inline-block", width: "0.9em" },
  ".cm-task": {
    margin: "0 var(--space-1) 0 0",
    verticalAlign: "middle",
    accentColor: "var(--accent)",
    width: "1em",
    height: "1em",
    cursor: "pointer",
  },
  ".cm-task-done": { color: "var(--text-muted)", textDecoration: "line-through" },
  ".cm-rule": {
    display: "inline-block",
    width: "100%",
    borderTop: "var(--border) solid var(--border-color)",
    verticalAlign: "middle",
  },
  ".cm-image-wrap": {
    position: "relative",
    display: "inline-block",
    maxWidth: "100%",
    margin: "var(--space-1) 0",
    verticalAlign: "middle",
  },
  ".cm-image": {
    maxWidth: "100%",
    display: "block",
    borderRadius: "var(--radius-control)",
    cursor: "zoom-in",
  },
  ".cm-image-fullscreen": {
    position: "absolute",
    top: "var(--space-2)",
    right: "var(--space-2)",
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    width: "var(--icon-button)",
    height: "var(--icon-button)",
    padding: "0",
    border: "none",
    borderRadius: "var(--radius-control)",
    background: "var(--viewer-bg)",
    color: "var(--viewer-fg)",
    cursor: "pointer",
    opacity: "0",
    transition: "opacity var(--motion-sheet)",
  },
  ".cm-image-wrap:hover .cm-image-fullscreen, .cm-image-fullscreen:focus-visible, [data-touch] & .cm-image-fullscreen":
    {
      opacity: "0.85",
    },
  ".cm-image-fullscreen:hover": { opacity: "1" },
  ".cm-quote": {
    borderLeft: "2px solid var(--border-color)",
    paddingLeft: "var(--space-3) !important",
    color: "var(--text-muted)",
  },
  ".cm-callout": {
    backgroundColor: "var(--bg-code)",
    borderLeft: "2px solid var(--accent)",
    paddingLeft: "var(--space-3) !important",
  },
  ".cm-callout-title": { fontWeight: "var(--weight-strong)" },
  ".cm-codeblock": {
    fontFamily: "var(--font-mono)",
    fontSize: "0.88em",
    backgroundColor: "var(--bg-code)",
    padding: "0 var(--space-3) !important",
  },
  ".cm-codeblock-first": {
    borderTopLeftRadius: "var(--radius-control)",
    borderTopRightRadius: "var(--radius-control)",
    // The language and copy line sits off the top edge, balancing the closing line's space below.
    // `!important` because .cm-codeblock's padding is, to beat the base .cm-line padding.
    paddingTop: "var(--space-2) !important",
  },
  ".cm-codeblock-last": {
    borderBottomLeftRadius: "var(--radius-control)",
    borderBottomRightRadius: "var(--radius-control)",
  },
  ".cm-code-header": {
    display: "inline-flex",
    width: "100%",
    alignItems: "center",
    justifyContent: "space-between",
    color: "var(--text-faint)",
    fontSize: "var(--size-small)",
  },
  ".cm-code-copy": {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    width: "22px",
    height: "22px",
    border: "none",
    background: "transparent",
    color: "var(--text-faint)",
    padding: "0",
    borderRadius: "var(--radius-control)",
    cursor: "pointer",
  },
  ".cm-code-copy:hover": { backgroundColor: "var(--bg-hover)", color: "var(--text)" },
  ".cm-table-wrap": {
    position: "relative",
    overflowX: "auto",
    padding: "var(--space-2) var(--space-6) var(--space-6) var(--space-1)",
    width: "fit-content",
    maxWidth: "100%",
  },
  ".cm-table td, .cm-table th": { minWidth: "48px", outline: "none" },
  ".cm-table td:focus, .cm-table th:focus": { boxShadow: "inset 0 0 0 2px var(--accent)" },
  ".cm-table-add": {
    position: "absolute",
    border: "var(--border) solid var(--border-color)",
    background: "var(--bg)",
    color: "var(--text-muted)",
    borderRadius: "var(--radius-control)",
    cursor: "pointer",
    // Out of reach while unseen: touch screens have no hover to show them before a tap lands.
    visibility: "hidden",
    lineHeight: "1",
    padding: "0",
  },
  ".cm-table-wrap:hover .cm-table-add, .cm-table-wrap:focus-within .cm-table-add": { visibility: "visible" },
  ".cm-table-add:hover": { color: "var(--text)", backgroundColor: "var(--bg-hover)" },
  ".cm-table-add-row": { left: "var(--space-1)", right: "var(--space-6)", bottom: "var(--space-1)", height: "18px" },
  ".cm-table-add-col": { top: "var(--space-2)", bottom: "var(--space-6)", right: "var(--space-1)", width: "18px" },
  ".cm-table": { borderCollapse: "collapse", fontSize: "0.95em" },
  ".cm-table th, .cm-table td": {
    border: "var(--border) solid var(--border-color)",
    padding: "var(--space-1) var(--space-2)",
  },
  ".cm-table th": { fontWeight: "var(--weight-strong)", backgroundColor: "var(--bg-code)" },
  ".cm-table code": { fontFamily: "var(--font-mono)", fontSize: "0.88em" },
  ".cm-math-block": { textAlign: "center", padding: "var(--space-2) 0", overflowX: "auto" },
  ".cm-math-error, .cm-error": {
    color: "var(--danger)",
    fontFamily: "var(--font-mono)",
    fontSize: "var(--size-small)",
  },
  ".cm-mermaid": { display: "flex", justifyContent: "center", padding: "var(--space-2) 0" },
  ".cm-drawing": { cursor: "pointer", padding: "var(--space-2) 0", color: "var(--text-muted)" },
  // Short enough to read past: the whole drawing scales into this height, never cropped.
  ".cm-drawing svg": {
    display: "block",
    maxWidth: "100%",
    maxHeight: "var(--drawing-preview)",
    width: "auto",
    height: "auto",
  },
  ".cm-panels": { backgroundColor: "var(--bg)", color: "var(--text)", borderColor: "var(--border-color)" },
  ".cm-search": { fontSize: "var(--size-ui)", padding: "var(--space-2)" },
  ".cm-search input, .cm-search button": {
    fontSize: "var(--size-ui)",
    borderRadius: "var(--radius-control)",
    border: "var(--border) solid var(--border-color)",
    backgroundColor: "var(--bg)",
    color: "var(--text)",
    backgroundImage: "none",
  },
  // On phones the panel keeps to finding and stepping; the rest needs a keyboard anyway.
  "[data-phone] & .cm-search": { display: "flex", alignItems: "center", gap: "var(--space-1)", paddingRight: "40px" },
  "[data-phone] & .cm-search input[name=search]": { flex: "1", minWidth: "0", height: "var(--control)" },
  "[data-phone] & .cm-search [name=next], [data-phone] & .cm-search [name=prev]": { height: "var(--control)" },
  "[data-phone] & .cm-search [name=select], [data-phone] & .cm-search label, [data-phone] & .cm-search br, [data-phone] & .cm-search [name^=replace]":
    { display: "none" },
  ".cm-searchMatch": { backgroundColor: "var(--bg-highlight)" },
  ".cm-tooltip": {
    backgroundColor: "var(--bg-raised)",
    border: "var(--border) solid var(--border-color)",
    borderRadius: "var(--radius-surface)",
    boxShadow: "var(--shadow)",
  },
  // Doubled class names outrank CodeMirror's own look: monospace, square rows.
  ".cm-tooltip.cm-tooltip-autocomplete > ul": {
    fontFamily: "var(--font-ui)",
    fontSize: "var(--size-ui)",
    maxHeight: "16em",
    padding: "var(--space-1)",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li": {
    padding: "var(--space-1) var(--space-2)",
    borderRadius: "var(--radius-control)",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": {
    backgroundColor: "var(--bg-active)",
    color: "var(--text)",
  },
  ".cm-completionDetail": { color: "var(--text-faint)", fontStyle: "normal", marginLeft: "var(--space-2)" },
  ".cm-foldPlaceholder": { backgroundColor: "var(--bg-secondary)", border: "none", color: "var(--text-muted)" },
});

const highlight = HighlightStyle.define([
  { tag: t.strong, fontWeight: "var(--weight-strong)" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strikethrough, textDecoration: "line-through" },
  { tag: [t.processingInstruction, t.meta], color: "var(--text-faint)" },
  { tag: t.heading, fontWeight: "var(--weight-strong)" },
  { tag: t.monospace, fontFamily: "var(--font-mono)" },
  { tag: [t.url, t.link], color: "var(--accent-text)" },
  { tag: markTags.comment, color: "var(--text-faint)" },
  { tag: t.quote, color: "var(--text-muted)" },
  { tag: [t.keyword, t.operatorKeyword, t.modifier], color: "var(--accent-text)" },
  { tag: [t.string, t.special(t.string), t.regexp], color: "var(--text-muted)", fontStyle: "italic" },
  { tag: [t.number, t.bool, t.atom], color: "var(--accent-text)" },
  { tag: [t.comment, t.lineComment, t.blockComment], color: "var(--text-faint)", fontStyle: "italic" },
  {
    tag: [t.definition(t.variableName), t.function(t.variableName), t.typeName, t.className],
    fontWeight: "var(--weight-strong)",
  },
]);

export const editorHighlight = syntaxHighlighting(highlight);
