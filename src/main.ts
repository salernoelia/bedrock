import { mount } from "svelte";
import "./lib/tokens.css";
import "./lib/base.css";
import App from "./App.svelte";
import { installErrorReporting } from "./lib/errors";

async function start(): Promise<void> {
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window && window.__TAURI_INTERNALS__)) {
    (await import("./dev/mock")).installMock();
  }
  installErrorReporting();
  // WebKit pinch-zooms the whole page despite the viewport; views that zoom handle gestures themselves.
  for (const type of ["gesturestart", "gesturechange"]) document.addEventListener(type, (e) => e.preventDefault());
  const target = document.getElementById("app");
  if (target) mount(App, { target });
}

void start();
