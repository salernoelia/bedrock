// The picture at the top of the readme and in link previews, from the icon and the app's screenshots:
// `bun website/scripts/hero.ts`.
import { chromium } from "@playwright/test";

const b64 = async (p: string) => Buffer.from(await Bun.file(p).arrayBuffer()).toString("base64");
const shot = async (n: string) => `data:image/webp;base64,${await b64(`website/src/assets/shots/${n}.webp`)}`;

// The logo's four pieces, in its own 1932 unit square.
const pieces = [...(await Bun.file("website/src/components/Stone.astro").text()).matchAll(/d: '([^']+)'/g)].map(
  (m) => m[1]!,
);
const grain = (opacity: number) =>
  `<svg style="position:absolute;inset:0;mix-blend-mode:overlay;opacity:${opacity};pointer-events:none" width="1600" height="900"><filter id="n"><feTurbulence type="fractalNoise" baseFrequency=".85" numOctaves="2" stitchTiles="stitch"/><feColorMatrix type="saturate" values="0"/></filter><rect width="100%" height="100%" filter="url(#n)"/></svg>`;

const win = async (x: number, y: number, w: number) =>
  `<div style="position:absolute;left:${x}px;top:${y}px;width:${w}px;border-radius:${w / 62}px;overflow:hidden;background:#f5f5f5;box-shadow:0 70px 120px -30px #0009,0 20px 40px -20px #0006,0 0 0 1px #ffffff40">
    <div style="display:flex;gap:8px;height:${w / 33}px;align-items:center;padding-left:${w / 66}px">${`<i style="width:${w / 90}px;height:${w / 90}px;border-radius:50%;background:#8886"></i>`.repeat(3)}</div>
    <img src="${await shot("desk-note-light")}" style="display:block;width:100%"></div>`;

const phone = async (x: number, y: number, w: number) => {
  const u = w / 100;
  return `<div style="position:absolute;left:${x}px;top:${y}px;width:${w}px;padding:${2.7 * u}px;box-sizing:border-box;border-radius:${17 * u}px;background:#0e0f11;box-shadow:inset 0 0 0 1px #55585e,0 60px 100px -24px #000b,0 16px 32px -16px #0008">
    <div style="border-radius:${14.5 * u}px;overflow:hidden;background:#1c1c1c">
      <div style="display:flex;justify-content:space-between;align-items:center;height:${12 * u}px;padding:0 ${8 * u}px;color:#e4e4e4;font:600 ${4.2 * u}px system-ui"><span>9:41</span><span style="width:${28 * u}px;height:${7.6 * u}px;border-radius:99px;background:#000"></span><span style="width:${6 * u}px;height:${3 * u}px;border-radius:${u}px;background:currentColor"></span></div>
      <img src="${await shot("phone-note-dark")}" style="display:block;width:100%"></div></div>`;
};

/** One logo piece as a pane of frosted glass: what is behind it blurs, its edge catches the light. */
const pane = (i: number, place: string, size: number, tint: string, blur = 34) => {
  const k = size / 1932;
  return `<div style="position:absolute;width:${size}px;height:${size}px;${place}">
    <div style="position:absolute;inset:0;clip-path:url(#c${i}-${size});background:${tint};backdrop-filter:blur(${blur}px) saturate(1.25);-webkit-backdrop-filter:blur(${blur}px) saturate(1.25)"></div>
    <svg width="${size}" height="${size}" viewBox="0 0 1932 1932" style="position:absolute;inset:0;overflow:visible">
      <defs><clipPath id="c${i}-${size}" clipPathUnits="userSpaceOnUse"><path transform="scale(${k})" d="${pieces[i]}"/></clipPath>
      <clipPath id="i${i}-${size}"><path d="${pieces[i]}"/></clipPath>
      <linearGradient id="e${i}-${size}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".9"/><stop offset=".45" stop-color="#fff" stop-opacity=".08"/><stop offset="1" stop-color="#fff" stop-opacity=".45"/></linearGradient></defs>
      <g clip-path="url(#i${i}-${size})"><path d="${pieces[i]}" fill="none" stroke="#fff" stroke-opacity=".22" stroke-width="${34 / k / 2}" style="filter:blur(${9 / k}px)"/></g>
      <path d="${pieces[i]}" fill="none" stroke="url(#e${i}-${size})" stroke-width="${1.6 / k}"/>
    </svg></div>`;
};

// The warm grey behind the icon, with its pieces as clear frosted tiles.
const scene = `
    <div style="position:absolute;inset:0;background:linear-gradient(155deg,#e6e3de,#bdb9b2 45%,#8d8983)"></div>
    ${[
      ["#2a2f37", 1240, -140, 520],
      ["#8f969f", -120, 420, 620],
      ["#171a1f", 1150, 600, 440],
      ["#f4f1ea", 120, -220, 640],
    ]
      .map(
        ([c, x, y, s]) =>
          `<div style="position:absolute;left:${x}px;top:${y}px;width:${s}px;height:${s}px;border-radius:50%;background:${c};filter:blur(50px)"></div>`,
      )
      .join("")}
    ${pane(0, "left:-430px;top:-250px", 1300, "linear-gradient(150deg,#ffffff70,#ffffff1c)", 40)}
    ${pane(1, "left:560px;top:-300px", 1300, "linear-gradient(200deg,#3a404938,#ffffff30)", 40)}
    ${pane(2, "left:-330px;top:-330px", 1400, "linear-gradient(30deg,#39414d55,#ffffff28)", 40)}
    ${pane(3, "left:300px;top:-330px", 1400, "linear-gradient(160deg,#ffffff20,#1d202660)", 40)}
    ${await win(226, 122, 1000)}
    ${await phone(1096, 200, 300)}
    ${grain(0.45)}`;

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1600, height: 900 }, deviceScaleFactor: 1.5 });
await page.setContent(
  `<body style="margin:0;width:1600px;height:900px;overflow:hidden;position:relative">${scene}</body>`,
  {
    waitUntil: "load",
  },
);
await page.waitForTimeout(600);
await page.screenshot({ path: "website/public/hero.jpg", type: "jpeg", quality: 92 });
await browser.close();
