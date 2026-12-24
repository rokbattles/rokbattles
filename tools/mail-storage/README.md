# Synthetic gathering storage comparison

From the repository root run `tools/mail-storage/run.sh` with Docker and
the workspace Rust toolchain. No database URL or data file is accepted.
The runner generates 8,192 Rss mails for 32 receivers, round-trips each via
the existing codec and pairs the zstd-6 file envelope with the unchanged
decoded object in canonical Extended JSON. The Mongo 9 container has no
external network, host port or persistent mount. Exiting discards the run.

Each candidate is independent. The current layout combines source and rss.
The native variants contain the direct JSON roots only, with generated
ObjectIds, collection-level zstd and a unique string `id` index. The indexed
variant also has a partial receiver/time index for Rss queries. These
synthetic IDs are distinct. Live uniqueness is a separate precondition.

## One local run on MongoDB 9.0.9

| Collection                      | BSON bytes | Data allocation | Index allocation | Batch inserts (ms) |
| ------------------------------- | ---------: | --------------: | ---------------: | -----------------: |
| Source with compressed blob     |  6,201,821 |       4,222,976 |          262,144 |             157.96 |
| Processed RSS                   |  3,241,472 |       1,155,072 |          372,736 |             157.82 |
| Native                          |  4,552,192 |         335,872 |          208,896 |             185.08 |
| Native with receiver/time index |  4,552,192 |         335,872 |          372,736 |             184.16 |

The source status transition added 105 ms in one bulk update. Existing
storage needs two inserts and a status transition per new processable
mail. A direct write needs one insert. These times are client wall time
for batches of 512, excluding fixture preparation, with indexes in place.
The benchmark approximates processor inserts and status updates in bulk.
It excludes application CPU, per-record upserts and replication.

The governor/time projection returned 128 matching rows in all three
queries. Processed RSS and indexed native each examined 128 keys and 128
documents. Native without the receiver index scanned 8,192 documents.
The 15 warm reads had client medians of 35.98, 19.25 and 24.97 ms for
processed, indexed native and unindexed native respectively. Shell and
cache effects make timings noisy. Recheck execution stats on each run.

The collection stats follow fsync and exclude journal and temporary space.
Repeated keys, synthetic values and a single mail shape strongly favor
block compression. These allocations cannot extrapolate to a 40 GB mixed
dataset or validate a particular savings percentage. Rehearsal capacity
must cover both existing collections, the new data and indexes, backups,
journal growth, concurrent writes and working space during overlap.
