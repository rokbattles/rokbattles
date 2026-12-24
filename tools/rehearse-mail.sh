#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

case "${1:---dry-run}" in
  --dry-run)
    exec cargo test --locked -p rokbattles-processor --bin rokbattles-processor \
      processing::tests::migration::dry_run -- --ignored --exact --nocapture ;;
  --isolated) ;;
  *) echo 'Expected --dry-run or --isolated' >&2; exit 2 ;;
esac

binary=$(cargo test --locked -p rokbattles-processor --bin rokbattles-processor \
  --no-run --message-format=json | python3 -c '
import json, sys
[binary] = [r["executable"] for r in map(json.loads, sys.stdin) if r.get("executable")]
print(binary)')
{
  tar -C "$(dirname "$binary")" -cf - "$(basename "$binary")"
  git archive HEAD samples
} | docker run --network none --rm --user mongodb --entrypoint bash -i mongo:9.0 -ec '
    cd /tmp
    export HOME=/tmp MAIL_DRILL=isolated
    tar --ignore-zeros -xf -
    # Conservative floor for two small WiredTiger instances and the fixture archive.
    test "$(df -Pk . | tail -1 | awk "{print \$4}")" -ge 2097152
    for port in 27017 27018; do
      mkdir "$port"
      mongod --fork --bind_ip 127.0.0.1 --port "$port" --dbpath "$port" --logpath "$port.log"
    done
    run_phase() {
      DRILL_PHASE="$1" ./rokbattles_processor-* --ignored --exact \
        processing::tests::migration::drill::rehearsal --nocapture
    }
    run_phase seed
    run_phase resume
    mongodump --quiet --db mail_drill --collection source --archive=/tmp/source.archive
    mongorestore --quiet --port 27018 --archive=/tmp/source.archive
    run_phase restore
'
