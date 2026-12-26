// Names and folders of directory paths, which always use `/`. Loose files carry an absolute OS path.

export const basename = (p: string): string => p.split(/[\\/]/).pop() ?? p;

/** File name without `.md`: how a note is called everywhere in the UI. */
export const stem = (p: string): string => basename(p).replace(/\.md$/i, "");

export const parent = (p: string): string => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

export const join = (folder: string, name: string): string => (folder ? `${folder}/${name}` : name);

/** Whether `path` is `at` itself or lies in the folder `at`. */
export const within = (path: string, at: string): boolean => path === at || path.startsWith(`${at}/`);

/** A file opened from outside the directory. */
export const isLoose = (p: string): boolean => p.startsWith("/") || /^[A-Za-z]:[\\/]/.test(p);

export type Kind = "note" | "drawing" | "image" | "other";

/** What a file is, going by its name; the listing knows better for files in the directory. */
export function kindFromName(path: string): Kind {
  const lower = path.toLowerCase();
  if (lower.endsWith(".excalidraw") || lower.includes(".excalidraw.")) return "drawing";
  if (lower.endsWith(".md")) return "note";
  return /\.(png|jpe?g|gif|webp|svg|bmp|avif)$/.test(lower) ? "image" : "other";
}
