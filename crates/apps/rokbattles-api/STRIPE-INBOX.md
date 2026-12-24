# Pro webhook inbox experiment

Only the Rust test router mounts `POST /v1/billing/webhook`. No environment variables, account setup or deployed routes. Run `cargo test -p rokbattles-api --lib stripe_webhook`. With a disposable mongod bound to 127.0.0.1 port 37018 append `-- --include-ignored` to exercise concurrent delivery and completed-job replay. The test creates and drops a randomly named fixture database.

Follow [Stripe's webhook guide](https://docs.stripe.com/webhooks) for snapshot delivery and [subscription event guidance](https://docs.stripe.com/billing/subscriptions/webhooks). The receiver accepts only single-account test events. It uses ring to verify v1 signatures on the original bytes within five minutes of server time. Reject invalid requests uniformly. Keep clocks synchronized. Supply an endpoint-specific signing key from protected storage before any future connection. Never log headers, raw events, or database command data.

## Durable handoff

The standalone MongoDB collection `stripeEvents` uses the event ID as its only unique index. Each document contains `kind`, `attempts` and either `customer` or `charge`. A BSON date in `nextAttempt` marks work due at or after that instant. Jobs missing a reference are parked for review. Unknown event families are acknowledged and discarded. Only verified, persisted or already recorded supported events get a successful response. Transient database failures return 503 for redelivery.

Treat events solely as wake-ups. A worker must retrieve current provider state before granting anything, claim due jobs atomically, and unset `nextAttempt` after success. Retain the event ID across retries and manual replay. Before launch provision majority writes and a due-time index, establish retention and recovery procedures, monitor backlog and parked jobs, verify endpoint version and payload limits, and exercise key rotation and replay in an authorized isolated environment.
