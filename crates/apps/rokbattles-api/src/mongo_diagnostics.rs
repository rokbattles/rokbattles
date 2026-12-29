//! Opt-in timing of connection checkout separately from command execution.

use mongodb::{
    event::{EventHandler, cmap::CmapEvent},
    options::ClientOptions,
};

const LOG_TARGET: &str = "rokbattles_api::mongo_checkout";

pub(crate) fn configure(options: &mut ClientOptions) {
    // Check once at startup: the API has no live filter reload. At the default
    // INFO level the driver need not dispatch any checkout events to the API.
    if tracing::enabled!(target: LOG_TARGET, tracing::Level::DEBUG) {
        options.cmap_event_handler = Some(EventHandler::callback(observe_checkout));
    }
}

fn observe_checkout(event: CmapEvent) {
    let (outcome, duration) = match event {
        CmapEvent::ConnectionCheckedOut(event) => ("success", event.duration),
        CmapEvent::ConnectionCheckoutFailed(event) => ("failure", event.duration),
        _ => return,
    };

    // Do not record the raw event, which includes an address and identifiers.
    tracing::debug!(
        target: LOG_TARGET,
        outcome,
        duration_ms = duration.as_secs_f64() * 1_000.0,
        "MongoDB connection checkout completed"
    );
}
