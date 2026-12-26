// Copies Excalidraw's Latin font sets into public/ so drawings render offline. The CJK set (12 MB) is left out.
import { cpSync, existsSync, readdirSync, rmSync } from "node:fs";

const from = "node_modules/@excalidraw/excalidraw/dist/prod/fonts";
const to = "public/excalidraw/fonts";
if (existsSync(to)) rmSync(to, { recursive: true });
for (const family of readdirSync(from)) {
  if (family !== "Xiaolai") cpSync(`${from}/${family}`, `${to}/${family}`, { recursive: true });
}
