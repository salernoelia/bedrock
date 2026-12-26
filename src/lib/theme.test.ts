import { expect, it } from "vitest";
import { hexToHsl } from "./theme";

it("turns the accent into the parts the tokens are built from", () => {
  expect(hexToHsl("#ff0000")).toEqual([0, 100, 50]);
  expect(hexToHsl("00ff00")).toEqual([120, 100, 50]);
  expect(hexToHsl("#0000FF")).toEqual([240, 100, 50]);
  expect(hexToHsl("#f07b1f")).toEqual([26, 87, 53]);
  expect(hexToHsl("#808080")).toEqual([0, 0, 50]);
});

it("ignores what is not a color", () => {
  for (const bad of ["", "#fff", "orange", "#12345g"]) expect(hexToHsl(bad)).toBeNull();
});
