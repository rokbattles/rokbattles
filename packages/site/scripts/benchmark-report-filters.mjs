// Run against each local API build on the same static snapshot with its own indexes.
// node scripts/benchmark-report-filters.mjs PORT [TRIALS] [BASELINE.json] > results.json
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { get } from "node:http";
import { text } from "node:stream/consumers";

const [port, count = "20", baselineFile] = process.argv.slice(2);
const trials = Number(count);
if (
  !/^\d+$/.test(port) ||
  Number(port) < 1 ||
  Number(port) > 65535 ||
  !Number.isSafeInteger(trials) ||
  trials < 1
) {
  throw new Error("Expected a local API port and a positive number of trials.");
}

const baseline = baselineFile ? JSON.parse(readFileSync(baselineFile, "utf8")) : null;
const results = {};
const queries = [
  "",
  "type=kvk&subtype=1",
  "type=ark&subtype=3",
  "type=kvk&rs=both",
  "gs=both&gb=flag",
  "gs=opponent&gb=other",
  "rs=sender&gs=opponent",
  "spc=545&ssc=185&opc=595&osc=194",
  "type=kvk&subtype=100&spc=545&gs=opponent",
  "spc=545&ssc=185&opc=3&osc=140",
  "type=kvk&subtype=100&opc=595&osc=3",
  "type=home&gs=both",
];

for (const query of queries) {
  const url = new URL(`http://127.0.0.1:${port}/v1/reports/battle?${query}`);
  const times = [];
  let digest;
  let rows;
  // Two warmups per query. Time the complete HTTP response and hash it outside the timed interval.
  for (let i = -2; i < trials; i++) {
    const start = performance.now();
    // Some baseline scans can exceed fetch's response header timeout.
    const response = await new Promise((resolve, reject) => {
      get(url, resolve).on("error", reject);
    });
    if (response.statusCode !== 200) throw new Error(`HTTP ${response.statusCode} for ${query}`);
    const body = await text(response);
    if (i >= 0) times.push(performance.now() - start);

    const hash = createHash("sha256").update(body).digest("hex");
    if (digest && hash !== digest) throw new Error(`Unstable results for ${query}`);
    digest = hash;
    rows = JSON.parse(body).items.length;
    if (!query && !rows) throw new Error("The snapshot has no public battle reports.");
  }

  const sorted = times.toSorted((a, b) => a - b);
  const percentile = (p) => Number(sorted[Math.ceil(p * trials) - 1].toFixed(1));
  results[query] = {
    trials,
    rows,
    p50: percentile(0.5),
    p95: percentile(0.95),
    digest,
    samples: times.map((n) => Number(n.toFixed(1))),
  };
  console.error(query || "All reports", results[query].p50, results[query].p95);
  if (baseline && baseline[query]?.digest !== digest) {
    console.error("Result mismatch for", query || "All reports");
    process.exitCode = 1;
  }
}

console.log(JSON.stringify(results, null, 2));
