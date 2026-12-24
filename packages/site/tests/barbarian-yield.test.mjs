import assert from "node:assert/strict";
import test from "node:test";
import { barbarianYield } from "../src/lib/loot-explorer/barbarian-yield.ts";

test("normalizes recorded totals to the same AP budget across levels", () => {
  assert.deepEqual(
    barbarianYield({ results: 4, apUsed: 200, honorPointsGained: 0, xpGained: 1000 }),
    { honorPer100: 0, xpPer100: 500 }
  );
  assert.deepEqual(
    barbarianYield({ results: 3, apUsed: 240, honorPointsGained: 30, xpGained: 15000 }),
    { honorPer100: 12.5, xpPer100: 6250 }
  );
});

test("missing samples and zero costs have no rate", () => {
  assert.equal(barbarianYield({ results: 0, apUsed: 80 }), null);
  assert.equal(barbarianYield({ results: 3, apUsed: 0 }), null);
});
