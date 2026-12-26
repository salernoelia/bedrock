// The editor grammar must agree with `core::extract` on `fixtures/md` (both are checked against the same JSON).
import { describe, expect, it } from "vitest";
import { readFileSync, readdirSync } from "node:fs";
import { markdownLanguage } from "@codemirror/lang-markdown";
import type { MarkdownParser } from "@lezer/markdown";
import { obsidianSyntax } from "./syntax";

const parser = (markdownLanguage.parser as MarkdownParser).configure(obsidianSyntax);
const dir = "fixtures/md";

describe("grammar agrees with core::extract", () => {
  for (const file of readdirSync(dir).filter((f) => f.endsWith(".md"))) {
    it(file, () => {
      const text = readFileSync(`${dir}/${file}`, "utf8");
      const expected = JSON.parse(readFileSync(`${dir}/${file.replace(/\.md$/, ".json")}`, "utf8"));
      const tags: string[] = [];
      const links: string[] = [];
      parser.parse(text).iterate({
        enter: (n) => {
          if (n.name === "Tag") tags.push(text.slice(n.from + 1, n.to));
          if (n.name === "WikiLink" || n.name === "Embed") {
            const inner = text.slice(n.from + (n.name === "Embed" ? 3 : 2), n.to - 2);
            links.push((inner.split("|")[0] ?? "").split("#")[0]?.trim() ?? "");
          }
        },
      });
      expect(tags).toEqual(expected.tags);
      expect(links).toEqual(expected.wikilinks);
    });
  }
});
