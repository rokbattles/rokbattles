# Direct mail rehearsal

From a clean checkout run `tools/rehearse-mail.sh`. The default is a dry
run over the repository binary samples. It opens no database. Use
`tools/rehearse-mail.sh --isolated` on Linux with Python 3, Git, tar and
Docker to exercise MongoDB 9. The Linux test binary must run in the image.
The container takes only the compiled test and the committed samples.
It has no external network, mounted volume, published port or database
URL option. It requires 2 GiB free for this small two-server drill.
All writes and test indexes disappear with the container.

## Contract

The destination is the entire decoded object. The reader uses the original
string `id`, `receiver`, `time`, `type`, `body` and other exact source
paths. MongoDB supplies a new private ObjectId. No application identity
or pagination token should depend on it. No envelope, blob, processing
state or migration metadata is added. Keep the collection private and
project only authorized fields for each query. Missing query fields alone
do not disqualify mail from storage.

The rehearsal uses the explicit `ROUTES` table in
`src/processing/tests/migration.rs`. Each exact source string maps to a
fixed namespace such as `Rss` to `raw_rss` and `System` to `raw_system`.
All System subtypes stay together. No case folding, processor classification
or interpolation of user data into collection names occurs.

Each source projection contains the fields read by the processor. Existing
verification checks zstd, original length and checksum before calling the
existing codec. Only object roots with a nonempty string ID matching
`mail.id` qualify. Fail closed on an existing root `_id`, unregistered type,
invalid envelope, integrity or decoding failure, input over 25 MiB, NUL in
a key, nesting beyond 100, integer overflow or a document above 16 MiB
including the generated ID. The original remains the recovery source.

Integers become Int64, floating-point numbers remain Double, strings stay
strings and nested documents and arrays retain literal keys and order.
The fidelity boundary is the codec's decoded JSON value. A duplicate key
or precision already lost before that value cannot be reconstructed or
detected here. Block real migration if the decoder cannot guarantee the
required input fidelity. Destination verification compares all BSON bytes
after removing only the generated ObjectId, detecting type, order and
duplicate-field differences.

## What the isolated drill proves

1. Seed a test copy of the processor input projection with a global unique
   `mail.id` index. Preflight every row. Each zstd destination also has a
   unique `id` index. The source is the only writer of new IDs in this model.
2. Scan source ObjectIds in ascending order. Read back and verify each insert
   before advancing the separate `progress` document. Interrupt after the
   third insert. Resume in a fresh process and accept an existing target
   only if it matches completely. A conflict halts without overwriting it.
3. Insert a late source row behind the cursor. Resuming alone misses it.
   Require full replay and per-route counts plus every document comparison.
   Check that duplicate public IDs fail even with different source ObjectIds.
4. Dump the source and restore it into a separate MongoDB process. Compare
   every restored record and rerun the original integrity checks. Inject
   malformed bytes and require the checkpoint to stay put. The external
   quarantine contains only a source reference and reason, never the payload.

## Before any real migration

- Inventory all source versions, exact labels and natural IDs on an authorized
  snapshot. Confirm a global uniqueness constraint or use a durable external
  ID-to-route ledger. Partition-local indexes alone cannot enforce global
  uniqueness after the switch. Resolve every quarantine entry and rerun.
- Restore a consistent backup independently before starting. Measure disk
  per node for the source, processed copies, new collections and indexes,
  backup, journals, replication history, working space and incoming traffic.
  Check free space throughout. Measure representative throughput including
  decode, writes, verification, retry and replication lag. Fixture timings
  do not predict a production completion time.
- Capture concurrent writes from a durable position before the scan, or
  pause writers. A source ObjectId checkpoint alone cannot cover late or
  updated records. Drain changes, briefly fence writes, reconcile all keys,
  counts and values, then compare authorized read results and pages on a
  sample of each route. This drill models immutable payloads and a single
  copier. Live change capture and write coordination remain separate work.
- Only switch traffic after reconciliation and a tested rollback path.
  During the rollback window keep the old source intact and retain a
  replayable record of any new uploads needed to restore the old path.
  Decoded JSON cannot reproduce original binary bytes. If rollback is
  needed, fence writes, replay and verify before returning traffic.
- Dropping the old source is a separate irreversible operation requiring
  explicit approval after final backup restore verification, reconciliation
  and expiry of the rollback window. There is no drop or cutover path here.
