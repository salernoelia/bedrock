// Which files are daily notes: the ones in the daily folder, by the date in their name.

import type { Listing_Serialize } from "../../lib/bindings";
import { parent, stem } from "../../lib/paths";

export interface DailyNote {
  path: string;
  name: string;
  date: Date;
}

/** Newest first. A note directly in the folder counts even without a date in its name (custom formats). */
export function dailyNotes(listing: Listing_Serialize | null): DailyNote[] {
  if (!listing) return [];
  const folder = listing.directory.settings.dailyFolder.replace(/^\/|\/$/g, "");
  const notes: DailyNote[] = [];
  for (const f of listing.files) {
    if (f.kind !== "note" || (folder && !f.path.startsWith(`${folder}/`))) continue;
    const m = /(\d{4})-(\d{2})-(\d{2})/.exec(f.path);
    if (!m && (!folder || parent(f.path) !== folder)) continue;
    const date = m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : new Date(f.mtime);
    notes.push({ path: f.path, name: stem(f.path), date });
  }
  return notes.sort((a, b) => b.date.getTime() - a.date.getTime());
}
