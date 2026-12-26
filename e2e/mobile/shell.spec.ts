import { expect, test } from "@playwright/test";
import { editor, longPress, nav, openNote, start, swipe, title } from "../app";

const drawer = (page: import("@playwright/test").Page, side: "left" | "right") => page.locator(`.drawer.${side}`);

test.describe("drawers", () => {
  test.beforeEach(async ({ page }) => start(page));

  test("follow a swipe from the edge, and back from anywhere", async ({ page }) => {
    const left = drawer(page, "left");
    await expect(left).toHaveAttribute("inert");
    await swipe(page, [5, 300], [300, 310]);
    await expect(left).not.toHaveAttribute("inert");
    await swipe(page, [300, 300], [20, 310]);
    await expect(left).toHaveAttribute("inert");
  });

  test("stay shut for a scroll that starts at the edge", async ({ page }) => {
    await swipe(page, [5, 500], [30, 200]);
    await expect(drawer(page, "left")).toHaveAttribute("inert");
  });

  test("close when a file is opened or the page beside them is tapped", async ({ page }) => {
    await nav(page, "Files").tap();
    await drawer(page, "left").getByRole("button", { name: "Beta", exact: true }).tap();
    await expect(title(page)).toHaveValue("Beta");
    await expect(drawer(page, "left")).toHaveAttribute("inert");

    await page.getByRole("button", { name: "Views" }).tap();
    await expect(drawer(page, "right")).not.toHaveAttribute("inert");
    await page.touchscreen.tap(10, 300);
    await expect(drawer(page, "right")).toHaveAttribute("inert");
  });

  test("open dialogs over the whole screen", async ({ page }) => {
    await nav(page, "Files").tap();
    await drawer(page, "left").getByRole("button", { name: "Tasks" }).tap();
    await drawer(page, "left")
      .getByRole("button", { name: /Review pull request/ })
      .tap();
    const width = page.viewportSize()?.width;
    await expect.poll(async () => (await page.getByRole("dialog").boundingBox())?.width).toBe(width);
  });
});

test.describe("files", () => {
  test.beforeEach(async ({ page }) => {
    await start(page);
    await nav(page, "Files").tap();
  });
  const row = (page: import("@playwright/test").Page, name: string) =>
    drawer(page, "left").getByRole("button", { name, exact: true });

  test("a long press renames", async ({ page }) => {
    await longPress(row(page, "Beta"));
    await page.getByRole("menuitem", { name: "Rename" }).tap();
    await page.getByRole("textbox", { name: "Rename" }).fill("Gamma");
    await page.getByRole("button", { name: "Done" }).tap();
    await expect(row(page, "Gamma")).toBeVisible();
    await expect(row(page, "Beta")).toHaveCount(0);
  });

  test("deleting asks first", async ({ page }) => {
    await longPress(row(page, "Beta"));
    await page.getByRole("menuitem", { name: "Delete" }).tap();
    await page.getByRole("button", { name: "Cancel" }).tap();
    await expect(row(page, "Beta")).toBeVisible();

    await longPress(row(page, "Beta"));
    await page.getByRole("menuitem", { name: "Delete" }).tap();
    await page.getByRole("button", { name: "Delete" }).tap();
    await expect(row(page, "Beta")).toHaveCount(0);
  });
});

test("the last line of a note scrolls clear of the floating bar", async ({ page }) => {
  await start(page);
  await openNote(page, "Welcome");
  await page.locator(".pane:not(.hidden) .note").evaluate((el) => el.scrollTo(0, el.scrollHeight));
  const last = await page.getByText("After table.").boundingBox();
  const bar = await page.locator(".mobile > nav").boundingBox();
  expect((last?.y ?? 0) + (last?.height ?? 0)).toBeLessThan(bar?.y ?? 0);
});

test("a note opened to read shows no markdown until it is tapped", async ({ page }) => {
  await start(page);
  await openNote(page, "Welcome");
  const heading = editor(page).locator(".cm-h1").first();
  await expect(heading).toHaveText("Welcome");
  await heading.tap();
  await expect(heading).toHaveText("# Welcome");
});

test("the switcher creates what it cannot find", async ({ page }) => {
  await start(page);
  await nav(page, "Quick switcher").tap();
  await page.keyboard.type("Brand new");
  await page.getByRole("option", { name: /Brand new/ }).tap();
  await expect(title(page)).toHaveValue("Brand new");
});

test("tabs switch and close", async ({ page }) => {
  await start(page);
  await openNote(page, "Beta");
  await nav(page, "Tabs").tap();
  await page.getByRole("button", { name: "New tab" }).tap();
  await openNote(page, "Welcome");
  await nav(page, "Tabs").tap();
  await page.getByRole("option", { name: "Beta" }).tap();
  await expect(title(page)).toHaveValue("Beta");
  await nav(page, "Tabs").tap();
  await page.getByRole("button", { name: "Close all" }).tap();
  await expect(page.getByText("Go to file")).toBeVisible();
});

test("settings open section by section", async ({ page }) => {
  await start(page);
  await nav(page, "Files").tap();
  await page.getByRole("button", { name: "Settings", exact: true }).tap();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "General" }).tap();
  await dialog.getByLabel("Theme").selectOption("dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await dialog.locator(".back").tap();
  await expect(dialog.getByRole("button", { name: "Editor" })).toBeVisible();
});
