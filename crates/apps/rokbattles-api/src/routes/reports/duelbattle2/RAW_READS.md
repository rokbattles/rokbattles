# Reading duel detail from native mail

The local test in `raw_shadow.rs` compares the existing private route with an
in-process candidate. Neither the candidate nor its collection exists in the
API binary. Start a disposable MongoDB with WiredTiger on loopback port 27047
and run from the repository root.

```sh
DUEL_READS=1500 cargo test --locked --release -p rokbattles-api --lib raw_shadow -- --include-ignored --nocapture
```

## Source contract

The only allowed source type here is the exact string `DuelBattle2`. Its
fixed test namespace is `synthetic_duel_battle_2`. Use an explicit table of
reviewed names for additional partitions. Keep `System` and `Alliance` as
original types even when several processors consume them. Quarantine unknown
or invalid routing decisions outside the destination. Never derive a namespace
by interpolating a field from a message.

The destination contains the decoded object unchanged. MongoDB supplies
`_id`, which is excluded on reads. A nested `_id` remains part of the object.
The synthetic fixture checks codec parity, BSON size including the generated
ID, and a database round trip. Its unique string `id` index covers this fixture
only. The 160 checked-in source JSON files contain 11 distinct type strings
and 160 distinct string IDs. All eight duel files have integer attack team IDs.
These observations cannot establish uniqueness or type coverage for a backfill.

Before migrating, verify the natural key across **all** current sources and
concurrent uploads, including cross-partition duplicates. Otherwise require an
external idempotency ledger with atomic reconciliation and restart tests.
Keep receipts, checkpoints and errors outside the mail. Stop on duplicate
keys, existing root `_id`, non-object roots, overflow, or any change in JSON
fields, scalar types or values. Read eligibility is a separate decision. A
representable message that lacks a query field still belongs in its partition.

## Read and cutover checks

- The site hook `use-olympian-arena-duel.ts` chooses the public or personal
  URL. The personal route checks `AccountAccess` and the current governor
  claim before querying the receiver. App access additionally requires
  `governor.data:read` and the consented membership for a shared governor.
  The private response is `no-store`. Only the existing detail mapper builds
  the JSON. Team ID selects the duel, and each round keeps its own mail ID.
- The candidate reads one partition ordered by `time`, then `id`. The existing
  detail route sorts only by time. Agree on tie handling before cutover.
  Detail has no public paging parameters. The internal test walks a tied
  boundary with both keys under three index configurations. Required scalar
  types are checked in the filter because equality alone also matches arrays.
- The list groups by team and pages by **latest** round time while displaying
  the first round time. Commander and player matching, receiver scope on both
  sides of the lookup, map snapshots and 25-row pages with one lookahead all
  need separate parity tests. Current timestamp-only cursors can skip ties.
- Public detail is cacheable for 30 days. A later round changes the same team
  URL. Plan invalidation for new or corrected rounds and never share cached
  public responses with private reads.
- Compare full response bytes, errors, CPU, tail latency and database load
  under realistic concurrency before enabling a reader. Bound CPU work first.
  This test runs the synchronous four-section extractor for each round. It
  moves that work onto every request and measures no write-side savings.
- Reconcile all source records and changes during backfill, verify rollback,
  and switch readers independently. Keep the old reader during validation.
  The intended final source is native BSON alone. No migration, retention
  change or cleanup is performed here.

## Other dependencies on processed mail

| Consumer | Contract to preserve |
| --- | --- |
| Battle list and detail, overlays, pairings and bind discovery | String mail IDs, test-report exclusions, receiver checks, deduplication before paging, role and commander filters |
| Governor Ark history and match detail | Two result shapes in `Alliance`, a 60-second matching window, and `Battle` for report scope |
| Resources, carriage and personal loot | Receiver and time bounds, mixed timestamp units, participant checks and System subtype selection |
| KDMT and PK exports | KDMT checks Battle membership for other feeds and pages by processed ObjectId. PK uses ObjectId to break time ties. Plan independent cursor compatibility without relying on destination ObjectIds. |
| Scheduled jobs | Battle-derived bind refresh every 30 minutes, loot, pairings and DRASTC precomputation every eight hours. Reconcile aggregate output before retiring any input. |

The registry dispatches 14 processors. The SDK uses extractor section names for
duplicate detection, error attribution and the serialized output keys. Both
the worker and mail CLI use registry dispatch. A missing API reader alone is
insufficient grounds to remove a processor or rename a section.
