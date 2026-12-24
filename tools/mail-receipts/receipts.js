// Scratch-only demonstration of cross-partition idempotency. No URI or file input.
const check = require("node:assert/strict");
check.equal(process.env.MAIL_RECEIPT_DRILL, "isolated");
const name = "receipt_drill";
const trial = connect(`mongodb://127.0.0.1:27017/${name}?directConnection=true`);
check.match(trial.version(), /^9\./);
check.equal(
  trial.adminCommand({
    replSetInitiate: {
      _id: "receipts",
      members: [{ _id: 0, host: "localhost:27017" }],
    },
  }).ok,
  1
);
for (let i = 0; i < 100 && !trial.adminCommand({ hello: 1 }).isWritablePrimary; i++) sleep(100);
check.ok(trial.adminCommand({ hello: 1 }).isWritablePrimary);
check.equal(trial.getCollectionNames().length, 0);
const routes = new Map([
  ["Rss", "raw_rss"],
  ["Battle", "raw_battle"],
]);
for (const collection of ["claims", ...routes.values()]) {
  check.equal(trial.createCollection(collection).ok, 1);
}

function begin() {
  const session = trial.getMongo().startSession();
  session.startTransaction({ readConcern: { level: "snapshot" }, writeConcern: { w: "majority" } });
  return session;
}

// All cooperating writers acquire the same public ID before inserting into
// any partition. Only the separate receipt uses the mail ID as its _id.
function stage(session, root) {
  const route = routes.get(root.type);
  if (!route || typeof root.id !== "string" || !root.id || Object.hasOwn(root, "_id"))
    throw new Error("invalid identity");
  const database = session.getDatabase(name);
  const claims = database.getCollection("claims");
  const claim = claims.findOne({ _id: root.id });
  const target = database.getCollection(route);
  if (claim && claim.route !== route) throw new Error("route conflict");
  // A missing claim must never license another copy of an orphan. Check
  // for out-of-band data as well as transactions following our protocol.
  for (const partition of routes.values()) {
    if (claim && partition === route) continue;
    if (database.getCollection(partition).findOne({ id: root.id }, { _id: 0, id: 1 })) {
      throw new Error("unaccounted target");
    }
  }
  if (claim) {
    const found = target.find({ id: root.id }, { _id: 0 }).limit(2).toArray();
    if (found.length !== 1) throw new Error("target count");
    if (
      EJSON.stringify(found[0], { relaxed: false }) !== EJSON.stringify(root, { relaxed: false })
    ) {
      throw new Error("payload conflict");
    }
    return "replayed";
  }
  claims.insertOne({ _id: root.id, route });
  target.insertOne({ ...root });
  return "inserted";
}

function expectRejected(root, expected) {
  let reason;
  try {
    deliver(root);
  } catch (error) {
    reason = error.message;
  }
  check.equal(reason, expected);
}

function deliver(root) {
  const session = begin();
  try {
    let outcome;
    try {
      outcome = stage(session, root);
    } catch (error) {
      session.abortTransaction();
      throw error;
    }
    session.commitTransaction();
    return outcome;
  } finally {
    session.endSession();
  }
}

// Bounded fixtures permit a full scan. Report counts only. An existing
// collection must pass this audit before relying on the receipt protocol.
function audit() {
  const claims = trial.getCollection("claims");
  const issues = { missingTarget: 0, unclaimed: 0, misrouted: 0, duplicate: 0 };
  const seen = new Set();
  for (const [type, route] of routes) {
    for (const row of trial.getCollection(route).find({}, { _id: 0, id: 1, type: 1 }).toArray()) {
      if (seen.has(row.id)) issues.duplicate++;
      seen.add(row.id);
      const claim = claims.findOne({ _id: row.id });
      if (!claim) issues.unclaimed++;
      else if (claim.route !== route || row.type !== type) issues.misrouted++;
    }
  }
  for (const claim of claims.find({}).toArray()) {
    if (
      ![...routes.values()].includes(claim.route) ||
      !trial.getCollection(claim.route).findOne({ id: claim._id }, { _id: 0, id: 1 })
    )
      issues.missingTarget++;
  }
  return issues;
}

const sample = {
  id: "000184467440737095516160",
  type: "Rss",
  body: { content: { ResValue: 7.25 } },
};
const battle = { ...sample, type: "Battle" };
const aborted = begin();
check.equal(stage(aborted, sample), "inserted");
aborted.abortTransaction();
aborted.endSession();
check.equal(trial.claims.countDocuments({}), 0);
check.equal(trial.raw_rss.countDocuments({}), 0);

const first = begin();
const rival = begin();
check.equal(stage(first, sample), "inserted");
let conflict;
try {
  stage(rival, battle);
} catch (error) {
  conflict = error.code;
} finally {
  rival.abortTransaction();
  rival.endSession();
}
check.equal(conflict, 112);
first.commitTransaction();
first.endSession();

// Simulate losing the successful acknowledgement. Retry in a fresh session.
check.equal(deliver(sample), "replayed");
expectRejected(battle, "route conflict");
expectRejected({ ...sample, body: null }, "payload conflict");
expectRejected({ ...sample, type: "rss" }, "invalid identity");
check.equal(deliver({ ...battle, id: "2" }), "inserted");
check.equal(trial.claims.countDocuments({}), 2);
check.equal(trial.raw_rss.countDocuments({}), 1);
check.equal(trial.raw_battle.countDocuments({}), 1);
check.deepEqual(audit(), { missingTarget: 0, unclaimed: 0, misrouted: 0, duplicate: 0 });
printjson({ receipts: 2, abortedRows: 0, concurrentConflict: conflict, replayed: 1 });

// Deliberately violate protocol only after the clean-state assertions.
trial.raw_battle.insertOne({ ...battle });
trial.raw_rss.insertOne({ ...sample, id: "unclaimed" });
trial.claims.insertOne({ _id: "missing", route: "raw_rss" });
const issues = audit();
check.deepEqual(issues, { missingTarget: 1, unclaimed: 1, misrouted: 1, duplicate: 1 });
expectRejected({ ...sample, id: "missing" }, "target count");
expectRejected({ ...sample, id: "unclaimed" }, "unaccounted target");
expectRejected(sample, "unaccounted target");
check.deepEqual(audit(), issues);
printjson({ injectedFaults: issues });
