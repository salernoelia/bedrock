import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { installLongPress } from "./longpress";

let menus: Array<[number, number]>;
let uninstall: () => void;
let row: HTMLElement;

const touch = (type: string, x = 10, y = 20, target: Element = row): Event => {
  const e = new Event(type, { bubbles: true, cancelable: true });
  Object.assign(e, { touches: type === "touchend" ? [] : [{ clientX: x, clientY: y }] });
  target.dispatchEvent(e);
  return e;
};

beforeEach(() => {
  vi.useFakeTimers();
  document.body.innerHTML = "<div id=row></div><input>";
  row = document.getElementById("row")!;
  menus = [];
  document.addEventListener("contextmenu", (e) => menus.push([e.clientX, e.clientY]), { once: true });
  uninstall = installLongPress(() => menus.length > 0);
});
afterEach(() => (uninstall(), vi.useRealTimers()));

it("opens the menu under a resting finger and swallows the tap that ends it", () => {
  touch("touchstart");
  vi.advanceTimersByTime(500);
  expect(menus).toEqual([[10, 20]]);
  expect(touch("touchend").defaultPrevented).toBe(true);
});

it("leaves taps, scrolls and text selection alone", () => {
  touch("touchstart");
  vi.advanceTimersByTime(200);
  expect(touch("touchend").defaultPrevented).toBe(false);
  touch("touchstart");
  touch("touchmove", 10, 60);
  vi.advanceTimersByTime(500);
  touch("touchstart", 10, 20, document.querySelector("input")!);
  vi.advanceTimersByTime(500);
  expect(menus).toEqual([]);
});
