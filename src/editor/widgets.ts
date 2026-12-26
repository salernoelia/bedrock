// Widgets for live preview. Each `eq` keeps CodeMirror from rebuilding unchanged DOM.

import { WidgetType, type EditorView } from "@codemirror/view";
import { renderMath } from "./math";

// Lucide's copy and check glyphs (ISC), as the icon buttons elsewhere use; fixed markup, no input.
const ICON = (body: string) =>
  `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
const COPY_ICON = ICON(
  '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
);
const CHECK_ICON = ICON('<path d="M20 6 9 17l-5-5"/>');
const MAXIMIZE_ICON = ICON(
  '<polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" x2="14" y1="3" y2="10"/><line x1="3" x2="10" y1="21" y2="14"/>',
);

/** Clicking a rendered construct moves the cursor into it, which reveals its source. */
function editOnClick(el: HTMLElement, view: EditorView, offset = 0): void {
  el.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("[data-link],button,input,a")) return;
    e.preventDefault();
    const pos = view.posAtDOM(el) + offset;
    view.dispatch({ selection: { anchor: Math.min(pos, view.state.doc.length) } });
    view.focus();
  });
}

export class CheckboxWidget extends WidgetType {
  constructor(
    readonly checked: boolean,
    readonly pos: number,
  ) {
    super();
  }
  override eq(o: CheckboxWidget): boolean {
    return o.checked === this.checked && o.pos === this.pos;
  }
  toDOM(view: EditorView): HTMLElement {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.className = "cm-task";
    box.checked = this.checked;
    box.setAttribute("aria-label", "Task");
    box.addEventListener("mousedown", (e) => {
      e.preventDefault();
      view.dispatch({ changes: { from: this.pos + 1, to: this.pos + 2, insert: this.checked ? " " : "x" } });
    });
    return box;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

export class BulletWidget extends WidgetType {
  override eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const s = document.createElement("span");
    s.className = "cm-bullet";
    s.textContent = "•";
    return s;
  }
}

export class RuleWidget extends WidgetType {
  override eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const hr = document.createElement("span");
    hr.className = "cm-rule";
    return hr;
  }
}

export class ImageWidget extends WidgetType {
  constructor(
    readonly src: string,
    readonly width: number | null,
    readonly alt: string,
  ) {
    super();
  }
  override eq(o: ImageWidget): boolean {
    return o.src === this.src && o.width === this.width && o.alt === this.alt;
  }
  toDOM(): HTMLElement {
    const wrap = document.createElement("span");
    wrap.className = "cm-image-wrap";
    if (this.width) wrap.style.width = `${this.width}px`;

    const open = (e: MouseEvent) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      wrap.dispatchEvent(
        new CustomEvent("bedrock:view-image", {
          bubbles: true,
          detail: { src: this.src, alt: this.alt },
        }),
      );
    };

    const img = document.createElement("img");
    img.className = "cm-image";
    img.src = this.src;
    img.alt = this.alt;
    img.loading = "lazy";
    img.dataset.imageSrc = this.src;
    img.dataset.imageAlt = this.alt;
    img.addEventListener("click", open);

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cm-image-fullscreen";
    btn.title = "View fullscreen";
    btn.setAttribute("aria-label", "View fullscreen");
    btn.dataset.imageSrc = this.src;
    btn.dataset.imageAlt = this.alt;
    btn.innerHTML = MAXIMIZE_ICON;
    btn.addEventListener("click", open);

    wrap.append(img, btn);
    return wrap;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

export class CodeHeaderWidget extends WidgetType {
  constructor(
    readonly lang: string,
    readonly code: string,
  ) {
    super();
  }
  override eq(o: CodeHeaderWidget): boolean {
    return o.lang === this.lang && o.code === this.code;
  }
  toDOM(): HTMLElement {
    const wrap = document.createElement("span");
    wrap.className = "cm-code-header";
    const lang = document.createElement("span");
    lang.className = "cm-code-lang";
    lang.textContent = this.lang;
    const btn = document.createElement("button");
    btn.className = "cm-code-copy";
    btn.title = "Copy code";
    btn.setAttribute("aria-label", "Copy code");
    btn.innerHTML = COPY_ICON;
    btn.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      void navigator.clipboard.writeText(this.code).then(() => {
        btn.innerHTML = CHECK_ICON;
        btn.title = "Copied";
        setTimeout(() => {
          btn.innerHTML = COPY_ICON;
          btn.title = "Copy code";
        }, 1200);
      });
    });
    wrap.append(lang, btn);
    return wrap;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

export class MathWidget extends WidgetType {
  constructor(
    readonly tex: string,
    readonly display: boolean,
  ) {
    super();
  }
  override eq(o: MathWidget): boolean {
    return o.tex === this.tex && o.display === this.display;
  }
  toDOM(view: EditorView): HTMLElement {
    const el = document.createElement(this.display ? "div" : "span");
    el.className = this.display ? "cm-math-block" : "cm-math";
    editOnClick(el, view, this.display ? 2 : 1);
    el.textContent = this.tex;
    renderMath(this.tex, this.display)
      .then((node) => el.replaceChildren(node))
      .catch(() => el.classList.add("cm-math-error"));
    return el;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

let mermaidLoading: Promise<typeof import("mermaid").default> | null = null;
let mermaidId = 0;

export class MermaidWidget extends WidgetType {
  constructor(readonly code: string) {
    super();
  }
  override eq(o: MermaidWidget): boolean {
    return o.code === this.code;
  }
  toDOM(view: EditorView): HTMLElement {
    const el = document.createElement("div");
    el.className = "cm-mermaid";
    editOnClick(el, view, 3);
    mermaidLoading ??= import("mermaid").then((m) => {
      const dark = document.documentElement.dataset.theme === "dark";
      m.default.initialize({ startOnLoad: false, theme: dark ? "dark" : "neutral", securityLevel: "strict" });
      return m.default;
    });
    void mermaidLoading
      .then((m) => m.render(`mermaid-${++mermaidId}`, this.code))
      .then(({ svg }) => (el.innerHTML = svg))
      .catch((e: unknown) => {
        el.textContent = String(e instanceof Error ? e.message : e);
        el.classList.add("cm-error");
      });
    return el;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

/** Minimal inline markdown for table cells: escaped text with emphasis, code and links. */
export function inlineHtml(md: string): string {
  const esc = md.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  return esc
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*([^*]+)\*/g, "$1<em>$2</em>")
    .replace(/~~([^~]+)~~/g, "<s>$1</s>")
    .replace(/==([^=]+)==/g, "<mark>$1</mark>")
    .replace(/\[\[([^\]|]+)\|([^\]]+)\]\]/g, '<span class="cm-wikilink" data-link="$1">$2</span>')
    .replace(/\[\[([^\]]+)\]\]/g, '<span class="cm-wikilink" data-link="$1">$1</span>')
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, '<span class="cm-link" data-link="$2">$1</span>');
}

export function tableCells(line: string): string[] {
  let l = line.trim();
  if (l.startsWith("|")) l = l.slice(1);
  if (l.endsWith("|") && !l.endsWith("\\|")) l = l.slice(0, -1);
  return l.split(/(?<!\\)\|/).map((c) => c.trim());
}

export class DrawingWidget extends WidgetType {
  constructor(
    readonly path: string,
    readonly target: string,
  ) {
    super();
  }
  override eq(o: DrawingWidget): boolean {
    return o.path === this.path;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("div");
    el.className = "cm-drawing";
    el.dataset.link = this.target;
    // A preview stands in for the drawing; clicking it opens the drawing itself beside the note.
    el.dataset.open = "tab";
    el.title = "Open drawing in a new tab";
    el.textContent = this.target;
    void import("../views/drawing/preview").then(({ drawingPreview }) =>
      drawingPreview(this.path).then((svg) => {
        if (svg) el.replaceChildren(svg);
      }),
    );
    return el;
  }
}

const dateFmt = new Intl.DateTimeFormat(undefined, { year: "numeric", month: "2-digit", day: "2-digit" });

/** The linked file's creation date after a wikilink. */
export class LinkDateWidget extends WidgetType {
  constructor(readonly created: number) {
    super();
  }
  override eq(o: LinkDateWidget): boolean {
    return o.created === this.created;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = "cm-link-date";
    el.textContent = dateFmt.format(new Date(this.created));
    return el;
  }
}
