import { expect, test } from "@playwright/test";
import { editor, start, title } from "../app";

const field = (page: import("@playwright/test").Page) => page.getByRole("textbox", { name: "Search" });

test.beforeEach(async ({ page }) => {
  await start(page);
  await page.keyboard.press("ControlOrMeta+Shift+F");
  await expect(field(page)).toBeFocused();
});

test("shows the answer to the last thing typed", async ({ page }) => {
  await page.keyboard.type("after table");
  await expect(page.locator("mark")).toHaveText(["After table"]);
  await field(page).fill("nothing has this");
  await expect(page.getByText("No matches")).toBeVisible();
  await field(page).fill("");
  await expect(page.getByText("No matches")).toBeHidden();
});

test("opens a match at its line", async ({ page }) => {
  await page.keyboard.type("after table");
  await page.locator(".row", { has: page.locator("mark") }).click();
  await expect(title(page)).toHaveValue("Welcome");
  await expect(editor(page).getByText("After table.")).toBeInViewport();
});
