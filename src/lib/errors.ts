// Uncaught UI errors go to the app log (and the console), never silently.

import { commands } from "./bindings";

export function reportError(e: unknown): void {
  const message = e instanceof Error ? `${e.message}\n${e.stack ?? ""}` : String(e);
  console.error(e);
  void commands.logError(message).catch(() => undefined);
}

export function installErrorReporting(): void {
  window.addEventListener("error", (e) => reportError(e.error ?? e.message));
  window.addEventListener("unhandledrejection", (e) => reportError(e.reason));
}
