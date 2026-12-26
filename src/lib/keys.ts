// Chord notation shared by the command registry, hotkey settings and tooltips. `Mod` is Cmd on macOS, Ctrl elsewhere.

export const isMac =
  typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

const ORDER = ["Mod", "Ctrl", "Alt", "Shift"] as const;

function keyName(e: KeyboardEvent): string {
  if (e.code.startsWith("Key")) return e.code.slice(3);
  if (e.code.startsWith("Digit")) return e.code.slice(5);
  const named: Record<string, string> = { " ": "Space", Esc: "Escape" };
  const k = named[e.key] ?? e.key;
  return k.length === 1 ? k.toUpperCase() : k;
}

/** The chord an event represents, or null for bare modifier presses. */
export function chordOf(e: KeyboardEvent): string | null {
  if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return null;
  const mods: string[] = [];
  if (isMac ? e.metaKey : e.ctrlKey) mods.push("Mod");
  if (isMac && e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  return [...mods, keyName(e)].join("+");
}

/** Canonical form so `Shift+Mod+f` and `Mod+Shift+F` compare equal. */
export function normalize(chord: string): string {
  const parts = chord.split("+").map((p) => p.trim());
  const key = parts.pop() ?? "";
  const mods = ORDER.filter((m) => parts.some((p) => p.toLowerCase() === m.toLowerCase()));
  return [...mods, key.length === 1 ? key.toUpperCase() : key].join("+");
}

// U+FE0E asks for the text glyph; iOS otherwise draws arrows like ↩ as emoji.
const T = "\uFE0E";
const SYMBOLS: Record<string, string> = {
  Mod: "⌘",
  Ctrl: "⌃",
  Alt: "⌥",
  Shift: "⇧",
  ArrowLeft: `←${T}`,
  ArrowRight: `→${T}`,
  ArrowUp: `↑${T}`,
  ArrowDown: `↓${T}`,
  Enter: `↩${T}`,
  Tab: `⇥${T}`,
};

/** Display form: symbols on macOS, words elsewhere. */
export function label(chord: string): string {
  const parts = normalize(chord).split("+");
  if (isMac) return parts.map((p) => SYMBOLS[p] ?? p).join("");
  return parts.map((p) => (p === "Mod" ? "Ctrl" : p.startsWith("Arrow") ? (SYMBOLS[p] ?? p) : p)).join("+");
}

/** CodeMirror key notation for a chord. */
export function toCodeMirror(chord: string): string {
  return normalize(chord)
    .split("+")
    .map((p) => (p.length === 1 ? p.toLowerCase() : p))
    .join("-");
}
