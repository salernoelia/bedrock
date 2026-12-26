// Screenshots of the real app, filled with demo.ts, into src/assets/shots.
// Run from the repository root with `bun run dev` serving the app (or set APP_URL):
// `bun website/scripts/shots.ts`.
import { chromium, devices, webkit, type Page } from "@playwright/test";
import { demo } from "./demo";

const url = process.env.APP_URL ?? "http://localhost:1420/";
const out = new URL("../src/assets/shots/", import.meta.url);

/** Playwright writes PNG; the browser itself turns it into WebP, so no image library is needed. */
const encoder = await (await chromium.launch()).newPage();

async function save(page: Page, name: string): Promise<void> {
  await page.waitForTimeout(500);
  const png = (await page.screenshot({ caret: "hide" })).toString("base64");
  const webp = await encoder.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    canvas.getContext("2d")?.drawImage(image, 0, 0);
    return canvas.toDataURL("image/webp", 0.92).split(",")[1] ?? "";
  }, png);
  await Bun.write(new URL(`${name}.webp`, out), Buffer.from(webp, "base64"));
  console.log(name);
}

async function open(page: Page): Promise<void> {
  page.on("pageerror", (e) => console.error(e.message));
  await page.addInitScript((data) => Object.assign(window, { demo: data }), demo);
  await page.goto(url);
  await page.waitForTimeout(800);
}

async function desktop(scheme: "light" | "dark"): Promise<void> {
  const browser = await chromium.launch();
  const page = await browser.newPage({
    viewport: { width: 1280, height: 800 },
    deviceScaleFactor: 2,
    colorScheme: scheme,
    locale: "en-GB",
  });
  await open(page);
  await page.keyboard.press("Control+o");
  await page.keyboard.type("Cabin by");
  await page.waitForTimeout(300);
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Cabin", exact: true }).click();
  await save(page, `desk-note-${scheme}`);
  if (scheme === "light") {
    await page.keyboard.press("Control+Shift+f");
    await page.keyboard.type("window");
    await save(page, "desk-search");
  }
  await browser.close();
}

async function phone(scheme: "light" | "dark"): Promise<void> {
  const browser = await webkit.launch();
  // The whole screen under the status bar the website draws, not Safari's viewport.
  const page = await browser.newPage({
    ...devices["iPhone 15"],
    viewport: { width: 393, height: 805 },
    colorScheme: scheme,
    locale: "en-GB",
  });
  await open(page);
  const nav = (name: string) => page.locator("nav").getByRole("button", { name }).tap();
  await nav("Quick switcher");
  await page.keyboard.type("Cabin by");
  await page.getByRole("option", { name: "Cabin by the lake" }).first().tap();
  await save(page, `phone-note-${scheme}`);
  // The page shows only the note in the dark.
  if (scheme === "dark") return browser.close();
  await nav("Files");
  await page.locator(".drawer.left").getByRole("button", { name: "Cabin", exact: true }).tap();
  await save(page, "phone-files-light");
  await page.locator(".drawer.left").getByRole("button", { name: "Tasks" }).tap();
  await save(page, "phone-tasks-light");
  await open(page);
  await nav("Quick switcher");
  await page.keyboard.type("Cabin by");
  await page.getByRole("option", { name: "Cabin by the lake" }).first().tap();
  await page.locator("header").getByRole("button").last().tap();
  await page.locator(".drawer.right").getByRole("button", { name: "Agenda" }).tap();
  await save(page, "phone-agenda-light");
  await browser.close();
}

await Promise.all([desktop("light"), desktop("dark"), phone("light"), phone("dark")]);
await encoder.context().browser()?.close();
