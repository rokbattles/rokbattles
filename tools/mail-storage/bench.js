// Run only via run.sh, inside a throwaway MongoDB container with no network.
if (process.env.SYNTHETIC_MAIL_BENCH !== "1") throw new Error("Use tools/mail-storage/run.sh");
const check = require("node:assert/strict");
const bench = connect("mongodb://127.0.0.1:27017/mail_benchmark");
assert(bench.version().startsWith("9."));
check.equal(bench.getCollectionNames().length, 0);

const count = 8192;
const start = 1770000000000000;
const receivers = 32;
const now = new Date(start / 1000);
const end = new Date(now.getTime() + 1000);
const raw = [];
const native = [];
const processed = [];
const lines = require("node:fs").readFileSync("/tmp/pairs.jsonl", "utf8").trim().split("\n");
check.equal(lines.length, count);
for (const line of lines) {
  const { source, native: root } = EJSON.parse(line, { relaxed: false });
  const { id, receiver, time } = root;
  const { checksum, size } = source.metadata;
  const content = root.body.content;
  raw.push(source);
  native.push(root);
  processed.push({
    metadata: {
      mail_id: id,
      mail_receiver: receiver,
      mail_time: time,
      server_id: root.serverId,
      source_checksum: checksum,
      source_size: size,
    },
    rss: {
      rss_type: content.ResType,
      rss_value: content.ResValue,
      rss_bonus: content.talentAdd,
      crystals_gain: content.ResCollectCrystal,
      level: content.Level,
      pos: { x: content.Pos.X, y: content.Pos.Y },
      time: content.Time,
    },
  });
}

function timed(action) {
  const before = performance.now();
  action();
  return Number((performance.now() - before).toFixed(2));
}

function write(collection, rows) {
  const insertMs = timed(() => {
    for (let i = 0; i < count; i += 512) {
      assert(collection.insertMany(rows.slice(i, i + 512).map((row) => ({ ...row }))).acknowledged);
    }
  });
  check.equal(collection.countDocuments({}), count);
  return insertMs;
}

function nativeCollection(name) {
  check.equal(
    bench.runCommand({
      create: name,
      storageEngine: { wiredTiger: { configString: "block_compressor=zstd" } },
    }).ok,
    1
  );
  const collection = bench.getCollection(name);
  collection.createIndex({ id: 1 }, { unique: true });
  return collection;
}
const source = bench.getCollection("source");
source.createIndex({ "mail.id": 1 }, { unique: true });
source.createIndex({ status: 1, updatedAt: 1 });
const projected = nativeCollection("native");
const indexed = nativeCollection("indexed");
indexed.createIndex({ receiver: 1, time: -1 }, { partialFilterExpression: { type: "Rss" } });
const rss = bench.getCollection("rss");
rss.createIndex({ "metadata.mail_id": 1 }, { unique: true });
rss.createIndex({ "metadata.mail_receiver": 1, "metadata.mail_time": -1 });

printjson({
  version: bench.version(),
  count,
  insertMs: {
    source: write(source, raw),
    native: write(projected, native),
    indexed: write(indexed, native),
    rss: write(rss, processed),
  },
});

// Raw-only queue transition in the existing split layout.
const updateMs = timed(() => {
  const result = source.updateMany(
    { status: "pending" },
    {
      $set: { status: "processed", processedAt: end, updatedAt: end },
    }
  );
  check.equal(result.modifiedCount, count);
});
printjson({ updateMs });
check.equal(bench.adminCommand({ fsync: 1 }).ok, 1);
for (const collection of [source, projected, indexed, rss]) {
  const name = collection.getName();
  const stats = bench.runCommand({ collStats: name });
  check.equal(stats.ok, 1);
  if (collection === projected || collection === indexed) {
    check.match(stats.wiredTiger.creationString, /block_compressor=zstd/);
  }
  printjson({
    name,
    count: stats.count,
    bson: stats.size,
    storage: stats.storageSize,
    indexes: stats.totalIndexSize,
    total: stats.storageSize + stats.totalIndexSize,
  });
}

for (const collection of [projected, indexed]) {
  const sample = collection.findOne({ id: native[0].id }, { _id: 0 });
  check.equal(sample.id, native[0].id);
  check.deepEqual(Object.keys(sample).sort(), Object.keys(native[0]).sort());
}
const range = { $gte: Long.fromNumber(start + (count / 2) * 1000000) };
function read(collection, filter, projection, extract) {
  const query = () => collection.find(filter, projection);
  const plan = query().explain("executionStats").executionStats;
  const rows = query().toArray();
  check.equal(rows.length, count / (2 * receivers));
  const timings = Array.from({ length: 15 }, () => timed(() => query().toArray()));
  timings.sort((a, b) => a - b);
  printjson({
    name: collection.getName(),
    returned: rows.length,
    docs: plan.totalDocsExamined,
    keys: plan.totalKeysExamined,
    medianMs: timings[7],
  });
  return rows.map((row) => extract(row).map(String).join(",")).sort();
}

// Equality and range predicates can match array elements. Validate the
// scalar shape as well. Missing or null crystals mean zero in the RSS reader.
function validShape(receiver, time, required, optional) {
  const numeric = ["int", "long", "double"];
  const typeOf = (field) => ({ $type: `$${field}` });
  return {
    $and: [
      { $eq: [typeOf(receiver), "string"] },
      { $in: [typeOf(time), ["int", "long"]] },
      ...required.map((field) => ({ $in: [typeOf(field), numeric] })),
      { $in: [typeOf(optional), [...numeric, "null", "missing"]] },
    ],
  };
}

const expected = read(
  rss,
  {
    "metadata.mail_receiver": "player_7",
    "metadata.mail_time": range,
    $expr: validShape(
      "metadata.mail_receiver",
      "metadata.mail_time",
      ["rss.rss_type", "rss.rss_value", "rss.rss_bonus"],
      "rss.crystals_gain"
    ),
  },
  {
    _id: 0,
    "metadata.mail_time": 1,
    "rss.rss_type": 1,
    "rss.rss_value": 1,
    "rss.rss_bonus": 1,
    "rss.crystals_gain": 1,
  },
  ({ metadata, rss }) => [
    metadata.mail_time,
    rss.rss_type,
    rss.rss_value,
    rss.rss_bonus,
    rss.crystals_gain,
  ]
);

for (const collection of [projected, indexed]) {
  const actual = read(
    collection,
    {
      receiver: "player_7",
      time: range,
      type: "Rss",
      $expr: {
        $and: [
          { $eq: [{ $type: "$type" }, "string"] },
          validShape(
            "receiver",
            "time",
            ["body.content.ResType", "body.content.ResValue", "body.content.talentAdd"],
            "body.content.ResCollectCrystal"
          ),
        ],
      },
    },
    {
      _id: 0,
      time: 1,
      "body.content.ResType": 1,
      "body.content.ResValue": 1,
      "body.content.talentAdd": 1,
      "body.content.ResCollectCrystal": 1,
    },
    (mail) => {
      const values = mail.body.content;
      return [
        mail.time,
        values.ResType,
        values.ResValue,
        values.talentAdd,
        values.ResCollectCrystal,
      ];
    }
  );
  check.deepEqual(actual, expected);
}
print("Matched both projections to processed rows.");
