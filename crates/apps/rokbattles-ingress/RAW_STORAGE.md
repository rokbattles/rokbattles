# Raw mail storage budget

Run the offline census from a clean checkout with only repository fixtures in
`samples`. It uses the existing sample walker (skipping `game`), codec, registry,
metadata validator and document builder. It opens no database and reports
aggregate counts and lengths only.

```sh
cargo test --locked -p rokbattles-ingress raw_bson_census -- --ignored --nocapture
```

## Baseline

Both direct and reconstructed uploads reach `mail::store`. Existing IDs are
skipped. The unique string `mail.id` index on `g_rok_mails` also handles races.
One accepted mail produces one document with these fields.

| Path                                    | Stored value                                                             |
| --------------------------------------- | ------------------------------------------------------------------------ |
| `mail.id`, `mail.receiver`, `mail.time` | String, player string, Int64 in source units                             |
| `mail.binary`                           | Generic BinData, zstd level 6 over the original file bytes               |
| `metadata.checksum`, `metadata.size`    | Lowercase SHA-256 hex and Int64 length of those bytes before compression |
| `metadata.algo`, `metadata.userAgent`   | Compression name and upload agent                                        |
| `_id`, `createdAt`, `updatedAt`         | ObjectId and BSON dates                                                  |
| `status`                                | Initially pending for processable types, otherwise unprocessable         |

The processor uses the status/updatedAt index for pending and reprocess.
Its projection includes the blob, algorithm, checksum, size, mail ID, status
and ObjectId. After verifying the source, it upserts into a per-type collection
keyed by `metadata.mail_id` with source checksum and size. Successful raw
updates set processedAt, updatedAt and status, guarded by source version and
queue state.

## Direct BSON in a separate collection

The target is the decoded JSON object itself. For example the resource value
is at `body.content.ResValue` and the public identifier stays at `id`.
MongoDB supplies its own internal `_id`. Keep migration state outside this
collection. The target contains no added wrapper, source metadata or blob.

The census compares existing final envelopes (fixed user agent, generated
ObjectId, successful status growth where applicable) with BSON encoded from
the decoded root plus the size of a generated ObjectId element. It checks
decoded value parity through a wire round trip, distinct string IDs, nesting
and integer bounds. It counts exclusions and flags oversized documents
separately. An exclusion or oversized document blocks a lossless migration.

At b8e8cc4 all 160 samples had unique nonempty string IDs and round-tripped.
The 10,834,140 original bytes occupied 959,752 bytes after zstd compression
of each file. No individual document exceeded 16 MiB.

| Sample group | Count | Current BSON bytes | Direct BSON bytes | Largest direct |
| ------------ | ----: | -----------------: | ----------------: | -------------: |
| All          |   160 |          1,016,484 |         9,186,435 |      3,517,512 |
| Battle       |    55 |            846,004 |         8,694,166 |      3,517,512 |
| Rss          |     6 |              5,234 |             4,361 |            765 |

These logical sizes exclude processed copies, indexes, WiredTiger compression,
replication and write traffic. They cannot predict the disk footprint with
collection-level zstd or establish uniqueness across the actual dataset.
Keep the original collection through reconciliation and rollback. Protect
the new collection as sensitive and authorize and project reads narrowly.
The census itself makes no database changes.

## Observed discriminator

The exact string at `type` has 11 distinct values in these fixtures. Battle
(55) and BarCanyonKillBoss (41) account for 60% of rows. System (21) and
Alliance (14) each span several processor categories. DuelBattle2 and
EventMemberLootReport have eight each, Rss six, ScoutReport,
CarriageSentReport and KillEliteBarReport two each, and GhostCavKillBar one.
No unknowns were observed. The census uses a case-sensitive allowlist so
future unexpected values are counted without being logged.

With one collection per exact label, a governor resources read can target
Rss alone. A global lookup by public ID would require up to 11 probes here
unless a trusted routing ledger exists. Separate unique indexes cannot
enforce cross-collection uniqueness. Confirm the distribution and query
plans on a representative snapshot before choosing a layout.
