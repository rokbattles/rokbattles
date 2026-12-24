#![forbid(unsafe_code)]

mod shutdown;

#[cfg(all(target_os = "linux", target_env = "musl"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{path::PathBuf, process::ExitCode};

use rokbattles_dns_resolver::{
    CLOUDFLARE_DOH_FALLBACK_URL, CLOUDFLARE_DOH_PRIMARY_URL, Config, DnsProbe, DoHForwarder,
    ROCGATE_HOSTNAMES, Resolver, router_with_probe,
};
use tracing::info;

const BIND_ADDRESS: &str = "0.0.0.0:8053";

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Returning Result from main would print Debug, including raw configuration.
            eprintln!("DNS resolver failed: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let dotenv_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".env");
    // Environment variables can be supplied without a local .env file.
    let _dotenv_result = dotenvy::from_path(&dotenv_path);

    let config = Config::from_env()?;
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("{}=info,axum=info", env!("CARGO_CRATE_NAME")).into()),
        )
        .init();

    info!(
        bind_address = BIND_ADDRESS,
        target_hostnames = ?ROCGATE_HOSTNAMES,
        gateway_count = config.gateway.len(),
        cloudflare_doh_primary = CLOUDFLARE_DOH_PRIMARY_URL,
        cloudflare_doh_fallback = CLOUDFLARE_DOH_FALLBACK_URL,
        "starting DNS-over-HTTPS resolver"
    );

    let resolver = Resolver::new(config.gateway)?;
    let forwarder = DoHForwarder::new()?;
    let probe = DnsProbe::from_env()?;
    let app = router_with_probe(resolver, forwarder, probe);

    let listener = tokio::net::TcpListener::bind(BIND_ADDRESS).await?;
    shutdown::serve(listener, app).await?;

    Ok(())
}
