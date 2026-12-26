// Backend events with a synchronous cleanup, as `$effect` and `onDestroy` want one.

interface Source<T> {
  listen: (cb: (e: { payload: T }) => void) => Promise<() => void>;
}

/** Calls `cb` for each event until the returned cleanup runs, even if that is before the subscription exists. */
export function listen<T>(source: Source<T>, cb: (payload: T) => void): () => void {
  let alive = true;
  const unlisten = source.listen((e) => {
    if (alive) cb(e.payload);
  });
  return () => {
    alive = false;
    void unlisten.then((stop) => stop());
  };
}
