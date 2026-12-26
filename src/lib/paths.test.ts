import { expect, it } from "vitest";
import { basename, isLoose, join, kindFromName, parent, stem, within } from "./paths";

it("splits and joins paths", () => {
  expect(basename("a/b/c.md")).toBe("c.md");
  expect(basename("C:\\notes\\c.md")).toBe("c.md");
  expect(stem("a/v1.2 plan.MD")).toBe("v1.2 plan");
  expect(stem("a/photo.png")).toBe("photo.png");
  expect([parent("a/b/c.md"), parent("c.md")]).toEqual(["a/b", ""]);
  expect([join("a", "b.md"), join("", "b.md")]).toEqual(["a/b.md", "b.md"]);
});

it("contains whole folders, not names that start alike", () => {
  expect(within("work/a.md", "work")).toBe(true);
  expect(within("work", "work")).toBe(true);
  expect(within("workshop/a.md", "work")).toBe(false);
});

it("tells files from outside the directory", () => {
  expect(["/tmp/a.md", "C:\\a.md", "D:/a.md"].every(isLoose)).toBe(true);
  expect(["a.md", "folder/a.md"].some(isLoose)).toBe(false);
});

it("knows a file by its name", () => {
  const kinds = ["a.md", "a.excalidraw", "a.excalidraw.md", "a.JPG", "a.pdf"].map(kindFromName);
  expect(kinds).toEqual(["note", "drawing", "drawing", "image", "other"]);
});
