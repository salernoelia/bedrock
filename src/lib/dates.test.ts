import { expect, it } from "vitest";
import { addDays, isoDate, isoTime, relative } from "./dates";

it("writes local days and times", () => {
  const d = new Date(2026, 0, 5, 7, 3);
  expect([isoDate(d), isoTime(d)]).toEqual(["2026-01-05", "07:03"]);
});

it("counts calendar days across months, leap years and clock changes", () => {
  expect(addDays(1, "2026-12-31")).toBe("2027-01-01");
  expect(addDays(1, "2028-02-28")).toBe("2028-02-29");
  expect(addDays(-1, "2026-03-01")).toBe("2026-02-28");
  // Every day of a year follows the one before it, whatever zone the test runs in.
  for (let day = "2026-01-01", i = 0; i < 365; i++, day = addDays(1, day))
    expect(addDays(-1, addDays(1, day))).toBe(day);
  expect(addDays(365, "2026-01-01")).toBe("2027-01-01");
});

it("reads an age in its largest whole unit", () => {
  const now = Date.UTC(2026, 5, 15);
  const ago = (s: number) => relative(now - s * 1000, now);
  expect(ago(20)).toBe("just now");
  expect(ago(5 * 60)).toMatch(/5/);
  expect(ago(3 * 3600)).toMatch(/3/);
  expect(ago(400 * 86400)).toBe(relative(now - 380 * 86400 * 1000, now));
});
