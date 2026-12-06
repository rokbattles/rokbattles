import { readFileSync } from "node:fs";

const args = process.argv.slice(2);
const [baseFile, headFile, baseGzipFile, headGzipFile] = args;
const minDelta = 1024;

if (args.length !== 2 && args.length !== 4) {
  console.error(
    "Usage: node compare-next-bundles.mjs BASE.json HEAD.json [BASE-GZIP.json HEAD-GZIP.json]"
  );
  process.exit(1);
}

function readSummary(file, getBytes, allowEmpty = false) {
  const summary = JSON.parse(readFileSync(file, "utf8"));
  if (!Array.isArray(summary) || (!allowEmpty && summary.length === 0)) {
    throw new Error(`Invalid Next.js route summary in ${file}`);
  }

  const routes = new Map();
  for (const entry of summary) {
    const route = entry?.route;
    const bytes = getBytes(entry);
    if (
      typeof route !== "string" ||
      !route.startsWith("/") ||
      /\p{Cc}/u.test(route) ||
      routes.has(route) ||
      !Number.isSafeInteger(bytes) ||
      bytes < 0
    ) {
      throw new Error(`Invalid or duplicate route entry in ${file}`);
    }
    routes.set(route, bytes);
  }
  return routes;
}

function kib(bytes) {
  return `${(bytes / 1024).toFixed(1)} KiB`;
}

function codeCell(route) {
  const escaped = route.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
  return `<code>${escaped}</code>`;
}

function compare(base, head, includeAddedAndRemoved) {
  const routes = new Set([...base.keys(), ...head.keys()]);
  const changes = [];
  for (const route of routes) {
    const before = base.get(route);
    const after = head.get(route);
    const delta = (after ?? 0) - (before ?? 0);
    if (before === undefined || after === undefined) {
      if (includeAddedAndRemoved) changes.push({ route, before, after, delta });
    } else if (Math.abs(delta) >= minDelta) {
      changes.push({ route, before, after, delta });
    }
  }
  return changes.sort(
    (a, b) => Math.abs(b.delta) - Math.abs(a.delta) || a.route.localeCompare(b.route)
  );
}

function formatChange(before, after, delta) {
  if (before === undefined) return "Added";
  if (after === undefined) return "Removed";

  const sign = delta > 0 ? "+" : "−";
  const percent = before === 0 ? "" : ` (${sign}${((Math.abs(delta) / before) * 100).toFixed(1)}%)`;
  return `${sign}${kib(Math.abs(delta))}${percent}`;
}

function table(title, changes) {
  const rows = changes.map(({ route, before, after, delta }) => {
    const base = before === undefined ? "—" : kib(before);
    const head = after === undefined ? "—" : kib(after);
    return `    <tr><td>${codeCell(route)}</td><td>${base}</td><td>${head}</td><td>${formatChange(before, after, delta)}</td></tr>`;
  });
  return [
    "<table>",
    "  <thead>",
    `    <tr><th colspan="4">${title}</th></tr>`,
    "    <tr><th>Route</th><th>Base</th><th>PR</th><th>Change</th></tr>",
    "  </thead>",
    "  <tbody>",
    ...rows,
    "  </tbody>",
    "</table>",
  ].join("\n");
}

const analyzerBytes = (entry) => entry?.client?.compressed_size;
const gzipBytes = (entry) => entry?.gzipBytes;
const analyzerChanges = compare(
  readSummary(baseFile, analyzerBytes),
  readSummary(headFile, analyzerBytes),
  true
);
const gzipChanges =
  baseGzipFile && headGzipFile
    ? compare(
        readSummary(baseGzipFile, gzipBytes, true),
        readSummary(headGzipFile, gzipBytes, true),
        false
      )
    : [];

const tables = [];
if (analyzerChanges.length > 0) {
  tables.push(table("Client bundle · Analyzer compressed size", analyzerChanges));
}
if (gzipChanges.length > 0) {
  tables.push(table("Initial JavaScript · Estimated gzip size", gzipChanges));
}
if (tables.length > 0) {
  process.stdout.write(`<!-- next-bundle-report -->\n\n${tables.join("\n\n")}\n`);
}
