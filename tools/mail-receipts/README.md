# One public mail ID across partitions

Run `tools/mail-receipts/run.sh` with Docker. It starts an isolated, disposable
single-member MongoDB 9 replica set, without a host port, volume, database
argument or file input beyond the script. Only synthetic records are used.
No secondary indexes are installed.

The experiment uses a separate receipt per original string ID. Its only
fields are `_id` (the public string, retaining leading zeros) and a route
from a fixed allowlist. A transaction inserts the receipt and the complete
decoded root in the chosen collection. The root gets its own generated
MongoDB ObjectId. A replay must agree on route, cardinality and content.
Any writer that bypasses this protocol breaks the guarantee.

## Local results on MongoDB 9.0.9

- Aborting a staged write left both collections empty.
- Concurrent Rss and Battle transactions claimed the same ID. The second
  encountered write conflict 112. The first committed. Replaying after
  discarding that acknowledgement returned the existing row.
- A mismatched route, changed content and unknown type all failed. A second
  independent mail succeeded, leaving two receipts and two documents.
- Injecting faults outside the protocol yielded one missing target, one
  unclaimed row, one misrouted row and one duplicate. Further conflicting
  deliveries stopped without changing these counts.

## Boundaries

This is a consistency experiment. It uses tiny fixtures, a single replica
and conservative checks across every partition. A transaction and a receipt
per mail add write cost. Compare those costs with one globally unique
collection on representative traffic before choosing. Plan a separate
approach to routing or validation at scale.

The replay comparison uses canonical Extended JSON for these simple fixture
values. Use exact BSON comparison for general payloads. The drill simulates
a lost acknowledgement after a known commit. It does not implement network
failover or a production retry loop. A real deployment needs transactional
support, a common writer protocol and verified handling of unknown commit
outcomes. Back up and reconcile the routing ledger and data together.
