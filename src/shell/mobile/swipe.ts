// Drawer gestures: which drawer a touch moves, how far, and where it comes to rest.

export type Side = "left" | "right";

/** Distance from a screen edge, in px, where a swipe opens a drawer. */
const EDGE = 24;
/** Movement before a touch counts as a swipe rather than a tap or a scroll. */
const SLOP = 8;
/** px per ms: faster than this the direction decides, however far the drawer has moved. */
const FLICK = 0.4;

export interface Swipe {
  side: Side;
  /** Whether the drawer was open when the touch began. */
  open: boolean;
  /** How much of the drawer shows, 0 to 1. */
  shown: number;
}

/** The drawer a touch at `x` can move: the open one from anywhere, else the one at that edge. */
export function sideAt(x: number, width: number, open: Side | null): Side | null {
  if (open) return open;
  if (x < EDGE) return "left";
  return x > width - EDGE ? "right" : null;
}

/** `null` until the touch has moved enough to tell; then whether it is horizontal. */
export function isSwipe(dx: number, dy: number): boolean | null {
  if (Math.hypot(dx, dy) < SLOP) return null;
  return Math.abs(dx) > Math.abs(dy);
}

export function shownAt(side: Side, open: boolean, dx: number, drawer: number): number {
  const towardsOpen = side === "left" ? dx : -dx;
  return Math.min(1, Math.max(0, (open ? 1 : 0) + towardsOpen / drawer));
}

/** Whether the drawer ends open, from its position and the horizontal speed at release. */
export function settles(side: Side, shown: number, velocity: number): boolean {
  const towardsOpen = side === "left" ? velocity : -velocity;
  if (Math.abs(towardsOpen) > FLICK) return towardsOpen > 0;
  return shown > 0.5;
}

/** True when the touch belongs to something that scrolls sideways itself (a wide table, the bar). */
export function scrollsSideways(target: EventTarget | null, until: Element): boolean {
  for (let el = target instanceof Element ? target : null; el && el !== until; el = el.parentElement)
    if (el.scrollWidth > el.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(el).overflowX)) return true;
  return false;
}

interface Options {
  current: () => Side | null;
  onmove: (swipe: Swipe | null) => void;
  onsettle: (side: Side, open: boolean) => void;
}

/** Action on the phone shell: drawers follow the finger from the edges, and back from anywhere. */
export function drawerSwipe(node: HTMLElement, o: Options): { destroy: () => void } {
  let touch: { x: number; y: number; at: number; side: Side; open: boolean; width: number } | null = null;
  let swipe: Swipe | null = null;
  let last = { x: 0, at: 0, velocity: 0 };

  const start = (e: TouchEvent) => {
    const t = e.touches[0];
    touch = null;
    if (!t || e.touches.length > 1) return;
    const open = o.current();
    const side = sideAt(t.clientX, innerWidth, open);
    const drawer = side && node.querySelector<HTMLElement>(`.drawer.${side}`);
    if (!side || !drawer || (open && scrollsSideways(e.target, node))) return;
    touch = { x: t.clientX, y: t.clientY, at: e.timeStamp, side, open: open !== null, width: drawer.offsetWidth };
    last = { x: t.clientX, at: e.timeStamp, velocity: 0 };
  };
  const move = (e: TouchEvent) => {
    const t = e.touches[0];
    if (!touch || !t) return;
    const dx = t.clientX - touch.x;
    if (!swipe) {
      const horizontal = isSwipe(dx, t.clientY - touch.y);
      if (horizontal === null) return;
      if (!horizontal) {
        touch = null;
        return;
      }
    }
    if (e.cancelable) e.preventDefault();
    const dt = e.timeStamp - last.at;
    if (dt > 0) last = { x: t.clientX, at: e.timeStamp, velocity: (t.clientX - last.x) / dt };
    swipe = { side: touch.side, open: touch.open, shown: shownAt(touch.side, touch.open, dx, touch.width) };
    o.onmove(swipe);
  };
  const end = (e: TouchEvent) => {
    if (swipe) {
      // A finger that rested before lifting is no flick.
      const velocity = e.timeStamp - last.at > 80 ? 0 : last.velocity;
      o.onsettle(swipe.side, settles(swipe.side, swipe.shown, velocity));
      o.onmove(null);
    }
    touch = swipe = null;
  };

  node.addEventListener("touchstart", start, { passive: true });
  node.addEventListener("touchmove", move, { passive: false });
  node.addEventListener("touchend", end);
  node.addEventListener("touchcancel", end);
  return {
    destroy() {
      node.removeEventListener("touchstart", start);
      node.removeEventListener("touchmove", move);
      node.removeEventListener("touchend", end);
      node.removeEventListener("touchcancel", end);
    },
  };
}
