#!/bin/sh
# The replica set exists only inside this network-isolated container.
set -eu
cd "$(dirname "$0")"
docker run --rm --network none --user mongodb --entrypoint bash -i mongo:9.0 -ec '
    export HOME=/tmp
    cat > /tmp/receipts.js
    mkdir /tmp/replica
    mongod --replSet receipts --bind_ip 127.0.0.1 --dbpath /tmp/replica --logpath /tmp/mongod.log --fork
    export MAIL_RECEIPT_DRILL=isolated
    exec mongosh --quiet --norc --nodb --file /tmp/receipts.js
' < receipts.js
