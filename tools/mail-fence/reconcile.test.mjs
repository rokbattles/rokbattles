import assert from "node:assert/strict";
import test from "node:test";
import { reconcile } from "./reconcile.mjs";

const entry = (key, sequence) => ({
  key,
  sequence,
  id: (100000000000000000000n + BigInt(key)).toString(),
  route: sequence % 2 ? "raw_rss" : "raw_battle",
  version: `v${sequence}`,
  originalVerified: true,
});
function scenario(key = 15) {
  const rows = [entry(10, 1), entry(20, 2), entry(30, 3)];
  const late = entry(key, 4);
  const source = {
    token: { epoch: 1, through: 4 },
    rows: structuredClone([...rows, late]).sort((a, b) => a.key - b.key),
    fence() {
      return this.token && { ...this.token };
    },
    *scan() {
      yield* this.rows;
    },
  };
  return {
    source,
    receipts: rows.map(({ id, route, version }) => ({ id, route, version })),
    backup: { through: 3, restoreVerified: true, rows },
    journal: [late],
    maxRows: 4,
  };
}

test("all arrival positions reconcile, including positions behind a saved cursor", () => {
  for (const key of [5, 15, 25, 35]) {
    const input = scenario(key);
    // Simulate one ordinary resume from key 30 before acquiring the fence.
    const resumed = input.source.rows.filter((row) => row.key > 30);
    input.receipts.push(...resumed);
    const result = reconcile(input);
    assert.equal(result.verified, 4);
    assert.equal(result.replay.length, key < 30 ? 1 : 0);
    input.receipts.push(...result.replay);
    assert.deepEqual(reconcile(input).replay, []);
  }
});

test("loss and reacquisition during either scan invalidates every handoff", () => {
  for (const phase of ["replay", "verify"]) {
    for (let position = 0; position <= 4; position++) {
      const input = scenario();
      input.source.scan = function* (pass) {
        for (let i = 0; i <= this.rows.length; i++) {
          if (pass === phase && position === i) this.token.epoch++;
          if (i < this.rows.length) yield this.rows[i];
        }
      };
      assert.throws(() => reconcile(input), /lost fence/);
      assert.equal(input.receipts.length, 3);
    }
  }
});

test("a same-count replacement between scans fails verification", () => {
  const input = scenario();
  input.source.scan = function* (pass) {
    for (const row of this.rows) {
      yield pass === "verify" && row.key === 10 ? { ...row, version: "changed" } : row;
    }
  };
  assert.throws(() => reconcile(input), /version mismatch/);
});

test("unbounded input stops after one excess row", () => {
  const input = scenario();
  let reads = 0;
  input.source.scan = function* () {
    while (true) {
      reads++;
      yield entry(reads, reads);
    }
  };
  assert.throws(() => reconcile(input), /scan budget/);
  assert.equal(reads, input.maxRows + 1);
});

for (const [message, inject] of [
  [
    "writers active",
    (input) => {
      input.source.token = null;
    },
  ],
  [
    "invalid fence",
    (input) => {
      input.source.token.epoch = undefined;
    },
  ],
  [
    "invalid version",
    (input) => {
      input.receipts[0].version = "";
    },
  ],
  [
    "missing original",
    (input) => {
      input.journal[0].id = "different";
    },
  ],
  ["source order", (input) => input.source.rows.reverse()],
  ["duplicate ID", (input) => input.receipts.push({ ...input.receipts[0], route: "raw_battle" })],
  [
    "route mismatch",
    (input) => {
      input.receipts[0].route = "raw_battle";
    },
  ],
  ["unexpected target", (input) => input.receipts.push(entry(40, 5))],
  [
    "unverified backup",
    (input) => {
      input.backup.restoreVerified = false;
    },
  ],
  [
    "rollback journal gap",
    (input) => {
      input.journal[0].sequence = 5;
    },
  ],
  [
    "unverified original",
    (input) => {
      input.journal[0].originalVerified = false;
    },
  ],
  [
    "rollback high-water mismatch",
    (input) => {
      input.journal = [];
    },
  ],
  [
    "version mismatch",
    (input) => {
      input.journal[0] = { ...input.journal[0], version: "stale" };
    },
  ],
]) {
  test(`refuse handoff on ${message}`, () => {
    const input = scenario();
    inject(input);
    assert.throws(() => reconcile(input), new RegExp(message));
  });
}
