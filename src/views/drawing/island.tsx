// The React island: the only React code in the app, loaded with the first drawing.

import { Excalidraw, exportToSvg, getSceneVersion } from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import { createRoot } from "react-dom/client";
import type { BinaryFile } from "./files";

declare global {
  interface Window {
    EXCALIDRAW_ASSET_PATH?: string;
  }
}
window.EXCALIDRAW_ASSET_PATH = "/excalidraw/";

export interface Scene {
  elements: readonly unknown[];
  appState?: Record<string, unknown>;
  files?: Record<string, BinaryFile>;
}

export interface Mounted {
  unmount: () => void;
}

export function mount(
  el: HTMLElement,
  scene: Scene,
  dark: boolean,
  onChange: (elements: readonly unknown[], files: Record<string, BinaryFile>) => void,
): Mounted {
  const root = createRoot(el);
  let version = getSceneVersion(scene.elements as never);
  const initialData = {
    elements: scene.elements as never,
    appState: { ...(scene.appState ?? {}), theme: dark ? "dark" : "light", collaborators: new Map() } as never,
    files: (scene.files ?? {}) as never,
    scrollToContent: true,
  };
  root.render(
    <Excalidraw
      initialData={initialData}
      theme={dark ? "dark" : "light"}
      UIOptions={{ canvasActions: { loadScene: false, saveToActiveFile: false, export: false, toggleTheme: false } }}
      onChange={(elements, _state, files) => {
        // Scroll and zoom change appState only; they are not edits.
        const v = getSceneVersion(elements);
        if (v === version) return;
        version = v;
        onChange(elements, files as unknown as Record<string, BinaryFile>);
      }}
    />,
  );
  return { unmount: () => root.unmount() };
}

export async function toSvg(scene: Scene, dark: boolean): Promise<SVGSVGElement> {
  return exportToSvg({
    elements: scene.elements as never,
    appState: { ...(scene.appState ?? {}), exportBackground: false, exportWithDarkMode: dark } as never,
    files: (scene.files ?? {}) as never,
  });
}
