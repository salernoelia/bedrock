import { expect, test } from "@playwright/test";
import { nav, openNote, start } from "../app";

// Android's back button, as the system sends it. Only that platform registers for it.
test("the back button closes what is on top", async ({ page }) => {
  await start(page, "?platform=android");
  const back = () =>
    page.evaluate(async () => {
      const { goBack } = await import("/src/shell/mobile/back.svelte.ts" as string);
      goBack();
    });
  await openNote(page, "Beta");
  await openNote(page, "Welcome");
  await nav(page, "Files").tap();
  await page.getByRole("button", { name: "Settings", exact: true }).tap();
  await back();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator(".drawer.left")).not.toHaveAttribute("inert");
  await back();
  await expect(page.locator(".drawer.left")).toHaveAttribute("inert");
  await back();
  await expect(page.getByLabel("File name")).toHaveValue("Beta");
});
