import { expect, it } from "vitest";
import { addDays, isoDate } from "../../lib/dates";
import { dayLabel, dueIn, fromInput, timeLabel, toInput, whenLabel } from "./cal";

const today = isoDate(new Date());

it("goes from a form to a time and back", async () => {
  for (const [date, time] of [
    ["2026-12-24", ""],
    ["2026-12-24", "09:30"],
  ] as const)
    expect(toInput(await fromInput(date, time))).toEqual({ date, time });
  expect(await fromInput("", "09:30")).toBeNull();
  expect(toInput(null)).toEqual({ date: "", time: "" });
});

it("moves a due date and keeps its time of day", async () => {
  const keep = await fromInput("2020-01-01", "18:00");
  expect(toInput(await dueIn(1, keep))).toEqual({ date: addDays(1), time: "18:00" });
  expect(toInput(await dueIn(0, null))).toEqual({ date: today, time: "" });
  expect(await dueIn(null, keep)).toBeNull();
});

it("names near days", () => {
  expect([dayLabel(today), dayLabel(addDays(1))]).toEqual(["Today", "Tomorrow"]);
  expect(whenLabel({ kind: "date", date: today })).toBe("Today");
  expect([whenLabel(null), timeLabel({ kind: "date", date: today })]).toEqual(["", ""]);
});
