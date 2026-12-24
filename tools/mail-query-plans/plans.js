// Synthetic only. See run.sh for the network-isolated server.
const check = require("node:assert/strict");
check.equal(process.env.MAIL_QUERY_DRILL, "isolated");
const trial = connect("mongodb://127.0.0.1:27017/mail_query_drill");
check.equal(trial.getCollectionNames().length, 0);
check.match(trial.version(), /^9\./);

const start = 1770000000000000;
const receiver = "player_7";
const valid = [];
const rows = [];
function gathering(i) {
  return {
    id: (100000000000000000000n + BigInt(i)).toString(),
    time: Long.fromNumber(start + Math.floor(i / 4) * 1000000),
    receiver,
    type: "Rss",
    body: { content: { ResType: 4, ResValue: i + 0.25, talentAdd: 3, ResCollectCrystal: 1 } },
  };
}

// Tied timestamps, optional fields, other governors and unrelated report types.
for (let i = 0; i < 8192; i++) {
  const mail = gathering(i);
  if (i < 96) {
    if (i % 3 === 0) delete mail.body.content.ResCollectCrystal;
    if (i % 3 === 1) mail.body.content.ResCollectCrystal = null;
    valid.push(mail);
  } else if (i === 96) {
    // An otherwise matching scalar timestamp just outside the lower bound.
    mail.time = Long.fromNumber(start - 1);
  } else if (i < 512) {
    mail.receiver = "player_8";
  } else {
    mail.type = i % 2 === 0 ? "System" : "Battle";
    mail.body = {};
  }
  rows.push(mail);
}

// Malformed values stay in storage. None qualify for this query.
const invalid = [null, "4", {}, [4], undefined];
for (const field of ["ResType", "ResValue", "talentAdd", "ResCollectCrystal"]) {
  for (const value of invalid) {
    if (field === "ResCollectCrystal" && value == null) continue;
    const doc = gathering(rows.length);
    if (value === undefined) delete doc.body.content[field];
    else doc.body.content[field] = value;
    rows.push(doc);
  }
}
for (const patch of [
  { receiver: [receiver] },
  { time: [Long.fromNumber(start)] },
  { time: null },
  { time: "1770000000000000" },
  { time: start + 0.25 },
  { body: [gathering(0).body] },
  { body: {} },
  { body: { content: { ...gathering(0).body.content, ResType: 3 } } },
]) {
  rows.push({ ...gathering(rows.length), ...patch });
}

const routeNames = new Map([
  ["Rss", "raw_rss"],
  ["System", "raw_system"],
  ["Battle", "raw_battle"],
]);
const partitions = new Map(
  [...routeNames].map(([type, name]) => [type, trial.getCollection(name)])
);
const scan = trial.getCollection("scan");
const ordinary = trial.getCollection("ordinary");
const partial = trial.getCollection("partial");
const sparse = trial.getCollection("sparse");
const mixed = [scan, ordinary, sparse, partial];
const all = [...mixed, ...partitions.values()];
const candidate = { receiver: 1, "body.content.ResType": 1, time: -1, id: 1 };
for (const collection of all) {
  check.equal(
    trial.runCommand({
      create: collection.getName(),
      storageEngine: { wiredTiger: { configString: "block_compressor=zstd" } },
    }).ok,
    1
  );
  collection.createIndex({ id: 1 }, { unique: true });
}
ordinary.createIndex(candidate, { name: "gathering" });
sparse.createIndex(candidate, { name: "gathering", sparse: true });
partial.createIndex(candidate, {
  name: "gathering",
  partialFilterExpression: {
    type: "Rss",
    "body.content.ResType": { $exists: true },
  },
});
partitions.get("Rss").createIndex(candidate, { name: "gathering" });
for (const doc of rows) check.ok(partitions.has(doc.type));
for (const collection of all) {
  const selected = mixed.includes(collection)
    ? rows
    : rows.filter((doc) => partitions.get(doc.type) === collection);
  collection.insertMany(selected.map((doc) => ({ ...doc })));
  check.equal(collection.countDocuments({}), selected.length);
}
check.equal(trial.adminCommand({ fsync: 1 }).ok, 1);

