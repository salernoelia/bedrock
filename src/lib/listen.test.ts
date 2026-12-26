import { expect, it, vi } from "vitest";
import { listen } from "./listen";

function source() {
  let send = (_: number) => {};
  const stop = vi.fn();
  let ready = () => {};
  const subscribed = new Promise<void>((r) => (ready = r));
  return {
    stop,
    ready: () => ready(),
    send: (n: number) => send(n),
    listen: (cb: (e: { payload: number }) => void) => {
      send = (payload) => cb({ payload });
      return subscribed.then(() => stop);
    },
  };
}

it("passes payloads on until stopped", async () => {
  const s = source();
  const got: number[] = [];
  const stop = listen(s, (n: number) => got.push(n));
  s.ready();
  s.send(1);
  stop();
  s.send(2);
  await vi.waitFor(() => expect(s.stop).toHaveBeenCalledOnce());
  expect(got).toEqual([1]);
});

it("unsubscribes even when stopped before the subscription exists", async () => {
  const s = source();
  listen(s, () => {})();
  expect(s.stop).not.toHaveBeenCalled();
  s.ready();
  await vi.waitFor(() => expect(s.stop).toHaveBeenCalledOnce());
});
