import { expect, it } from "vitest";
import { isSwipe, settles, shownAt, sideAt } from "./swipe";

it("starts at an edge, or anywhere while a drawer is open", () => {
  expect([sideAt(5, 390, null), sideAt(200, 390, null), sideAt(385, 390, null)]).toEqual(["left", null, "right"]);
  expect(sideAt(200, 390, "right")).toBe("right");
});

it("waits until a direction shows, and leaves vertical movement to scrolling", () => {
  expect([isSwipe(3, 3), isSwipe(20, 5), isSwipe(5, 20)]).toEqual([null, true, false]);
});

it("follows the finger and stops at both ends", () => {
  expect(shownAt("left", false, 150, 300)).toBe(0.5);
  expect(shownAt("right", false, -150, 300)).toBe(0.5);
  expect(shownAt("left", true, -75, 300)).toBe(0.75);
  expect([shownAt("left", false, -50, 300), shownAt("left", true, 50, 300)]).toEqual([0, 1]);
});

it("rests at the nearer end unless flicked", () => {
  expect([settles("left", 0.6, 0), settles("left", 0.4, 0)]).toEqual([true, false]);
  expect([settles("left", 0.2, 1), settles("left", 0.9, -1)]).toEqual([true, false]);
  expect([settles("right", 0.2, -1), settles("right", 0.9, 1)]).toEqual([true, false]);
});
