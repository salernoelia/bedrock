import { svelte } from "@sveltejs/vite-plugin-svelte";
import type { AtRule as AtRuleNode, Plugin } from "postcss";
import { defineConfig } from "vitest/config";

const host = process.env.TAURI_DEV_HOST;

// Touch screens keep :hover after a tap, leaving rows and buttons highlighted. Every :hover rule is
// moved under (hover: hover) here, once, so no component has to remember it.
const hoverOnly: Plugin = {
  postcssPlugin: "hover-only",
  Rule(rule, { AtRule }) {
    if (!rule.selector.includes(":hover")) return;
    for (let p: { type: string; parent?: unknown } | undefined = rule.parent; p; p = p.parent as typeof p)
      if (p.type === "atrule" && (p as AtRuleNode).params.includes("hover: hover")) return;
    const hover = rule.selectors.filter((s) => s.includes(":hover"));
    const rest = rule.selectors.filter((s) => !s.includes(":hover"));
    const media = new AtRule({ name: "media", params: "(hover: hover)" });
    media.append(rule.clone({ selectors: hover }));
    rule.after(media);
    if (rest.length) rule.selectors = rest;
    else rule.remove();
  },
};

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  css: { postcss: { plugins: [hoverOnly] } },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
  },
  // Scan every source file, lazy views included, so the dev server never re-bundles dependencies
  // mid-session (which fails the in-flight import with "Importing a module script failed").
  optimizeDeps: {
    entries: ["index.html", "src/**/*.{ts,tsx,svelte}", "!src/**/*.test.ts"],
    include: ["@excalidraw/excalidraw", "react", "react-dom/client", "mermaid", "pdfjs-dist"],
  },
  build: { target: "es2022", chunkSizeWarningLimit: 4000 },
  test: { environment: "jsdom", include: ["src/**/*.test.ts"] },
});
