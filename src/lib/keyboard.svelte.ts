// The on-screen keyboard: its height, what is being typed into, and when it may rise or must stay.
//
// iOS reports the height natively (crates/native) together with the animation time. Elsewhere it is
// the part of the window the visual viewport no longer covers (zero where the webview resizes).

type Typing = "text" | "table" | null;

export const keyboard = $state({
  height: 0,
  /** Which part of the editor has the caret, for the formatting bar. */
  typing: null as Typing,
});

/** What the bar above the keyboard takes, in px, while the editor has the caret: `--toolbar` and its margins. */
export const TOOLBAR = 56;

const listeners = new Set<() => void>();

/** Calls `fn` once the layout has settled around a keyboard that just rose. Returns the cleanup. */
export function onKeyboardShown(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

function typingIn(el: Element | null): Typing {
  if (el?.closest(".cm-table-wrap")) return "table";
  return el?.closest(".cm-content") ? "text" : null;
}

const isField = (el: Element | null): el is HTMLElement =>
  el instanceof HTMLElement && (el.matches("input, textarea, select") || el.isContentEditable);

let settled: ReturnType<typeof setTimeout> | undefined;

function setHeight(height: number): void {
  if (height === keyboard.height) return;
  const rose = height > keyboard.height;
  keyboard.height = height;
  clearTimeout(settled);
  if (!rose) return;
  const ms = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--keyboard-duration")) || 0;
  settled = setTimeout(() => {
    // The page itself never scrolls, so a field the keyboard covers is brought into view here. The
    // editor reveals its caret instead of its whole box.
    const el = document.activeElement;
    if (isField(el) && typingIn(el) !== "text") el.scrollIntoView({ block: "nearest" });
    listeners.forEach((fn) => fn());
  }, ms + 20);
}

/** Follows the keyboard and the focus for as long as the phone shell is mounted. */
export function trackKeyboard(): () => void {
  let native = false;
  const onNative = (e: Event) => {
    native = true;
    setHeight((e as CustomEvent<number>).detail);
  };
  const vv = window.visualViewport;
  const measure = () => {
    if (!vv || native) return;
    const height = Math.max(0, Math.round(innerHeight - vv.height - vv.offsetTop));
    document.documentElement.style.setProperty("--keyboard-height", `${height}px`);
    setHeight(height);
  };
  // Removing a focused element fires focusout in the middle of a render, where state must not
  // change; a moment later the focus has also arrived wherever it is going.
  const onFocus = () => queueMicrotask(() => (keyboard.typing = typingIn(document.activeElement)));

  window.addEventListener("bedrock:keyboard", onNative);
  vv?.addEventListener("resize", measure);
  document.addEventListener("focusin", onFocus);
  document.addEventListener("focusout", onFocus);
  return () => {
    window.removeEventListener("bedrock:keyboard", onNative);
    vv?.removeEventListener("resize", measure);
    document.removeEventListener("focusin", onFocus);
    document.removeEventListener("focusout", onFocus);
  };
}

/**
 * Action for controls used while typing: tapping them leaves the focus, and so the keyboard, alone.
 * Moving the focus is what `mousedown` does by default. Cancelling `pointerdown` instead would stop
 * WebKit from sending `mousedown` at all, and the focus would be lost with nothing left to cancel.
 */
export function keepFocus(node: HTMLElement): { destroy: () => void } {
  const hold = (e: Event) => e.preventDefault();
  node.addEventListener("mousedown", hold);
  return { destroy: () => node.removeEventListener("mousedown", hold) };
}

// Touch keyboards rise only for a focus made inside the tap itself; a field that mounts a moment
// later (a dialog's search, a new note's title) cannot raise it. The tap focuses this invisible field
// instead, which brings the keyboard up, and the real field takes the focus over while it is up.
let proxy: HTMLInputElement | null = null;
let expiry: ReturnType<typeof setTimeout> | undefined;

/** Call from a tap that leads to typing in a field that does not exist yet. No-op without touch. A field
 *  has `wait` ms to claim it: a keyboard typing into nowhere is worse than none. */
export function raiseKeyboard(wait = 2000): void {
  if (!document.documentElement.hasAttribute("data-touch")) return;
  if (!proxy) {
    proxy = document.createElement("input");
    proxy.setAttribute("aria-hidden", "true");
    proxy.tabIndex = -1;
    // In the viewport (iOS will not focus a field off-screen), but invisible and inert.
    proxy.style.cssText =
      "position:fixed;top:0;left:0;width:1px;height:1px;opacity:0;border:0;padding:0;font-size:var(--size-input)";
    document.body.append(proxy);
  }
  proxy.focus({ preventScroll: true });
  clearTimeout(expiry);
  expiry = setTimeout(releaseKeyboard, wait);
}

/** True while the keyboard is held up by `raiseKeyboard`, waiting for a field. */
export const keyboardRaised = (): boolean => proxy !== null && document.activeElement === proxy;

/** Whether a field may take the focus on its own: always with a real keyboard, on touch only when a tap asked. */
export const mayFocus = (): boolean => !document.documentElement.hasAttribute("data-touch") || keyboardRaised();

/** Lets the keyboard go if it is still waiting for a field. */
export function releaseKeyboard(): void {
  if (keyboardRaised()) proxy?.blur();
}

export function hideKeyboard(): void {
  const el = document.activeElement;
  if (isField(el)) el.blur();
}
