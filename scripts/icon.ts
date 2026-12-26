// Generates every platform's app icon from app-icon.png: `bun run icon` after changing it.
//
// The source has wide transparent margins. Desktops show the icon as it is, so it is cropped to fill
// its place; phones put it on an opaque tile, where the margins are right.

import { chromium } from "@playwright/test";
import { cp, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const LIGHT = "#f2f3f5";
const DARK = "#14181f";
const IOS = "src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset";
const ANDROID = "src-tauri/gen/android/app/src/main/res";

const source = Buffer.from(await Bun.file("app-icon.png").arrayBuffer()).toString("base64");
const out = await mkdtemp(join(tmpdir(), "bedrock-icon-"));
const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  /** The source at 1024px; `zoom` crops its margins, `css` is any canvas filter. */
  const render = async (to: string, { zoom = 1, tile = "", css = "none" }): Promise<void> => {
    const png = await page.evaluate(
      async ({ source, zoom, tile, css }) => {
        const image = new Image();
        image.src = `data:image/png;base64,${source}`;
        await image.decode();
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = 1024;
        const ctx = canvas.getContext("2d") as CanvasRenderingContext2D;
        ctx.imageSmoothingQuality = "high";
        if (tile) {
          ctx.fillStyle = tile;
          ctx.fillRect(0, 0, 1024, 1024);
        }
        ctx.filter = css;
        const size = 1024 * zoom;
        ctx.drawImage(image, (1024 - size) / 2, (1024 - size) / 2, size, size);
        return canvas.toDataURL("image/png").split(",")[1] ?? "";
      },
      { source, zoom, tile, css },
    );
    await Bun.write(to, Buffer.from(png, "base64"));
  };

  await render(join(out, "desktop.png"), { zoom: 1.2 });
  // Android masks the tile, down to a circle over its middle 61 %; this keeps the corners inside.
  await render(join(out, "android.png"), { zoom: 0.8 });
  await render(join(IOS, "AppIcon-1024.png"), { tile: LIGHT });
  await render(join(IOS, "AppIcon-1024-dark.png"), { tile: DARK });
  // iOS colors this one itself, from its brightness.
  await render(join(IOS, "AppIcon-1024-tinted.png"), { tile: "#000000", css: "grayscale(1) brightness(1.6)" });

  const manifest = join(out, "manifest.json");
  await Bun.write(
    manifest,
    JSON.stringify({ default: "desktop.png", bg_color: LIGHT, android_fg: "android.png", android_fg_scale: 100 }),
  );
  await Bun.$`bun tauri icon ${manifest} -o ${join(out, "icons")}`.quiet();
  await cp(join(out, "icons", "android"), ANDROID, { recursive: true });
  // The projects under gen/ hold the phone icons. Of the desktop ones, only what the bundles use.
  for (const name of ["32x32.png", "128x128.png", "128x128@2x.png", "icon.png", "icon.icns", "icon.ico"]) {
    await cp(join(out, "icons", name), join("src-tauri/icons", name));
  }
} finally {
  await browser.close();
  await rm(out, { recursive: true });
}
