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

| Path | Stored value |
| --- | --- |
| `mail.id`, `mail.receiver`, `mail.time` | String, player string, Int64 in source units |
| `mail.binary` | Generic BinData, zstd level 6 over the original file bytes |
| `metadata.checksum`, `metadata.size` | Lowercase SHA-256 hex and Int64 length of those bytes before compression |
| `metadata.algo`, `metadata.userAgent` | Compression name and upload agent |
| `_id`, `createdAt`, `updatedAt` | ObjectId and BSON dates |
| `status` | Initially pending for processable types, otherwise unprocessable |

The processor uses the status/updatedAt index for pending and reprocess.
Its projection includes the blob, algorithm, checksum, size, mail ID, status
and ObjectId. After verifying the source, it upserts into a per-type collection
keyed by `metadata.mail_id` with source checksum and size. Successful raw
updates set processedAt, updatedAt and status, guarded by source version and
queue state. A sibling field would be invisible to this projection.

## Full-root experiment

The census compares final raw envelopes and the same envelopes with a
top-level `decoded` document, including ObjectId, a fixed synthetic user agent
and successful status growth where applicable. It checks a BSON wire round
trip against the decoded value. It separately counts excluded samples
(including unsupported types, unsafe keys, excessive nesting, unsigned overflow
and conversion failures). Over-limit documents count toward the totals and
are flagged separately.

At b8e8cc4 the 160 samples used 10,834,140 original bytes and 959,752 compressed
bytes. All round-tripped. No document exceeded 16 MiB.

| Sample group | Count | Raw BSON bytes | With decoded root | Largest combined |
| --- | ---: | ---: | ---: | ---: |
| All | 160 | 1,016,484 | 10,201,639 | 3,819,332 |
| Battle | 55 | 846,004 | 9,539,730 | 3,819,332 |
| Rss | 6 | 5,234 | 9,547 | 1,653 |

These are logical bytes for the raw collection alone. They exclude processed
copies, indexes, disk compression, replication and write traffic. Sample mix
and sizes cannot establish a production bound.

Avoid materializing every field. The full root would make names, free text
and other unrelated data queryable. Prefer a versioned allowlist per use
case and keep IDs as strings. Reject unsupported shapes and budget the whole
document including future status updates before considering a candidate.
Keep blob-only records readable. Stopping this experiment simply means
omitting the ignored test. No writes, index changes or cleanup are needed.
