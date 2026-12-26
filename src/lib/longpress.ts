// Long press opens context menus on touch. iOS never sends `contextmenu`, so without this every menu
// in the app (rename, delete, open in new tab) is out of reach there; Android sends its own.

const DELAY = 450;
const SLOP = 10;
/** Long-pressing text is how the system selects it. */
const TEXT = "input, textarea, [contenteditable='true']";

/** `opened` tells whether the press was answered with a menu, which then owns the rest of the touch. */
export function installLongPress(opened: () => boolean): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let start = { x: 0, y: 0 };
  let fired = false;

  const cancel = () => clearTimeout(timer);

  const touchstart = (e: TouchEvent) => {
    cancel();
    fired = false;
    const t = e.touches[0];
    const target = e.target;
    if (!t || e.touches.length > 1 || !(target instanceof Element) || target.closest(TEXT)) return;
    start = { x: t.clientX, y: t.clientY };
    timer = setTimeout(() => {
      target.dispatchEvent(
        new MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          button: 2,
          clientX: start.x,
          clientY: start.y,
        }),
      );
      fired = opened();
    }, DELAY);
  };
  const touchmove = (e: TouchEvent) => {
    const t = e.touches[0];
    if (t && Math.hypot(t.clientX - start.x, t.clientY - start.y) > SLOP) cancel();
  };
  // Lifting the finger must not also click the row under it, or dismiss the menu that just opened.
  const touchend = (e: TouchEvent) => {
    cancel();
    if (fired && e.cancelable) e.preventDefault();
  };
  const contextmenu = (e: MouseEvent) => {
    if (!e.isTrusted) return;
    cancel();
    if (!fired) return;
    e.preventDefault();
    e.stopPropagation();
  };

  document.addEventListener("touchstart", touchstart, { passive: true, capture: true });
  document.addEventListener("touchmove", touchmove, { passive: true, capture: true });
  document.addEventListener("touchend", touchend, { passive: false, capture: true });
  document.addEventListener("touchcancel", cancel, true);
  document.addEventListener("contextmenu", contextmenu, true);
  return () => {
    cancel();
    document.removeEventListener("touchstart", touchstart, true);
    document.removeEventListener("touchmove", touchmove, true);
    document.removeEventListener("touchend", touchend, true);
    document.removeEventListener("touchcancel", cancel, true);
    document.removeEventListener("contextmenu", contextmenu, true);
  };
}
