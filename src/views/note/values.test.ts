import { describe, expect, it } from "vitest";
import { asList, display, isEmpty, kindOfValue, targetOf, withItem } from "./values";

describe("kindOfValue", () => {
  it("infers the type from the value", () => {
    const kind = (v: Parameters<typeof kindOfValue>[1]) => kindOfValue("x", v, []);
    expect(kind(true)).toBe("checkbox");
    expect(kind(2)).toBe("number");
    expect(kind("2026-12-24")).toBe("date");
    expect(kind("2026-12-24T10:00")).toBe("datetime");
    expect(kind(["a"])).toBe("list");
    expect([kind("due 2026-12-24"), kind(null)]).toEqual(["text", "text"]);
  });
  it("keeps list properties lists, whatever the file says", () => {
    expect(kindOfValue("tags", "a", [])).toBe("list");
    expect(kindOfValue("mine", null, ["mine"])).toBe("list");
  });
});

it("reads lists written either way", () => {
  expect(asList(["a", 1])).toEqual(["a", "1"]);
  expect(asList("a, b")).toEqual(["a", "b"]);
  expect([asList(null), asList("")]).toEqual([[], []]);
  expect([isEmpty([]), isEmpty(""), isEmpty(false), isEmpty(0)]).toEqual([true, true, false, false]);
});

it("knows where a value leads", () => {
  expect(targetOf("tags", "a/b")).toEqual({ kind: "tag", to: "a/b" });
  expect(targetOf("responsible", "Ada")).toEqual({ kind: "person", to: "Ada" });
  expect(targetOf("related", "[[Alpha|see]]")).toEqual({ kind: "note", to: "Alpha" });
  expect(targetOf("x", "https://a.ch")).toEqual({ kind: "web", to: "https://a.ch" });
  expect(targetOf("urls", "example.com/a")).toEqual({ kind: "web", to: "https://example.com/a" });
  expect(targetOf("status", "example.com")).toBeNull();
  expect(display("[[Alpha|see]]")).toBe("Alpha");
});

it("adds typed items once, tags without their #", () => {
  expect(withItem("tags", ["a"], " #b ")).toEqual(["a", "b"]);
  expect(withItem("aliases", [], "#1 fan")).toEqual(["#1 fan"]);
  expect([withItem("tags", ["a"], "#a"), withItem("tags", [], "  "), withItem("tags", [], "#")]).toEqual([
    null,
    null,
    null,
  ]);
});
