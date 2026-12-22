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
