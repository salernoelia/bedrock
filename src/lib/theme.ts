// Applies the appearance settings to the design tokens.

import type { Settings_Serialize } from "./bindings";

const darkQuery = typeof matchMedia !== "undefined" ? matchMedia("(prefers-color-scheme: dark)") : null;

export const isDark = (s: Settings_Serialize): boolean =>
  s.theme === "dark" || (s.theme === "system" && !!darkQuery?.matches);

export function applyTheme(s: Settings_Serialize, phone: boolean): void {
  const root = document.documentElement;
  root.dataset.theme = isDark(s) ? "dark" : "light";
  const set = (name: string, value: string | null) =>
    value ? root.style.setProperty(name, value) : root.style.removeProperty(name);
  // A phone is held closer but read on the move: one step up from the desktop size.
  set("--size-editor", `${s.editorFontSize + (phone ? 1 : 0)}px`);
  set("--font-editor", s.editorFont);
  const [h, sat, l] = hexToHsl(s.accent ?? "") ?? [];
  set("--accent-h", h === undefined ? null : String(h));
  set("--accent-s", sat === undefined ? null : `${sat}%`);
  set("--accent-l", l === undefined ? null : `${l}%`);
}

/** Runs `fn` when the device switches between light and dark. */
export const onSystemTheme = (fn: () => void): void => darkQuery?.addEventListener("change", fn);

export function hexToHsl(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m?.[1]) return null;
  const n = parseInt(m[1], 16);
  const [r, g, b] = [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  let h = 0;
  if (d !== 0) h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [Math.round((h * 60 + 360) % 360), Math.round(s * 100), Math.round(l * 100)];
}
