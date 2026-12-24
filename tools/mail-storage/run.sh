#!/usr/bin/env bash
# No host port, credentials, persistent volume or database address.
set -euo pipefail
cd "$(dirname "$0")/../.."

cargo run --quiet --locked -p rokbattles-ingress --example synthetic_rss |
  docker run --rm --network none --user mongodb --entrypoint bash -i \
    --env "BENCH_SCRIPT=$(cat tools/mail-storage/bench.js)" mongo:9.0 -ec '
    export HOME=/tmp
    cat > /tmp/pairs.jsonl
    printf "%s\n" "$BENCH_SCRIPT" > /tmp/bench.js
    mkdir /tmp/benchmark
    mongod --bind_ip 127.0.0.1 --dbpath /tmp/benchmark --logpath /tmp/mongod.log --fork
    export SYNTHETIC_MAIL_BENCH=1
    exec mongosh --quiet --norc --nodb --file /tmp/bench.js
'
