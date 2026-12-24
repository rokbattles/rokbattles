# ROK Battles API

## MongoDB checkout diagnostics

For a short diagnostic run, start the API with
`RUST_LOG=rokbattles_api=info,axum=info,rokbattles_api::mongo_checkout=debug`.
The filter is read at startup. The default filter does not register the driver
callback.

Each checkout completion records its outcome (success or failure) and duration
in milliseconds, without the MongoDB address, connection ID, or command data.
The driver's checkout duration can include both waiting for an available
connection and establishing one. It does not include server selection or command
execution. It is not a per-request duration: a single request can use multiple
connections. Enable it briefly because each checkout produces one log entry.

## Local report limiter diagnostics

In a debug build, enable aggregate counters at startup with
`RUST_LOG=rokbattles_api::report_limits=debug`. Set `ROKBATTLES_REVISION` to
the full 40-digit Git commit hash at build time to label the run. The label
defaults to `unknown`. Release and server builds omit this instrumentation.

Each report budget (list or detail) tracks just its current UTC minute in
memory. The first request in a later minute logs the previous nonempty
bucket with the resolved limiter mode and revision. Idle buckets do not
flush on shutdown. Local mode counts every request as admitted. In Cloudflare
mode, admission is counted before the handler runs, and only an exhausted
budget counts as throttled. Invalid identities and unavailable decisions
are excluded. No route, report ID or client information enters the counters.
