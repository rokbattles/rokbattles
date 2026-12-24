# Desktop mail uploads

Send one or more files to `POST /v2/upload` as `multipart/form-data`. Repeat
the desktop client's `file` field in the intended order. Each part needs an
`application/octet-stream` content type and a `Persistent.Mail.<numeric ID>`
filename matching its binary mail. The existing filename suffix rules apply.

Set `Content-Encoding` on each part independently. Omit it for raw bytes or
use `identity`, `gzip` or `br`. Leave the outer multipart body uncompressed.
Keep the usual `ROKBattles/<version>` user agent.

## Example

With standalone ingress running locally, run from the repository root. This
sends a raw file followed by a gzip file with its original filename.

```sh
first=samples/CarriageSentReport/Persistent.Mail.514413917806539823
second=samples/CarriageSentReport/Persistent.Mail.78351364177661381616
gzip -c "$second" | curl -sS 'http://127.0.0.1:8000/v2/upload' \
  -A 'ROKBattles/1.9.8' \
  -F "file=@$first;type=application/octet-stream" \
  -F "file=@-;filename=${second##*/};type=application/octet-stream;headers=Content-Encoding: gzip"
```

## Limits and failures

Two independent limits apply, each **25 MiB (26,214,400 bytes)**.

- Count the full HTTP body, including part headers, boundaries, encoded data
  and any epilogue. Leave space for multipart framing when batching.
- Sum the file bytes after decompression, counting raw files at their actual
  size. The decoder gets only the remaining budget plus a one-byte size probe.

There is no separate file-count limit. Each file consumes multipart framing
even when empty. Ingress checks the entire envelope before writing, processes
files sequentially and returns one short status per position for a batch.
A bad envelope, filename, MIME type, unsupported or malformed compression,
or oversized wire body returns HTTP 400. Decoded overflow returns HTTP 413.
Neither case writes any files.

## Acknowledgements and retries

**One file** keeps the existing response. A new insert returns HTTP 201
with `{"status":"stored","mail_id":"514413917806539823","mail_type":"CarriageSentReport"}`.
A duplicate returns HTTP 200 with `"status":"skipped"` and the same ID and
type fields. Invalid data returns 400, unsupported mail types return 422,
and a database failure returns 500.

**Two or more files** return HTTP 200 with a status array in submission
order, for example `{"results":["stored","skipped"]}`. Check the array length
against the submitted file count and validate every status before marking
files complete. HTTP 200 alone does not acknowledge any file.

| Status | Client action |
| --- | --- |
| `stored` | Mark the newly inserted mail complete. |
| `skipped` | Mark the already stored ID complete. Its document stays unchanged. |
| `rejected` | Correct invalid mail before resubmitting. This includes empty files, unsupported mail types and ID mismatches. |
| `retry` | Keep the file pending and retry with backoff after a storage or internal error. |

Writes are independent. A later failure leaves earlier inserts intact. After
a lost or malformed acknowledgement, resending the same batch is safe. The
unique mail ID makes repeated inserts return `skipped`, including duplicates
within the same batch. A retry containing just one file uses the single-file
response. The authenticated relay has its own contract at `/v2/relay/upload`.
