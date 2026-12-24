import assert from "node:assert/strict";
import test from "node:test";
import { groupByOpposingCommander } from "../src/lib/report/opposing-commanders.ts";

function battle(primary, secondary) {
  return {
    report: {
      self: { primary_commander: { id: 7 } },
      enemy: { primary_commander: { id: primary }, secondary_commander: { id: secondary } },
    },
  };
}

test("indexes both enemy positions once in battle order without matching the sender", () => {
  const entries = [battle(3, 1), battle(1, 3), battle(3, 3), battle(0, -1), { report: {} }];
  const groups = groupByOpposingCommander(entries);
  assert.deepEqual([...groups.keys()], [3, 1]);
  assert.deepEqual(groups.get(3), entries.slice(0, 3));
  assert.deepEqual(groups.get(1), entries.slice(0, 2));
  assert.equal(entries.length, 5);
});
