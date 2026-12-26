// Open editors by tab id, so commands act on the focused one.

import type { EditorView } from "@codemirror/view";

export interface EditorHandle {
  view: EditorView;
  path: string;
  tabId: string;
  toggleSource: () => void;
  toggleViewMode: () => void;
  addProperty: () => void;
  /** Saves a file to the attachments and links it at the cursor. */
  attach: (file: File) => Promise<void>;
}

export const editors = new Map<string, EditorHandle>();
