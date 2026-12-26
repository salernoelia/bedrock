import { expect, it } from "vitest";
import { filesFromDataTransfer, minimalChange } from "./setup";

const apply = (text: string, c: ReturnType<typeof minimalChange>) =>
  c ? text.slice(0, c.from) + c.insert + text.slice(c.to) : text;

it("changes only what differs", () => {
  expect(minimalChange("same", "same")).toBeNull();
  expect(minimalChange("a b c", "a x c")).toEqual({ from: 2, to: 3, insert: "x" });
  expect(minimalChange("aa", "aaa")).toEqual({ from: 2, to: 2, insert: "a" });
  expect(minimalChange("", "new")).toEqual({ from: 0, to: 0, insert: "new" });
});

it("always arrives at the new text", () => {
  const words = ["", "a", "ab", "ba", "aab", "abab", "bbaa", "line\nline", "line\n\nline"];
  for (const from of words) for (const to of words) expect(apply(from, minimalChange(from, to))).toBe(to);
});

it("extracts files from clipboard dataTransfer files or items", () => {
  const f1 = new File(["a"], "a.png", { type: "image/png" });
  const f2 = new File(["b"], "b.jpg", { type: "image/jpeg" });
  expect(filesFromDataTransfer(null)).toEqual([]);
  expect(filesFromDataTransfer({ files: [f1, f2], items: [] } as unknown as DataTransfer)).toEqual([f1, f2]);
  expect(
    filesFromDataTransfer({
      files: [],
      items: [
        { kind: "string", getAsFile: () => null },
        { kind: "file", getAsFile: () => f1 },
        { kind: "file", getAsFile: () => f2 },
      ],
    } as unknown as DataTransfer),
  ).toEqual([f1, f2]);
});
