// Crops app-icon.png to the stone for the website: `bun website/scripts/stone.ts`.
import { chromium } from "@playwright/test";

const browser = await chromium.launch();
const page = await browser.newPage();
const png = Buffer.from(await Bun.file("app-icon.png").arrayBuffer()).toString("base64");
const webp = await page.evaluate(async (data) => {
  const image = new Image();
  image.src = `data:image/png;base64,${data}`;
  await image.decode();
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [900, 868];
  // Stone.astro draws in a 1932 unit square; this is its view box within it.
  const unit = image.width / 1932;
  canvas.getContext("2d")?.drawImage(image, 290 * unit, 315 * unit, 1370 * unit, 1320 * unit, 0, 0, 900, 868);
  return canvas.toDataURL("image/webp", 0.92).split(",")[1] ?? "";
}, png);
await Bun.write("website/public/stone.webp", Buffer.from(webp, "base64"));
await browser.close();
