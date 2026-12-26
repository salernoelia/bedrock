import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  hideKeyboard,
  keepFocus,
  keyboard,
  keyboardRaised,
  mayFocus,
  raiseKeyboard,
  trackKeyboard,
} from "./keyboard.svelte";

const root = document.documentElement;
beforeEach(() => {
  vi.useFakeTimers();
  root.setAttribute("data-touch", "");
});
afterEach(() => {
  vi.runAllTimers();
  vi.useRealTimers();
  root.removeAttribute("data-touch");
});

it("holds the keyboard up for a field that is on its way, but not forever", () => {
  expect(mayFocus()).toBe(false);
  raiseKeyboard(500);
  expect([keyboardRaised(), mayFocus()]).toEqual([true, true]);
  vi.advanceTimersByTime(500);
  expect(keyboardRaised()).toBe(false);
});

it("lets the field that arrives keep the focus", () => {
  const field = document.body.appendChild(document.createElement("input"));
  raiseKeyboard(500);
  field.focus();
  vi.advanceTimersByTime(1000);
  expect(document.activeElement).toBe(field);
  hideKeyboard();
  expect(document.activeElement).toBe(document.body);
});

it("does nothing with a real keyboard", () => {
  root.removeAttribute("data-touch");
  raiseKeyboard();
  expect(keyboardRaised()).toBe(false);
  expect(mayFocus()).toBe(true);
});

it("keeps the focus by cancelling mousedown, never pointerdown", () => {
  const bar = document.createElement("div");
  const { destroy } = keepFocus(bar);
  const press = (type: string) => bar.dispatchEvent(new Event(type, { cancelable: true }));
  expect([press("mousedown"), press("pointerdown")]).toEqual([false, true]);
  destroy();
  expect(press("mousedown")).toBe(true);
});

it("follows the height the native side reports and what is being typed into", async () => {
  document.body.innerHTML =
    '<div class="cm-content" tabindex="0"><div class="cm-table-wrap"><p tabindex="0"></p></div></div><input id="name">';
  const stop = trackKeyboard();
  window.dispatchEvent(new CustomEvent("bedrock:keyboard", { detail: 291 }));
  expect(keyboard.height).toBe(291);
  const focus = async (selector: string) => {
    document.querySelector<HTMLElement>(selector)!.focus();
    await Promise.resolve();
    return keyboard.typing;
  };
  expect([await focus(".cm-content"), await focus("p"), await focus("#name")]).toEqual(["text", "table", null]);
  window.dispatchEvent(new CustomEvent("bedrock:keyboard", { detail: 0 }));
  expect(keyboard.height).toBe(0);
  stop();
});
