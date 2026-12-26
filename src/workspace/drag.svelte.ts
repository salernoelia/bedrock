// Tab dragging with pointer events: HTML5 drag and drop is unreliable in webviews.

import { app, scheduleWorkspaceSave } from "../lib/app.svelte";
import { moveTab, type Edge } from "./model";

export const drag = $state({
  tabId: null as string | null,
  active: false,
  x: 0,
  y: 0,
  title: "",
  target: null as { group: string; edge: Edge; index?: number } | null,
});

let start = { x: 0, y: 0 };

export function beginDrag(e: PointerEvent, tabId: string, title: string): void {
  if (e.button !== 0) return;
  drag.tabId = tabId;
  drag.title = title;
  drag.active = false;
  start = { x: e.clientX, y: e.clientY };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end, { once: true });
}

function move(e: PointerEvent): void {
  if (!drag.tabId) return;
  if (!drag.active && Math.hypot(e.clientX - start.x, e.clientY - start.y) < 6) return;
  drag.active = true;
  drag.x = e.clientX;
  drag.y = e.clientY;
  const el = document.elementFromPoint(e.clientX, e.clientY);
  const strip = el?.closest<HTMLElement>("[data-strip]");
  if (strip) {
    const tabs = [...strip.querySelectorAll<HTMLElement>("[data-tab]")];
    const index = tabs.findIndex((t) => {
      const r = t.getBoundingClientRect();
      return e.clientX < r.left + r.width / 2;
    });
    drag.target = { group: strip.dataset.strip ?? "", edge: "center", index: index < 0 ? tabs.length : index };
    return;
  }
  const pane = el?.closest<HTMLElement>("[data-pane]");
  if (!pane) {
    drag.target = null;
    return;
  }
  const r = pane.getBoundingClientRect();
  const fx = (e.clientX - r.left) / r.width;
  const fy = (e.clientY - r.top) / r.height;
  const edge: Edge = fx < 0.25 ? "left" : fx > 0.75 ? "right" : fy < 0.25 ? "top" : fy > 0.75 ? "bottom" : "center";
  drag.target = { group: pane.dataset.pane ?? "", edge };
}

function end(): void {
  window.removeEventListener("pointermove", move);
  const { tabId, active, target } = drag;
  drag.tabId = null;
  drag.active = false;
  drag.target = null;
  if (!active || !tabId || !target || !app.ws) return;
  moveTab(app.ws, tabId, target.group, target.edge, target.index);
  scheduleWorkspaceSave();
}
