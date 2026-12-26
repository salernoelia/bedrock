// Resolves a drawing's embedded files (Obsidian plugin format) to data URLs for Excalidraw.

import { convertFileSrc } from "@tauri-apps/api/core";
import { commands, type Embed } from "../../lib/bindings";
import { app } from "../../lib/app.svelte";
import { mathSvg } from "../../editor/math";

export interface BinaryFile {
  id: string;
  mimeType: string;
  dataURL: string;
  created: number;
}

const MIME: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  svg: "image/svg+xml",
  bmp: "image/bmp",
};

function abs(rel: string): string {
  return `${app.listing?.directory.path ?? ""}/${rel}`;
}

async function fetchDataUrl(rel: string): Promise<string> {
  const blob = await (await fetch(convertFileSrc(abs(rel)))).blob();
  return new Promise((resolve) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result));
    r.readAsDataURL(blob);
  });
}

let pdfjs: Promise<typeof import("pdfjs-dist")> | null = null;

async function pdfPage(rel: string, page: number): Promise<string> {
  pdfjs ??= import("pdfjs-dist").then(async (m) => {
    m.GlobalWorkerOptions.workerSrc = (await import("pdfjs-dist/build/pdf.worker.min.mjs?url")).default;
    return m;
  });
  const lib = await pdfjs;
  const data = new Uint8Array(await (await fetch(convertFileSrc(abs(rel)))).arrayBuffer());
  const doc = await lib.getDocument({ data }).promise;
  const p = await doc.getPage(Math.max(1, Math.min(page, doc.numPages)));
  const viewport = p.getViewport({ scale: 2 });
  const canvas = document.createElement("canvas");
  canvas.width = viewport.width;
  canvas.height = viewport.height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  await p.render({ canvasContext: ctx, viewport, canvas }).promise;
  return canvas.toDataURL("image/png");
}

export async function resolveEmbeds(path: string, embeds: Embed[]): Promise<Record<string, BinaryFile>> {
  const out: Record<string, BinaryFile> = {};
  await Promise.all(
    embeds.map(async (e) => {
      try {
        const src = e.source;
        let dataURL = "";
        let mimeType = "image/png";
        if (src.kind === "latex") {
          const svg = await mathSvg(src.tex);
          mimeType = "image/svg+xml";
          dataURL = `data:image/svg+xml;base64,${btoa(unescape(encodeURIComponent(svg)))}`;
        } else {
          const rel = await commands.resolveLink(src.target, path);
          if (!rel) return;
          if (src.kind === "pdf") dataURL = await pdfPage(rel, src.page);
          else {
            mimeType = MIME[rel.split(".").pop()?.toLowerCase() ?? ""] ?? "image/png";
            dataURL = await fetchDataUrl(rel);
          }
        }
        if (dataURL) out[e.id] = { id: e.id, mimeType, dataURL, created: Date.now() };
      } catch {
        // A missing attachment leaves an empty frame, as in Obsidian.
      }
    }),
  );
  return out;
}
