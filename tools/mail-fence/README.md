# Bounded reconciliation under a writer fence

Run `node --test tools/mail-fence/reconcile.test.mjs` from the repository
root. This deterministic rehearsal uses only in-memory metadata. It accepts
no database connection or mail files and cannot change traffic or storage.

A source scan key determines traversal order. The public ID identifies one
mail across routes. The journal sequence identifies a committed upload.
These orderings can differ. A late insertion at key 15 behind a saved key
30 is invisible to an ordinary resume even though the journal advanced.

The model assumes an insert-only source and a coordinator that can stop and
drain all writers. It checks the same fence epoch and journal position
before and after both full scans. Reacquiring the fence must change its
epoch. The first scan stages missing receipts in memory, including keys
before the checkpoint. The second checks each ID, route and version against
the staged inventory and a separately reconstructed rollback inventory.
Duplicate IDs, changed versions, surplus rows, a gap after the restored
backup or a missing original block the handoff. The row budget bounds both
passes and the model never retries indefinitely.

The tests vary the late key across all four insertion positions around
three initial records. They also change the epoch at each of five boundaries
in each pass and exercise a same-count replacement and an endless iterator.

## What still needs a real coordinator

The returned replay list is a proposed repair set. No repair is executed.
The synthetic versions stand for verified payload identities. A real
rehearsal must independently reread every repaired target, compare exact
BSON, and verify the original bytes recovered from backup and journal.
A successful result is valid only while the same fence remains held.
The coordinator must atomically check its epoch at handoff and keep a
durable rollback record for new uploads during the rollback window.
Two matching scans alone cannot establish that writers stopped.
