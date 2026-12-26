import { expect, it } from "vitest";
import type { Listing_Serialize } from "../../lib/bindings";
import { dailyNotes } from "./notes";

const listing = (dailyFolder: string, ...paths: string[]) =>
  ({
    directory: { settings: { dailyFolder } },
    files: paths.map((path) => ({ path, kind: path.endsWith(".md") ? "note" : "image", mtime: 0 })),
  }) as unknown as Listing_Serialize;
const paths = (l: Listing_Serialize | null) => dailyNotes(l).map((n) => n.path);

it("lists the folder's notes, newest day first", () => {
  const l = listing("/Daily/", "Daily/2026-01-02.md", "Daily/old/2025-12-31.md", "Daily/2026-02-01.md");
  expect(paths(l)).toEqual(["Daily/2026-02-01.md", "Daily/2026-01-02.md", "Daily/old/2025-12-31.md"]);
});

it("leaves out other folders and files that are no notes", () => {
  expect(paths(listing("Daily", "Daily log/2026-01-02.md", "Daily/2026-01-02.png", "2026-01-02.md"))).toEqual([]);
});

it("counts any name directly in the folder, but needs a date at the root", () => {
  expect(paths(listing("Daily", "Daily/Monday.md", "Daily/sub/Monday.md"))).toEqual(["Daily/Monday.md"]);
  expect(paths(listing("", "Ideas.md", "2026-01-02.md"))).toEqual(["2026-01-02.md"]);
  expect(paths(null)).toEqual([]);
});
