import { expect, test } from "@playwright/test";
import { caretAtEnd, editor, noteText, start, title } from "../app";

const TINY_PNG_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const TINY_DATA_URL = `data:image/png;base64,${TINY_PNG_BASE64}`;

test.beforeEach(async ({ page }) => {
  await start(page);
  await page.keyboard.press("ControlOrMeta+O");
  await page.keyboard.type("Beta");
  await page.keyboard.press("Enter");
  await expect(title(page)).toHaveValue("Beta");
});

test("inline image renders and opens fullscreen viewer with zoom controls", async ({ page }) => {
  await caretAtEnd(page);
  await page.keyboard.press("Enter");
  await page.keyboard.type(`![Sample](${TINY_DATA_URL})`);
  await page.keyboard.press("Enter");

  const inlineImg = page.locator(".cm-image-wrap img.cm-image").first();
  await expect(inlineImg).toBeVisible();
  await inlineImg.click();

  const viewer = page.getByRole("dialog", { name: "Sample" });
  await expect(viewer).toBeVisible();
  await viewer.getByRole("button", { name: "Zoom in" }).click();
  await expect(viewer.getByRole("button", { name: "Reset zoom" })).toHaveText("125%");
  await viewer.getByRole("button", { name: "Zoom out" }).click();
  await expect(viewer.getByRole("button", { name: "Reset zoom" })).toHaveText("100%");
  await page.keyboard.press("Escape");
  await expect(viewer).toBeHidden();
});

test("pasting an image inserts an attachment embed", async ({ page }) => {
  await caretAtEnd(page);
  await page.evaluate((b64) => {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const file = new File([bytes], "image.png", { type: "image/png" });
    const dt = new DataTransfer();
    dt.items.add(file);
    const target = document.querySelector(".pane:not(.hidden) .cm-content");
    target?.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
  }, TINY_PNG_BASE64);

  await expect.poll(() => noteText(page)).toMatch(/!\[\[Image [\d-]+\.png\]\]/);
});

test("image tab view has zoom and fullscreen controls", async ({ page }) => {
  await page.keyboard.press("ControlOrMeta+O");
  await page.keyboard.type("diagram");
  await page.keyboard.press("Enter");

  const view = page.locator(".image-view");
  await expect(view).toBeVisible();
  await view.getByRole("button", { name: "Zoom in" }).click();
  await expect(view.getByRole("button", { name: "Reset zoom" })).toHaveText("125%");
  await view.getByRole("button", { name: "View fullscreen" }).click();
  await expect(page.getByRole("dialog", { name: "diagram.png" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "diagram.png" })).toBeHidden();
});
