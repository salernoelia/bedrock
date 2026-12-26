import { expect, test } from "@playwright/test";
import { caretAtEnd, editor, nav, noteText, openNote, showKeyboard, start, title, toolbar } from "../app";

test.beforeEach(async ({ page }) => start(page));

test("the formatting bar never takes the focus, so the keyboard stays", async ({ page }) => {
  await openNote(page, "Beta");
  await caretAtEnd(page);
  await showKeyboard(page);
  await expect(toolbar(page)).toBeVisible();

  await page.keyboard.type("word");
  for (const name of ["Toggle bullet list", "Indent", "Outdent", "Undo", "Redo"]) {
    await toolbar(page).getByRole("button", { name, exact: true }).tap();
    await expect(editor(page), `after ${name}`).toBeFocused();
  }
  await toolbar(page).getByRole("button", { name: "Bold" }).tap();
  await page.keyboard.type("strong");
  await expect(editor(page)).toBeFocused();
  expect(await noteText(page)).toContain("**strong**");
});

test("the bar sits right on the keyboard and replaces the navigation", async ({ page }) => {
  await openNote(page, "Beta");
  await expect(page.getByRole("button", { name: "Command palette" })).toBeVisible();
  await caretAtEnd(page);
  await showKeyboard(page, 280);
  await expect(page.getByRole("button", { name: "Command palette" })).toBeHidden();
  await expect
    .poll(async () => {
      const box = await toolbar(page).boundingBox();
      return box && (page.viewportSize()?.height ?? 0) - 280 - Math.round(box.y + box.height);
    })
    .toBe(8);
});

test("the bar's last button hides the keyboard", async ({ page }) => {
  await openNote(page, "Beta");
  await caretAtEnd(page);
  await showKeyboard(page);
  await toolbar(page).getByRole("button", { name: "Hide keyboard" }).tap();
  await expect(editor(page)).not.toBeFocused();
  await expect(toolbar(page)).toBeHidden();
});

test("typing elsewhere shows no formatting bar", async ({ page }) => {
  await openNote(page, "Beta");
  await title(page).tap();
  await showKeyboard(page);
  await expect(toolbar(page)).toBeHidden();
});

test("a new note starts in its name, Enter moves on to the text", async ({ page }) => {
  await nav(page, "New note").tap();
  await expect(title(page)).toBeFocused();
  await page.keyboard.type("Shopping");
  await page.keyboard.press("Enter");
  await expect(title(page)).toHaveValue("Shopping");
  await expect(editor(page)).toBeFocused();
  await page.keyboard.type("milk");
  expect(await noteText(page)).toBe("milk");
});

test("a new note kept as Untitled also moves on to the text", async ({ page }) => {
  await nav(page, "New note").tap();
  await expect(title(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(editor(page)).toBeFocused();
});

test("search and the switcher are ready to type in; opening a note is not", async ({ page }) => {
  await page.getByRole("button", { name: "Quick switcher" }).tap();
  await expect(page.getByPlaceholder("Find a file")).toBeFocused();
  await page.keyboard.type("Beta");
  await page.getByRole("option", { name: "Beta" }).first().tap();
  await expect(title(page)).toHaveValue("Beta");
  await expect(editor(page)).not.toBeFocused();

  await page.getByRole("button", { name: "Command palette" }).tap();
  await page.keyboard.type("Search in all");
  await page.getByRole("option", { name: "Search in all files" }).tap();
  await expect(page.getByRole("textbox", { name: "Search" })).toBeFocused();
});

test("table cells get their own bar, and it keeps what was being typed", async ({ page }) => {
  await openNote(page, "Welcome");
  const cell = page.locator(".cm-table-wrap td").last();
  await cell.scrollIntoViewIfNeeded();
  await cell.tap();
  await showKeyboard(page);
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.type("typed");
  await toolbar(page).getByRole("button", { name: "Add row" }).tap();
  await expect.poll(() => noteText(page)).toContain("| typed |");
  expect(await noteText(page), "select all stays in the cell").toContain("# Welcome");
  await expect.poll(() => noteText(page)).toMatch(/typed \|\n\|\s+\|\s+\|/);
});

test("mobile bar over keyboard has visible insert and paste image options", async ({ page }) => {
  const b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  await page.evaluate((data) => {
    const bin = atob(data);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const blob = new Blob([bytes], { type: "image/png" });
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        read: async () => [{ types: ["image/png"], getType: async () => blob }],
      },
    });
  }, b64);

  await openNote(page, "Beta");
  await caretAtEnd(page);
  await showKeyboard(page);

  const insertBtn = toolbar(page).getByRole("button", { name: "Insert image" });
  const pasteBtn = toolbar(page).getByRole("button", { name: "Paste image from clipboard" });
  await expect(insertBtn).toBeVisible();
  await expect(pasteBtn).toBeVisible();

  await pasteBtn.tap();
  await expect.poll(() => noteText(page)).toMatch(/!\[\[Image [\d-]+\.png\]\]/);
  await expect(editor(page)).toBeFocused();
});
