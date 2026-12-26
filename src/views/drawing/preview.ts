// Inline previews of drawings in notes: SVG exports cached by content.

import { commands } from "../../lib/bindings";
import { resolveEmbeds } from "./files";

const cache = new Map<string, Promise<SVGSVGElement | null>>();

export function drawingPreview(path: string): Promise<SVGSVGElement | null> {
  const dark = document.documentElement.dataset.theme === "dark";
  const run = async (): Promise<{ key: string; build: () => Promise<SVGSVGElement | null> }> => {
    const data = await commands.drawingLoad(path);
    return {
      key: `${dark}:${data.scene}`,
      build: async () => {
        const [{ toSvg }, files] = await Promise.all([import("./island"), resolveEmbeds(path, data.embeds)]);
        const scene = JSON.parse(data.scene);
        return toSvg(
          { elements: scene.elements ?? [], appState: scene.appState, files: { ...(scene.files ?? {}), ...files } },
          dark,
        );
      },
    };
  };
  return run()
    .then(({ key, build }) => {
      let p = cache.get(key);
      if (!p) {
        p = build().catch(() => null);
        cache.set(key, p);
      }
      return p.then((svg) => (svg ? (svg.cloneNode(true) as SVGSVGElement) : null));
    })
    .catch(() => null);
}
