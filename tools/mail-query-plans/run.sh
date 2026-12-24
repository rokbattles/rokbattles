#!/bin/sh
set -eu
cd "$(dirname "$0")"
docker run --rm --network none --user mongodb --entrypoint bash -i mongo:9.0 -ec '
    export HOME=/tmp
    cat > /tmp/plans.js
    mkdir /tmp/plans
    mongod --bind_ip 127.0.0.1 --dbpath /tmp/plans --logpath /tmp/mongod.log --fork
    export MAIL_QUERY_DRILL=isolated
    exec mongosh --quiet --norc --nodb --file /tmp/plans.js
' < plans.js
