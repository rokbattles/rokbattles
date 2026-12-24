// Offline protocol model over synthetic metadata. No mail payloads or I/O.
// A key is a source scan position. It is independent of both the public ID
// and the durable journal sequence assigned when the upload was accepted.
function validate(row) {
  if (typeof row.id !== "string" || !row.id) throw new Error("invalid ID");
  if (typeof row.route !== "string" || !row.route) throw new Error("invalid route");
  if (typeof row.version !== "string" || !row.version) throw new Error("invalid version");
}

function uniqueById(rows) {
  const byId = new Map();
  for (const row of rows) {
    validate(row);
    if (byId.has(row.id)) throw new Error("duplicate ID");
    byId.set(row.id, { ...row });
  }
  return byId;
}

function compare(source, target) {
  if (!target) throw new Error("missing target");
  if (target.route !== source.route) throw new Error("route mismatch");
  if (target.version !== source.version) throw new Error("version mismatch");
}

// Reconstruct the old path from a verified backup and a contiguous sequence
// of independently verified original uploads. Decoded roots alone cannot
// recover the original bytes. This model assumes immutable, insert-only mail.
function rollbackInventory(backup, journal, through) {
  if (
    backup.restoreVerified !== true ||
    !Number.isSafeInteger(backup.through) ||
    backup.through < 0 ||
    backup.through > through
  )
    throw new Error("unverified backup");
  let sequence = backup.through;
  for (const entry of journal) {
    if (entry.originalVerified !== true) throw new Error("unverified original");
    if (entry.sequence !== ++sequence) {
      throw new Error("rollback journal gap");
    }
  }
  if (sequence !== through) throw new Error("rollback high-water mismatch");
  return uniqueById([...backup.rows, ...journal]);
}

// The caller models an exclusive writer fence over the source and targets.
// A new acquisition must have a different epoch, even at the same row count.
// Two equal scans without such a fence are insufficient.
export function reconcile({ source, receipts, backup, journal, maxRows }) {
  const token = source.fence();
  if (!token) throw new Error("writers active");
  const held = { ...token };
  if (!Number.isSafeInteger(held.epoch) || held.epoch < 1 || !Number.isSafeInteger(held.through)) {
    throw new Error("invalid fence");
  }
  const checkFence = () => {
    const current = source.fence();
    if (!current || current.epoch !== held.epoch || current.through !== held.through) {
      throw new Error("lost fence");
    }
  };
  if (
    !Number.isSafeInteger(maxRows) ||
    maxRows < 1 ||
    receipts.length > maxRows ||
    backup.rows.length + journal.length > maxRows
  ) {
    throw new Error("scan budget");
  }
  const inventory = rollbackInventory(backup, journal, held.through);
  const staged = uniqueById(receipts);
  const replay = [];
  // Always start before the first key. An old checkpoint can miss late inserts.
  for (const pass of ["replay", "verify"]) {
    checkFence();
    let last;
    const seen = new Set();
    for (const row of source.scan(pass)) {
      if (seen.size >= maxRows) throw new Error("scan budget");
      validate(row);
      if (!Number.isSafeInteger(row.key) || (last !== undefined && row.key <= last))
        throw new Error("source order");
      last = row.key;
      if (seen.has(row.id)) throw new Error("duplicate ID");
      seen.add(row.id);
      if (pass === "replay" && !staged.has(row.id)) {
        // Stage a receipt in memory only. The second pass may not repair it.
        const receipt = { id: row.id, route: row.route, version: row.version };
        staged.set(row.id, receipt);
        replay.push(receipt);
      }
      compare(row, staged.get(row.id));
      if (pass === "verify") {
        if (!inventory.has(row.id)) throw new Error("missing original");
        compare(row, inventory.get(row.id));
      }
    }
    checkFence();
    if (seen.size !== staged.size) throw new Error("unexpected target");
    if (pass === "verify" && seen.size !== inventory.size) throw new Error("rollback inventory");
  }
  return { replay, verified: staged.size, epoch: held.epoch, through: held.through };
}
