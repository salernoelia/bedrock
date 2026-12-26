import { describe, expect, it } from "vitest";
import { realign } from "./table";

describe("table realign", () => {
  it("pads columns and keeps alignment markers", () => {
    expect(realign("|a|bbbb|\n|:-|-:|\n|ccc|d|")).toBe("| a   | bbbb |\n| :-- | ---: |\n| ccc | d    |");
  });
});
