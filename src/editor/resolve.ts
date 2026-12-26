// Link resolution cache for the editor. Resolution itself happens in Rust (`core::links`).
//
// After the index changes, known answers stay in use while they are checked again in the
// background, and editors redraw at most once per frame, only when an answer actually changed.
// Dropping the cache instead made every link in view ask Rust and redraw on its own, which froze
// the editor for seconds after each save in notes with many links.

import { commands } from "../lib/bindings";

const cache = new Map<string, string | null>();
const stale = new Set<string>();
const inflight = new Set<string>();
const listeners = new Map<string, Set<() => void>>();

let frame = 0;
const due = new Set<() => void>();
function schedule(cbs: Iterable<() => void>): void {
  for (const cb of cbs) due.add(cb);
  if (frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    const run = [...due];
    due.clear();
    run.forEach((cb) => cb());
  });
}

function ask(key: string, target: string, from: string): void {
  if (inflight.has(key)) return;
  inflight.add(key);
  commands
    .resolveLink(target, from)
    .catch(() => null)
    .then((p) => {
      inflight.delete(key);
      stale.delete(key);
      const known = cache.has(key);
      const before = cache.get(key);
      cache.set(key, p);
      const cbs = listeners.get(key);
      listeners.delete(key);
      if (cbs && (!known || before !== p)) schedule(cbs);
    });
}

/** The resolved path, `null` if unresolved, or `undefined` while asking Rust; `onReady` fires then. */
export function resolved(target: string, from: string, onReady: () => void): string | null | undefined {
  const key = `${from}\n${target}`;
  const known = cache.has(key);
  if (known && !stale.has(key)) return cache.get(key);
  let cbs = listeners.get(key);
  if (!cbs) listeners.set(key, (cbs = new Set()));
  cbs.add(onReady);
  ask(key, target, from);
  return known ? cache.get(key) : undefined;
}

/** Marks every answer for re-checking; they keep serving until the new answer arrives. */
export function clearResolutions(): void {
  for (const key of cache.keys()) stale.add(key);
}
