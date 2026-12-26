import { describe, expect, it } from "vitest";
import { parseTable, printTable } from "./tableEditor";

describe("table editor model", () => {
  it("round-trips a table as aligned markdown", () => {
    const t = parseTable("| a | b |\n| :-: | --: |\n| 1 | 2 |");
    expect(t).toEqual({
      rows: [
        ["a", "b"],
        ["1", "2"],
      ],
      align: ["center", "right"],
    });
    expect(printTable(t)).toBe("| a   | b   |\n| :-: | --: |\n| 1   | 2   |");
  });

  it("pads ragged rows and escapes pipes in cells", () => {
    const t = parseTable("| a | b |\n|---|---|\n| only |");
    expect(t.rows[1]).toEqual(["only", ""]);
    t.rows[1]![1] = "x|y";
    expect(printTable(t)).toContain("x\\|y");
    expect(parseTable(printTable(t)).rows[1]).toEqual(["only", "x\\|y"]);
  });
});
