// Calendar days and how they read. Days are counted on the calendar, never in hours: some have 23 or 25.

const pad = (n: number): string => String(n).padStart(2, "0");

export const isoDate = (d: Date): string => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

export const isoTime = (d: Date): string => `${pad(d.getHours())}:${pad(d.getMinutes())}`;

/** The day `n` days after `date` ("YYYY-MM-DD"), or after today. */
export function addDays(n: number, date = isoDate(new Date())): string {
  const d = new Date(`${date}T00:00:00`);
  d.setDate(d.getDate() + n);
  return isoDate(d);
}

const rel = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

/** "5 minutes ago", "yesterday". */
export function relative(ms: number, now = Date.now()): string {
  const s = (ms - now) / 1000;
  for (const [unit, size] of [
    ["year", 31536000],
    ["month", 2592000],
    ["day", 86400],
    ["hour", 3600],
    ["minute", 60],
  ] as const)
    if (Math.abs(s) >= size) return rel.format(Math.round(s / size), unit);
  return "just now";
}
