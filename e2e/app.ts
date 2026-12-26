// Shared steps for driving the app. The backend is the in-memory one in src/dev/mock.ts, fresh per page.

import { expect, type Locator, type Page } from "@playwright/test";

export const editor = (page: Page): Locator => page.locator(".pane:not(.hidden) .cm-content");
export const title = (page: Page): Locator => page.locator(".pane:not(.hidden)").getByLabel("File name");
export const toolbar = (page: Page): Locator => page.getByRole("toolbar", { name: "Formatting" });
export const suggestions = (page: Page): Locator => page.locator(".cm-tooltip-autocomplete");

/** A button of the phone's bottom bar. */
export const nav = (page: Page, name: string): Locator => page.locator("nav").getByRole("button", { name });

/** Opens the app and fails the test on any uncaught error along the way. */
export async function start(page: Page, query = ""): Promise<void> {
  page.on("pageerror", (e) => expect(e.stack ?? e.message, "uncaught error in the page").toBe(""));
  await page.goto(`/${query}`);
  await expect(page.getByText("Go to file").or(editor(page)).first()).toBeVisible();
}

/** Opens a note by typing its name into the quick switcher. */
export async function openNote(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: "Quick switcher" }).click();
  await page.getByPlaceholder("Find a file").fill(name);
  await page.getByRole("option", { name }).first().click();
  await expect(title(page)).toHaveValue(name);
}

/** Raises an on-screen keyboard of `height`, reported the way the iOS plugin does; 0 lowers it. */
export async function showKeyboard(page: Page, height = 300): Promise<void> {
  await page.evaluate((h) => {
    document.documentElement.style.setProperty("--keyboard-height", `${h}px`);
    window.dispatchEvent(new CustomEvent("bedrock:keyboard", { detail: h }));
  }, height);
}

/** The text of the open note, markdown included. */
export const noteText = (page: Page): Promise<string> =>
  editor(page).evaluate((el) => {
    const view = (el as unknown as { cmTile?: { view?: { state: { doc: object } } } }).cmTile?.view;
    return String(view?.state.doc ?? el.innerText);
  });

/** Puts the caret at the end of the open note. */
export async function caretAtEnd(page: Page): Promise<void> {
  await editor(page).focus();
  await page.keyboard.press("ControlOrMeta+End");
}

/** A long press, as a finger makes it. */
export async function longPress(target: Locator): Promise<void> {
  const box = await target.boundingBox();
  if (!box) throw new Error("not on screen");
  const touch = { identifier: 1, clientX: box.x + box.width / 2, clientY: box.y + box.height / 2 };
  await target.dispatchEvent("touchstart", { touches: [touch], changedTouches: [touch], targetTouches: [touch] });
  await target.page().waitForTimeout(550);
  await target.dispatchEvent("touchend", { touches: [], changedTouches: [touch], targetTouches: [] });
}

/** Drags a finger across the screen from one point to another. */
export async function swipe(page: Page, from: [number, number], to: [number, number]): Promise<void> {
  const target = page.locator(".mobile");
  const at = ([x, y]: [number, number]) => [{ identifier: 1, clientX: x, clientY: y }];
  await target.dispatchEvent("touchstart", { touches: at(from), changedTouches: at(from), targetTouches: at(from) });
  for (let i = 1; i <= 8; i++) {
    const t = at([from[0] + ((to[0] - from[0]) * i) / 8, from[1] + ((to[1] - from[1]) * i) / 8]);
    await target.dispatchEvent("touchmove", { touches: t, changedTouches: t, targetTouches: t });
  }
  await target.dispatchEvent("touchend", { touches: [], changedTouches: at(to), targetTouches: [] });
}
