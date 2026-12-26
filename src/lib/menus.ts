// Menu entries that several lists share.

import { app, openPath } from "./app.svelte";
import type { MenuItem } from "./menu.svelte";

/** The other ways to open a file. Phones have no splits. */
export const openItems = (path: string): MenuItem[] => [
  { label: "Open in new tab", run: () => openPath(path, "tab") },
  ...(app.phone ? [] : [{ label: "Open to the right", run: () => openPath(path, "right") }]),
];
