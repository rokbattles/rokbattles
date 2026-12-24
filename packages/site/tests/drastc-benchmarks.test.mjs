import assert from "node:assert/strict";
import test from "node:test";
import { benchmarkValues } from "../src/lib/combat-lab/benchmarks.ts";

test("retains fixed reversed Rage bounds and formats consistency as a rate", () => {
  assert.deepEqual(benchmarkValues("rage", { value: 6.1, p10: 10, p90: 4 }), {
    value: "6.1",
    bounds: "10 → 4",
    source: "Fixed",
  });
  assert.deepEqual(benchmarkValues("consistency", { value: 0.51, p10: 0.2, p90: 0.8 }), {
    value: "51%",
    bounds: "20% → 80%",
    source: "P10 → P90",
  });
});

test("distinguishes unavailable theoretical inputs from zero or negative measured values", () => {
  const empty = { value: 0, p10: 0, p90: 0 };
  assert.equal(benchmarkValues("assist", empty), null);
  assert.equal(benchmarkValues("trade", empty).value, "0");
  assert.equal(benchmarkValues("sustainability", { ...empty, value: -1.2 }).value, "-1.2");
  assert.equal(benchmarkValues("damage", { value: 3 }), null);
});
