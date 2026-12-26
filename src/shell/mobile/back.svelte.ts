// Android's back button and gesture: closes what is on top, then goes back in the note's history.
// With nothing left to close the system takes over again and leaves the app.

import { onBackButtonPress } from "@tauri-apps/api/app";
import { run } from "../../commands";
import { app, closeDrawer } from "../../lib/app.svelte";
import { closeMenu, menu } from "../../lib/menu.svelte";

export function goBack(): void {
  if (menu.open) closeMenu();
  // Dialogs know best how they close: some save, some ask.
  else if (app.modals) window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true }));
  else if (app.drawer) closeDrawer();
  else run("back");
}

/** Takes the button over only while there is something to go back from. Runs inside an effect. */
export function handleBackButton(history: () => boolean): (() => void) | undefined {
  if (app.init?.platform !== "android") return undefined;
  if (!menu.open && !app.modals && !app.drawer && !history()) return undefined;
  const handle = onBackButtonPress(goBack);
  return () => void handle.then((h) => h.unregister());
}
