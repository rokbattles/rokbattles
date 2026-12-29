import assert from "node:assert/strict";
import test from "node:test";
import { formatChartDay, formatChartDayTick } from "../src/lib/pairings/chart-date.ts";

test("pairing ticks and tooltip dates use the same UTC calendar day", () => {
  for (const [day, tick, label] of [
    ["2024-02-29", "Feb 29", "February 29, 2024"],
    ["2024-03-10", "Mar 10", "March 10, 2024"],
    ["2024-11-03", "Nov 3", "November 3, 2024"],
    ["2025-01-01", "Jan 1", "January 1, 2025"],
  ]) {
    assert.equal(formatChartDayTick(day), tick);
    assert.equal(formatChartDay(day), label);
  }
});

test("invalid pairing day keys still fail instead of showing a different date", () => {
  for (const value of ["", "invalid", null, undefined, "2025-01-01T00:00:00Z"]) {
    assert.throws(() => formatChartDayTick(value), RangeError);
    assert.throws(() => formatChartDay(value), RangeError);
  }
});
