//! Stop accepting requests on termination and bound the time spent draining.

use std::{io, sync::Arc, time::Duration};

use axum::Router;
use tokio::{net::TcpListener, sync::Notify, time::timeout};
use tracing::{info, warn};

// Allow a ten-second browser check or five-second forward to finish. A slow
// HTTP upload or reader must not hold the process open indefinitely.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(12);

pub(super) async fn serve(listener: TcpListener, app: Router) -> io::Result<()> {
    serve_until(listener, app, shutdown_signal(), DRAIN_TIMEOUT).await
}

async fn serve_until(
    listener: TcpListener,
    app: Router,
    signal: impl Future<Output = io::Result<()>>,
    drain_timeout: Duration,
) -> io::Result<()> {
    let stop = Arc::new(Notify::new());
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(Arc::clone(&stop).notified_owned())
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => return result,
        result = signal => result?,
    }

    info!("stopping DNS listener and draining active requests");
    stop.notify_one();
    match timeout(drain_timeout, server).await {
        Ok(result) => result,
        Err(_) => {
            warn!("DNS shutdown deadline reached with requests still active");
            Ok(())
        }
    }
}

#[cfg(unix)]
async fn shutdown_signal() -> io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut terminate = signal(SignalKind::terminate())?;
    tokio::select! {
        _ = terminate.recv() => Ok(()),
        result = tokio::signal::ctrl_c() => result,
    }
}

#[cfg(not(unix))]
async fn shutdown_signal() -> io::Result<()> {
    tokio::signal::ctrl_c().await
}

#[cfg(test)]
mod tests {
    use axum::routing::get;

    use super::*;

    async fn drain(stall: bool) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind test listener");
        let address = listener.local_addr().expect("test listener address");
        let started = Arc::new(Notify::new());
        let signal = Arc::clone(&started);
        let app = Router::new().route(
            "/",
            get(move || async move {
                started.notify_one();
                if stall {
                    std::future::pending::<()>().await;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
                "done"
            }),
        );
        let server = serve_until(
            listener,
            app,
            async move {
                signal.notified().await;
                Ok(())
            },
            Duration::from_millis(250),
        );
        let client = reqwest::Client::builder().no_proxy().build().expect("test client");
        let request = tokio::spawn(client.get(format!("http://{address}/")).send());
        let start = tokio::time::Instant::now();
        timeout(Duration::from_secs(2), server)
            .await
            .expect("shutdown should be bounded")
            .expect("server should stop");
        if stall {
            assert!(start.elapsed() >= Duration::from_millis(250));
            request.abort();
        } else {
            let response = timeout(Duration::from_secs(1), request)
                .await
                .expect("response should arrive")
                .expect("client should join")
                .expect("request should succeed");
            assert_eq!(response.status(), reqwest::StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn active_request_should_finish_during_shutdown() {
        drain(false).await;
    }

    #[tokio::test]
    async fn stalled_request_should_not_block_shutdown() {
        drain(true).await;
    }
}
