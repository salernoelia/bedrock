import { expect, test } from "@playwright/test";
import { caretAtEnd, noteText, openNote, showKeyboard, start, suggestions, toolbar } from "../app";

test.beforeEach(async ({ page }) => {
  await start(page);
  await openNote(page, "Beta");
});

test("# lists the tags at once and typing narrows them", async ({ page }) => {
  await caretAtEnd(page);
  await page.keyboard.type("#");
  await expect(suggestions(page).getByRole("option")).not.toHaveCount(0);
  await page.keyboard.type("des");
  await expect(suggestions(page).getByRole("option")).toHaveCount(1);
  await suggestions(page).getByRole("option").first().tap();
  expect(await noteText(page)).toMatch(/#design$/);
});

test("the bar's tag button offers tags, and above the keyboard", async ({ page }) => {
  await caretAtEnd(page);
  await showKeyboard(page);
  await toolbar(page).getByRole("button", { name: "Insert tag" }).tap();
  await expect(suggestions(page)).toBeVisible();
  await expect
    .poll(async () => {
      const list = await suggestions(page).boundingBox();
      const bar = await toolbar(page).boundingBox();
      return !!list && !!bar && list.y >= 0 && list.y + list.height <= bar.y + 1;
    })
    .toBe(true);
  await suggestions(page).getByRole("option", { name: "inbox" }).tap();
  expect(await noteText(page)).toMatch(/#inbox$/);
});

test("a # that starts a heading stays one", async ({ page }) => {
  await caretAtEnd(page);
  await page.keyboard.press("Enter");
  await page.keyboard.type("# Heading");
  await expect(suggestions(page)).toBeHidden();
  await page.keyboard.press("Enter");
  expect(await noteText(page)).toMatch(/# Heading\n$/);
});

test("the tags property suggests known tags", async ({ page }) => {
  await page.getByRole("button", { name: "Properties" }).tap();
  const field = page.getByLabel("Add to tags");
  await field.tap();
  const list = page.getByRole("listbox", { name: "Suggestions" });
  await expect(list.getByRole("option").first()).toContainText("design");
  await page.keyboard.type("web");
  await list.getByRole("option", { name: "project/website" }).tap();
  await expect(page.getByRole("button", { name: "Remove project/website" })).toBeVisible();
  await expect.poll(() => noteText(page)).toContain("- project/website");
  // The field is still there for the next one.
  await expect(field).toBeFocused();
});
