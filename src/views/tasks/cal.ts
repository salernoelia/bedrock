// Shared helpers for the tasks and agenda views: date input values ↔ `When`, labels, refresh timing.

import { app } from "../../lib/app.svelte";
import {
  commands,
  events,
  type Task_Serialize,
  type TaskGroups_Serialize,
  type When_Serialize,
} from "../../lib/bindings";
import { addDays, isoDate } from "../../lib/dates";
import { listen } from "../../lib/listen";

/** Whether an account serves calendars, tasks and contacts. */
export const hasCalendars = (): boolean => !!app.init?.config.accounts.some((a) => a.calendars);

export const allTasks = (g: TaskGroups_Serialize | null): Task_Serialize[] =>
  g ? [...g.overdue, ...g.today, ...g.upcoming, ...g.no_date, ...g.completed] : [];

let zone: string | null = null;
export async function localZone(): Promise<string> {
  zone ??= await commands.calTimezone().catch(() => "UTC");
  return zone;
}

export function toInput(w: When_Serialize | null): { date: string; time: string } {
  if (!w) return { date: "", time: "" };
  if (w.kind === "date") return { date: w.date, time: "" };
  return { date: w.at.slice(0, 10), time: w.at.slice(11, 16) };
}

export async function fromInput(date: string, time: string): Promise<When_Serialize | null> {
  if (!date) return null;
  if (!time) return { kind: "date", date };
  return { kind: "dateTime", at: `${date}T${time}:00`, tz: await localZone() };
}

/** A due `days` from today, keeping the time of day of `keep` if it had one; `null` clears it. */
export async function dueIn(days: number | null, keep: When_Serialize | null): Promise<When_Serialize | null> {
  if (days === null) return null;
  return fromInput(addDays(days), toInput(keep).time);
}

const dayFmt = new Intl.DateTimeFormat(undefined, { weekday: "short", month: "short", day: "numeric" });
const timeFmt = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

export function dayLabel(date: string): string {
  if (date === isoDate(new Date())) return "Today";
  if (date === addDays(1)) return "Tomorrow";
  return dayFmt.format(new Date(`${date}T00:00:00`));
}

export function whenLabel(w: When_Serialize | null): string {
  if (!w) return "";
  if (w.kind === "date") return dayLabel(w.date);
  return `${dayLabel(w.at.slice(0, 10))} ${timeFmt.format(new Date(w.at))}`;
}

export function timeLabel(w: When_Serialize): string {
  return w.kind === "date" ? "" : timeFmt.format(new Date(w.at));
}

/** Syncs on mount and every 60 s while visible; reloads on any calendar change. Returns a cleanup. */
export function watchCalendars(reload: () => void): () => void {
  const sync = () => {
    if (!document.hidden) void commands.calSync().catch(() => undefined);
  };
  sync();
  const timer = setInterval(sync, 60000);
  document.addEventListener("visibilitychange", sync);
  const stop = listen(events.calChanged, reload);
  return () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", sync);
    stop();
  };
}