const numberTypes = ["int", "long", "double"];
const hasType = (path, types) => ({ $in: [{ $type: `$${path}` }, types] });
const filter = {
  type: "Rss",
  receiver,
  time: { $gte: Long.fromNumber(start) },
  "body.content.ResType": 4,
  $expr: {
    $and: [
      hasType("id", ["string"]),
      hasType("receiver", ["string"]),
      hasType("type", ["string"]),
      hasType("time", ["long", "int"]),
      hasType("body.content.ResType", numberTypes),
      hasType("body.content.ResValue", numberTypes),
      hasType("body.content.talentAdd", numberTypes),
      hasType("body.content.ResCollectCrystal", [...numberTypes, "null", "missing"]),
    ],
  },
};
const order = { time: -1, id: 1 };
const projection = { _id: 0, time: 1, id: 1 };
const expected = valid
  .sort((a, b) => Number(b.time) - Number(a.time) || a.id.localeCompare(b.id))
  .map((d) => d.id);
const pageSize = 7;
const hasSort = (stage) => {
  if (!stage || typeof stage !== "object") return false;
  return stage.stage === "SORT" || stage.stage === "sort" || Object.values(stage).some(hasSort);
};
for (const collection of [...mixed, partitions.get("Rss")]) {
  const query = (where) => collection.find(where, projection).sort(order);
  const full = query(filter).toArray();
  check.deepEqual(
    Array.from(full, (d) => d.id),
    expected
  );
  const paged = [];
  let where = filter;
  while (paged.length <= expected.length) {
    const page = query(where).limit(pageSize).toArray();
    if (!page.length) break;
    paged.push(...page.map((d) => d.id));
    const last = page.at(-1);
    where = boundedPage(last);
  }
  check.deepEqual(paged, expected);
  const stats = query(filter).explain("executionStats").executionStats;
  const name = collection.getName();
  const storage = trial.runCommand({ collStats: name });
  check.equal(storage.ok, 1);
  const validation = trial.runCommand({ validate: name, full: true });
  check.equal(validation.valid, true);
  printjson({
    name,
    gatheringEntries: validation.keysPerIndex.gathering ?? 0,
    count: storage.count,
    returned: stats.nReturned,
    docs: stats.totalDocsExamined,
    keys: stats.totalKeysExamined,
    gatheringIndexBytes: storage.indexSizes.gathering ?? 0,
    blockingSort: hasSort(stats.executionStages),
  });
}

// A caller with just a public ID would have to search each partition or
// maintain a trusted global routing ledger. Compare result sets including misses.
for (const id of [rows[0].id, rows.at(1000).id, rows.at(1001).id, "absent"]) {
  const lookup = (collection) => collection.find({ id }, { _id: 0, id: 1, type: 1 }).toArray();
  const found = [...partitions.values()].flatMap(lookup);
  check.deepEqual(found, Array.from(lookup(ordinary)));
}
printjson({
  source: rows.length,
  matches: expected.length,
  pages: Math.ceil(expected.length / pageSize),
  unroutedProbes: partitions.size,
  mixedProbes: 1,
});

// The range on a multikey sort field caused a blocking sort. On the same
// partial index, compare normal range bounds with evaluating the timestamp
// and cursor after scanning the receiver and resource type in index order.
function boundedPage(last) {
  if (!last) return filter;
  return {
    ...filter,
    $or: [{ time: { $lt: last.time } }, { time: last.time, id: { $gt: last.id } }],
  };
}

function orderedPage(last) {
  const { time, $expr, ...equalities } = filter;
  const conditions = [...$expr.$and, { $gte: ["$time", time.$gte] }];
  if (last) {
    conditions.push({
      $or: [
        { $lt: ["$time", last.time] },
        { $and: [{ $eq: ["$time", last.time] }, { $gt: ["$id", { $literal: last.id }] }] },
      ],
    });
  }
  return { ...equalities, $expr: { $and: conditions } };
}

function orderedFirstPage(last) {
  return last ? boundedPage(last) : orderedPage();
}

for (const makePage of [boundedPage, orderedPage, orderedFirstPage]) {
  const results = [];
  const pages = [];
  let last;
  do {
    const query = () => partial.find(makePage(last), projection).sort(order).limit(pageSize);
    const stats = query().explain("executionStats").executionStats;
    const page = query().toArray();
    pages.push({ keys: stats.totalKeysExamined, sort: hasSort(stats.executionStages) });
    results.push(...page.map((row) => row.id));
    last = page.at(-1);
    if (page.length < pageSize) break;
  } while (results.length <= expected.length);
  check.deepEqual(results, expected);
  printjson({
    query: makePage.name,
    pages: pages.length,
    blockingSorts: pages.filter((page) => page.sort).length,
    firstPageKeys: pages[0].keys,
    lastPageKeys: pages.at(-1).keys,
    totalKeys: pages.reduce((sum, page) => sum + page.keys, 0),
  });
}
