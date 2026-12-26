import { Text } from "@codemirror/state";
import { expect, it } from "vitest";
import type { Heading } from "../lib/bindings";
import { fragmentLine } from "./fragment";

const doc = Text.of(["# One", "text ^abc", "## Two words", "more ^abcd "]);
const headings = [
  { level: 1, text: "One", line: 1 },
  { level: 2, text: "Two words", line: 3 },
] as Heading[];
const at = (fragment: string) => fragmentLine(doc, headings, fragment);

it("finds headings in any case, by the last part of a path", () => {
  expect([at("One"), at("two words"), at("One#Two words")]).toEqual([1, 3, 3]);
  expect(at("Three")).toBeUndefined();
});

it("finds blocks by their whole id", () => {
  expect([at("^abc"), at("^abcd"), at("^ab")]).toEqual([2, 4, undefined]);
});
