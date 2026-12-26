import { expect, test } from "@playwright/test";
import { caretAtEnd, editor, noteText, start, suggestions, title } from "../app";

test.beforeEach(async ({ page }) => {
  await start(page);
  await page.keyboard.press("ControlOrMeta+O");
  await page.keyboard.type("Welcome");
  await page.keyboard.press("Enter");
  await expect(title(page)).toHaveValue("Welcome");
});

test("a # offers tags and Enter completes one", async ({ page }) => {
  await caretAtEnd(page);
  await page.keyboard.type("#proj");
  await expect(suggestions(page)).toBeVisible();
  // The editor ignores an Enter in the first moments of a list, meant for the line instead.
  await page.waitForTimeout(150);
  await page.keyboard.press("Enter");
  await expect.poll(() => noteText(page)).toMatch(/#project\S*\s*$/);
});

test("renaming in the title moves the file", async ({ page }) => {
  await title(page).fill("Home");
  await title(page).press("Enter");
  await expect(page.locator(".dock .row", { hasText: /^\s*Home\s*$/ })).toBeVisible();
  await expect(page.locator(".tab.active", { hasText: "Home" })).toBeVisible();
});

test("list properties complete tags and write them to the note", async ({ page }) => {
  const add = page.getByLabel("Add to tags");
  await add.fill("webs");
  await page.getByRole("option", { name: /project\/website/ }).click();
  await expect(page.getByRole("button", { name: "Remove project/website" })).toBeVisible();
  await expect.poll(() => noteText(page)).toContain("  - project/website");
});

test("typing survives a property edit made at the same time", async ({ page }) => {
  await caretAtEnd(page);
  await page.keyboard.type("kept");
  await page.getByRole("button", { name: "Remove design" }).click();
  await expect.poll(() => noteText(page)).not.toContain("- design");
  expect(await noteText(page)).toContain("kept");
});

test("a pane splits off and closes again", async ({ page }) => {
  await editor(page).focus();
  await page.keyboard.press("ControlOrMeta+P");
  await page.keyboard.type("Split right");
  await page.keyboard.press("Enter");
  await expect(page.locator("main .group")).toHaveCount(2);
  await page.keyboard.press("ControlOrMeta+W");
  await expect(page.locator("main .group")).toHaveCount(1);
});
