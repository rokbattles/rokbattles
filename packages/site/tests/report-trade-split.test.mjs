import assert from "node:assert/strict";
import test from "node:test";
import { reportTradeSplit } from "../src/lib/report-trade-split.ts";

function report(sender, opponent, battles = 1) {
  return {
    battles,
    summary: { sender: { killPoints: sender }, opponent: { killPoints: opponent } },
  };
}

test("counts reports once across groups, including negligible and one-sided margins", () => {
  const result = reportTradeSplit([
    report(500, 0),
    report(10000, 10001),
    report(0, 0),
    report(42, 42, 3),
    report(0, 99, 4),
    report(10001, 10000, 2),
  ]);
  assert.deepEqual(result.single, { ahead: 1, even: 0, behind: 1, noPoints: 1 });
  assert.deepEqual(result.multiple, { ahead: 1, even: 1, behind: 1, noPoints: 0 });
});
