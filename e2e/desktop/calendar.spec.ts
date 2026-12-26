import { expect, test, type Page } from "@playwright/test";
import { start } from "../app";

const dialog = (page: Page) => page.getByRole("dialog");
const row = (page: Page, name: string) => page.locator(".row", { hasText: name }).getByRole("button").first();
const show = (page: Page, view: string) => page.locator(`.tab[title="${view}"]`).click();

test.beforeEach(async ({ page }) => start(page));

test("tasks keep what was edited, and go when deleted", async ({ page }) => {
  await show(page, "Tasks");
  await row(page, "Book flights").click();
  await dialog(page).getByLabel("Title").fill("Book trains");
  await dialog(page).getByRole("button", { name: "Done" }).click();
  await expect(row(page, "Book trains")).toBeVisible();

  await row(page, "Book trains").click();
  await dialog(page).getByRole("button", { name: "Delete" }).click();
  await expect(row(page, "Read a book")).toBeVisible();
  await expect(row(page, "Book trains")).toHaveCount(0);
});

test("editing an event changes it instead of adding another", async ({ page }) => {
  await show(page, "Agenda");
  await row(page, "Lunch").click();
  await dialog(page).getByLabel("Title").fill("Late lunch");
  await dialog(page).getByRole("button", { name: "Done" }).click();
  await expect(page.locator(".row", { hasText: /lunch/i })).toHaveCount(1);
  await expect(row(page, "Late lunch")).toBeVisible();

  await row(page, "Late lunch").click();
  await dialog(page).getByRole("button", { name: "Delete" }).click();
  await expect(row(page, "Dentist")).toBeVisible();
  await expect(page.locator(".row", { hasText: /lunch/i })).toHaveCount(0);
});

test("contacts keep what was edited", async ({ page }) => {
  await show(page, "Contacts");
  await row(page, "Alan Turing").click();
  await expect(dialog(page).getByLabel("Name")).toHaveValue("Alan Turing");
  await dialog(page).getByLabel("Name").fill("Alan M. Turing");
  await dialog(page).getByRole("button", { name: "Done" }).click();
  await expect(row(page, "Alan M. Turing")).toBeVisible();
});
