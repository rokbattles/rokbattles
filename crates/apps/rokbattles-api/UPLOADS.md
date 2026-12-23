# Moving mail uploads to the API

Both binaries use the same Axum handlers, codec, registry, reconstructor and
MongoDB storage. The API leaves the routes absent unless `UPLOAD_ARTIFACT_PATH`
is set. No client release or public URL change is needed.

| Existing ingress path   | Caller and contract                                                                                                                                                                                                                                                                                                              |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| POST `/v2/upload`       | Desktop watcher sends a binary multipart file with a matching numeric filename ID. Identity, gzip and Brotli apply to the part. The client checks the ID and expects 201 stored or 200 skipped.                                                                                                                                  |
| POST `/v2/relay/upload` | NAT gateway spool uses the shared gateway uploader. Preserve bearer authorization, optional server/player context and up to 512 raw mail fields. HTTP 200 returns ordered stored/skipped/rejected results. Even rejected entries count as acknowledged. Failed requests and invalid acknowledgements retain the batch for retry. |

Both routes check the ROKBattles user-agent format. This does not authenticate
a device. Legacy direct uploads have no application token. Retain any device
checks, quotas and other controls applied upstream. Never turn a batch storage
failure into an unconditional success at the proxy. Inspect individual results
during verification, including rejections on database errors.

## Mapping checklist and rollout

1. Keep the current ingress running. First ship the API with uploads disabled.
   Confirm ordinary API health and auth behavior. Confirm both upload paths are
   inaccessible via the public API host and direct origin.
2. In isolation, compare the API and ingress `MONGODB_URI` targets, default
   database, credentials/permissions, read preference, acknowledged write
   concern, journaling and pool budgets. Stop if they differ in a way that
   changes storage guarantees. Enabling uploads opens a separate pool using
   the API URI and requires the unique `g_rok_mails.mail.id` index before bind.
   The processor continues reading the same immutable documents. No backfill.
3. Mount the matching protocol descriptor read-only for UID 10001. Set
   `UPLOAD_ARTIFACT_PATH` to its container path, supply the existing gateway
   `RELAY_TOKEN` and provision a distinct random `UPLOAD_ORIGIN_TOKEN` (e.g.
   32 random bytes encoded in hex). Keep both in secret storage. Missing or
   invalid configuration after opt-in fails startup. Check each canary instance.
4. Restrict origin connectivity to trusted proxies. On the existing ingress
   host, map only the two exact POST paths to the API listener. Preserve paths,
   multipart boundaries, part headers, user-agent and Authorization. Strip all
   inbound `X-Upload-Origin` values and inject exactly one matching credential
   on this private hop only. Never inject on the API hostname. Protect the hop
   with authenticated transport. Keep credentials, headers, bodies, query
   strings and raw error responses out of logs and traces.
5. Keep existing edge quotas, WAF and request buffering policies. In
   `RATE_LIMIT_MODE=cloudflare` require the trusted edge to overwrite
   `CF-Connecting-IP` with one valid client IP. Never fall back to forwarded
   lists. Local mode still requires the origin credential. Neither mode adds
   a per-IP quota. Verify external controls before moving traffic.
6. Verify the 25 MiB multipart and direct decoded limits. Oversized multipart
   reads can return 400, while oversized direct expansion returns 413. Allow
   for a 60 s multipart deadline and 90 s response budget. The gateway itself
   times out at 60 s. Four concurrent uploads per API process share admission.
   Saturation and deadlines return retryable 503. Timed-out work may still
   commit and holds its slot until finished. Budget for decode expansion,
   CPU, pool capacity and client retries before increasing traffic.
7. Exercise both paths with synthetic canary data, including bad bearer,
   missing/duplicate origin and IP headers, duplicates and mixed batches.
   Verify direct-origin denial, immutable bytes, processor pickup, retry
   queues, API latency, memory, 403/503 rates and redacted Mongo errors.
   Keep health probes separate. API `/health` returns JSON while legacy
   ingress returns an empty 200. Allow 95 s to drain on TERM/INT plus up to
   10 s for runtime shutdown. Route traffic gradually only after validation.

## Local verification

Use a clean checkout without an API `.env`, Python 3.11+ with PyMongo 4,
and `mongod` on PATH. The smoke test starts disposable processes on loopback
and generates a minimal descriptor and credentials. It checks origin rejection,
compressed direct upload, duplicate acknowledgement, mixed relay results,
the stored checksum and the unique index.

```sh
cargo build --locked -p rokbattles-api
python3 -B crates/apps/rokbattles-api/benches/uploads.py target/debug/rokbattles-api
```

For image acceptance, run as UID 10001 with and without the read-only mount.
Check that an enabled instance cannot start with missing prerequisites. During
a partial multipart POST, send SIGTERM, wait 13 seconds and finish the body.
Require a stored acknowledgement and clean exit. Repeat the same request on
the other service against the same disposable database and require a skipped
acknowledgement and exactly one unchanged record.

## Rollback

On acknowledgement drift, elevated rejects, backlog or API pressure, route
both paths back to the warm legacy service and remove the private header
injection. Drain API uploads before removing the opt-in settings and mount.
Keep the unique index and stored documents. Retry uncertain acknowledgements
through the usual client queues. Replaying an ID skips an existing document.
