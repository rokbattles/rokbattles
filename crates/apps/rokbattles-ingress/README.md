# Desktop mail uploads

Send one or more files to `POST /v2/upload` as `multipart/form-data`. Repeat
the desktop client's `file` field in order. Each part needs an
`application/octet-stream` content type and a `Persistent.Mail.<numeric ID>`
filename matching its binary mail. Keep the usual `ROKBattles/<version>`
user agent.

## Content coding

Build the multipart body with raw binary files, then optionally compress the
**entire body**. Set one HTTP `Content-Encoding` to `gzip`, `br` or `identity`.
Omitting it means identity. Keep the original boundary in `Content-Type`.
A batch cannot have a `Content-Encoding` header on any part.

Existing single-file clients may still send an uncompressed multipart envelope
with no HTTP `Content-Encoding` and a single part labeled `gzip`, `br` or
`identity`. Ingress checks that there is exactly one file before decoding it.
Combining request and part encodings, repeating HTTP `Content-Encoding`, or
listing multiple codings returns HTTP 400.

`Accept-Encoding` independently selects one coding for the **whole JSON
response**, including errors. Without it, the response is uncompressed.
Ingress honors quality weights and wildcards, preferring Brotli, gzip, then
explicit identity on equal weights. Implicit identity is a fallback unless
excluded. If no representation is acceptable, ingress returns an empty 406
before writing. Responses include `Vary: Accept-Encoding`.

## Example

With standalone ingress running locally, run this from the repository root
using curl with Brotli support. It sends a gzip request and asks for a Brotli
response. The `--compressed` option lets curl decode the response.

```sh
{
  for file in samples/CarriageSentReport/Persistent.Mail.514413917806539823 \
              samples/CarriageSentReport/Persistent.Mail.78351364177661381616
  do
    printf '%s\r\n' '--mail-boundary'
    printf 'Content-Disposition: form-data; name="file"; filename="%s"\r\n' "${file##*/}"
    printf 'Content-Type: application/octet-stream\r\n\r\n'
    cat "$file"
    printf '\r\n'
  done
  printf '%s\r\n' '--mail-boundary--'
} | gzip -c | curl -sS --compressed 'http://127.0.0.1:8000/v2/upload' \
  -A 'ROKBattles/1.9.8' \
  -H 'Content-Type: multipart/form-data; boundary=mail-boundary' \
  -H 'Content-Encoding: gzip' -H 'Accept-Encoding: br' --data-binary @-
```

## Limits and failures

Two independent limits apply, each **25 MiB (26,214,400 bytes)**.

- The wire limit counts the complete HTTP body as received, after any HTTP
  transfer framing is removed. For gzip or Brotli this is the compressed size.
- The decoded limit counts the entire expanded multipart body, including
  boundaries, part headers, file bytes and any epilogue. Identity requests
  count that same body against both limits. For legacy compressed single
  parts, the wire limit covers the multipart envelope and the decoded limit
  covers the expanded file alone.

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
