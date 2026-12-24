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

## Sorting and page depth

On the same partial index, run explain for each seven-row page. The first
variant expresses the date window and continuation as ordinary range
bounds. The second keeps the equality predicates and moves the date and
cursor comparisons into the scalar checks under `$expr`. This allowed an
ordered scan with unbounded time and ID index ranges in this fixture.
The third uses that scan on page one and ordinary bounds thereafter.

| Predicate          | Blocking sorts | First page keys | Last page keys | All keys |
| ------------------ | -------------: | --------------: | -------------: | -------: |
| Range              |             14 |             114 |              8 |      764 |
| Ordered scan       |              0 |              24 |            117 |      975 |
| Ordered first page |             13 |              24 |              8 |      674 |

Each variant returned the same 96 IDs across 14 pages, including ties.
A valid report one timestamp unit before the lower bound stayed excluded.
Prefer the ordered first page for further measurement. The ordered scan
revisited earlier keys on later pages. Removing every sort increased
total work by this metric. Results depend on key distribution, multikey
paths, page depth and planner version. This experiment installs no
additional index beyond the original isolated candidates.
