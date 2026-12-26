// Lezer extensions for Obsidian syntax. Presentation only: `core::extract` defines the semantics,
// and the agreement test (syntax.test.ts) keeps them in line on `fixtures/md`.

import { tags as t, Tag } from "@lezer/highlight";
import type { InlineContext, MarkdownConfig, BlockContext, Line } from "@lezer/markdown";

export const markTags = {
  highlight: Tag.define(),
  wikilink: Tag.define(t.link),
  tag: Tag.define(),
  comment: Tag.define(t.comment),
  math: Tag.define(),
};

const BANG = 33,
  HASH = 35,
  DOLLAR = 36,
  PERCENT = 37,
  EQUALS = 61,
  BRACKET = 91;

const isSpace = (c: number): boolean => c === 32 || c === 9 || c === 10 || c === 13 || c === -1;

/** Obsidian tag characters: letters, digits, `_`, `-`, `/`, and other non-ASCII symbols. */
export function isTagChar(ch: string): boolean {
  return /[\p{L}\p{N}_\-/]/u.test(ch) || (ch.charCodeAt(0) > 127 && !/[\s\p{P}]/u.test(ch));
}

function closing(cx: InlineContext, from: number, marker: string): number {
  const text = cx.slice(from, cx.end);
  const i = text.indexOf(marker);
  if (i < 0) return -1;
  return from + i;
}

const wikiLinks: MarkdownConfig = {
  defineNodes: [
    { name: "WikiLink", style: markTags.wikilink },
    { name: "Embed", style: markTags.wikilink },
    { name: "WikiMark", style: t.processingInstruction },
  ],
  parseInline: [
    {
      name: "WikiLink",
      // Before the link parser, which would otherwise claim `[` as a link start.
      before: "Link",
      parse(cx, next, pos) {
        const embed = next === BANG && cx.char(pos + 1) === BRACKET && cx.char(pos + 2) === BRACKET;
        if (!embed && !(next === BRACKET && cx.char(pos + 1) === BRACKET)) return -1;
        const open = pos + (embed ? 3 : 2);
        const close = closing(cx, open, "]]");
        if (close < 0 || cx.slice(open, close).includes("\n") || close === open) return -1;
        return cx.addElement(
          cx.elt(embed ? "Embed" : "WikiLink", pos, close + 2, [
            cx.elt("WikiMark", pos, open),
            cx.elt("WikiMark", close, close + 2),
          ]),
        );
      },
    },
  ],
};

const highlight: MarkdownConfig = {
  defineNodes: [
    { name: "Highlight", style: markTags.highlight },
    { name: "HighlightMark", style: t.processingInstruction },
  ],
  parseInline: [
    {
      name: "Highlight",
      parse(cx, next, pos) {
        if (next !== EQUALS || cx.char(pos + 1) !== EQUALS || isSpace(cx.char(pos + 2))) return -1;
        const close = closing(cx, pos + 2, "==");
        if (close < 0 || isSpace(cx.char(close - 1))) return -1;
        return cx.addElement(
          cx.elt("Highlight", pos, close + 2, [
            cx.elt("HighlightMark", pos, pos + 2),
            cx.elt("HighlightMark", close, close + 2),
          ]),
        );
      },
    },
  ],
};

const hashTags: MarkdownConfig = {
  defineNodes: [{ name: "Tag", style: markTags.tag }],
  parseInline: [
    {
      name: "Tag",
      parse(cx, next, pos) {
        if (next !== HASH) return -1;
        const before = pos > cx.offset ? cx.slice(pos - 1, pos) : " ";
        if (!/[\s([,;]/.test(before) && pos !== cx.offset) return -1;
        let end = pos + 1;
        while (end < cx.end && isTagChar(cx.slice(end, end + 1))) end++;
        let tag = cx.slice(pos + 1, end);
        while (tag.endsWith("/")) {
          tag = tag.slice(0, -1);
          end--;
        }
        if (!tag || /^\d+$/.test(tag) || tag.startsWith("/")) return -1;
        return cx.addElement(cx.elt("Tag", pos, end));
      },
    },
  ],
};

const comments: MarkdownConfig = {
  defineNodes: [{ name: "Comment", style: markTags.comment }],
  parseInline: [
    {
      name: "Comment",
      parse(cx, next, pos) {
        if (next !== PERCENT || cx.char(pos + 1) !== PERCENT) return -1;
        const close = closing(cx, pos + 2, "%%");
        return cx.addElement(cx.elt("Comment", pos, close < 0 ? cx.end : close + 2));
      },
    },
  ],
};

const math: MarkdownConfig = {
  defineNodes: [
    { name: "InlineMath", style: markTags.math },
    { name: "BlockMath", style: markTags.math, block: true },
    { name: "MathMark", style: t.processingInstruction },
  ],
  parseInline: [
    {
      name: "InlineMath",
      before: "Escape",
      parse(cx, next, pos) {
        if (next !== DOLLAR || cx.char(pos + 1) === DOLLAR || isSpace(cx.char(pos + 1))) return -1;
        const close = closing(cx, pos + 1, "$");
        if (close < 0 || isSpace(cx.char(close - 1)) || /\d/.test(cx.slice(close + 1, close + 2))) return -1;
        return cx.addElement(
          cx.elt("InlineMath", pos, close + 1, [
            cx.elt("MathMark", pos, pos + 1),
            cx.elt("MathMark", close, close + 1),
          ]),
        );
      },
    },
  ],
  parseBlock: [
    {
      name: "BlockMath",
      before: "FencedCode",
      parse(cx: BlockContext, line: Line) {
        if (!line.text.slice(line.pos).startsWith("$$")) return false;
        const start = cx.lineStart + line.pos;
        const rest = line.text.slice(line.pos + 2);
        let end = cx.lineStart + line.text.length;
        if (rest.trimEnd().endsWith("$$") && rest.trim().length >= 2) {
          cx.nextLine();
          cx.addElement(cx.elt("BlockMath", start, end));
          return true;
        }
        while (cx.nextLine()) {
          end = cx.lineStart + line.text.length;
          if (line.text.trimEnd().endsWith("$$")) {
            cx.nextLine();
            break;
          }
        }
        cx.addElement(cx.elt("BlockMath", start, end));
        return true;
      },
    },
  ],
};

export const obsidianSyntax: MarkdownConfig[] = [wikiLinks, highlight, hashTags, comments, math];
