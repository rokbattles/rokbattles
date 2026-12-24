import assert from "node:assert/strict";
import test from "node:test";
import { karuakQuantity } from "../src/lib/loot-explorer/karuak-quantity.ts";

const boss = {
  totals: { results: 40, emptyResults: 3, unmatchedResults: 2 },
  slots: [
    {
      loot: [
        { type: 2, subType: 5, totalQuantity: 6 },
        { type: 1, subType: 5, totalQuantity: 40 },
      ],
    },
    { loot: [{ type: 2, subType: 5, totalQuantity: 4 }] },
  ],
};

test("combines units for the same item across slots using the complete result count once", () => {
  assert.deepEqual(karuakQuantity(boss, "2:5"), { units: 10, perHundred: 25 });
});

test("distinguishes an unobserved item from a missing sample", () => {
  assert.deepEqual(karuakQuantity(boss, "2:1"), { units: 0, perHundred: 0 });
  assert.equal(karuakQuantity({ totals: { results: 0 }, slots: [] }, "2:1"), null);
});
