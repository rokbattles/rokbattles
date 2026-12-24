# Do missing fields change gathering results?

Run `tools/mail-query-plans/run.sh` with Docker. The script runs only
synthetic data on MongoDB 9 in a disposable container with networking
disabled and no host mounts. No production schema, index or query changes.

The example lists a single receiver's Rss reports for resource type 4
after a given time. It models a paginated listing, separate from today's
resources aggregate. It projects only the public string ID and time.
The predicate requires the receiver, type, ID and timestamp to be scalars.
Resource type, amount and bonus must be numeric. Missing or null optional
crystals are accepted, as in the Rss extractor. A numeric string, array,
object or null in a required numeric field fails the predicate. In
particular, normal equality can match an array element. Checking the
aggregation type of the field prevents that from qualifying the row.

The expected IDs come from fixture construction. Each plan must match the
full sorted sequence and the concatenated seven-row pages. The cursor uses
descending time and ascending original string ID so timestamp ties cross
page boundaries safely. No hint is used. All input documents remain stored,
including malformed reports.

## MongoDB 9.0.9 local result

The mixed fixture contains 8,218 records. The Rss partition contains 538.
All five plans returned 96 matches in identical order over 14 pages.

| Layout                 | Gathering entries | Index allocation (bytes) | Keys examined | Docs examined |
| ---------------------- | ----------------: | -----------------------: | ------------: | ------------: |
| No gathering index     |                 0 |                        0 |             0 |         8,218 |
| Mixed ordinary         |             8,218 |                  163,840 |           114 |           114 |
| Mixed sparse           |             8,218 |                  163,840 |           114 |           114 |
| Mixed partial          |               536 |                   28,672 |           114 |           114 |
| Rss partition ordinary |               538 |                   28,672 |           114 |           114 |

The compound keys are receiver, resource type, descending time and ID.
An ordinary index includes missing values as null. This sparse compound
index still includes every fixture because all have an ID. The partial
index limits entries to Rss with an existing resource type. That filter
still admits explicit nulls and some malformed rows. The query supplies
the remaining checks. See the MongoDB guides on
[sparse indexes](https://www.mongodb.com/docs/manual/core/index-sparse/)
and [partial indexes](https://www.mongodb.com/docs/manual/core/index-partial/).

For this query prefer the partial index on a mixed collection or the
ordinary compound index on an existing Rss partition. All plans retained
a blocking sort with these array fixtures. Check real shapes for multiple
array-valued indexed paths in the same document before proposing a compound
index. Keep those records intact if an index proves unsuitable.

Splitting alone did not reduce keys examined here. A public ID lookup
without a known route needed three probes across the synthetic Rss, System
and Battle partitions to check for matches, compared with one in a mixed
collection. Partition-local uniqueness needs a separate global guarantee.
