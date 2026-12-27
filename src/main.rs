//! Start-up, then the tools over HTTP (with a health check) or over stdin/stdout.

mod catalog;
mod config;
mod mcp;
mod search;
mod site;

use anyhow::{Context, bail};
use axum::{Router, routing::get};
use catalog::CatalogStore;
use config::Settings;
use mcp::CourtRulings;
use rmcp::service::ServerInitializeError;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
};
use rmcp::{ServiceExt, transport::stdio};
use site::Site;
use std::sync::Arc;
use tokio::signal::unix::{SignalKind, signal};

#[derive(Debug, PartialEq)]
enum Mode {
    Http,
    Stdio,
}

impl Mode {
    fn from_args(args: &[String]) -> anyhow::Result<Self> {
        match args {
            [] => Ok(Self::Http),
            [flag] if flag == "--stdio" => Ok(Self::Stdio),
            _ => bail!(
                "unknown arguments `{}`: give none for the HTTP server, or `--stdio`",
                args.join(" ")
            ),
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mode = Mode::from_args(&std::env::args().skip(1).collect::<Vec<_>>())?;
    // Stdout carries the protocol in stdio mode, so logs go to stderr.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,rmcp=warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let settings = Arc::new(Settings::from_env()?);
    std::fs::create_dir_all(&settings.data_dir)
        .with_context(|| format!("data dir {}", settings.data_dir.display()))?;
    let site = Site::new(&settings)?;
    let catalog = CatalogStore::new(&settings);
    tokio::spawn(catalog.clone().keep_fresh(site.clone()));
    let server = CourtRulings {
        settings: settings.clone(),
        site,
        catalog,
    };
    match mode {
        Mode::Http => serve_http(server, &settings).await,
        Mode::Stdio => serve_stdio(server).await,
    }
}

async fn serve_stdio(server: CourtRulings) -> anyhow::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let session = async {
        match server.serve(stdio()).await {
            Ok(service) => {
                service.waiting().await?;
                Ok(())
            }
            // Stdin closed before a client said anything.
            Err(ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(error) => Err(anyhow::Error::from(error)),
        }
    };
    tokio::select! {
        result = session => result?,
        _ = terminate.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    // A pending read of stdin would otherwise keep the runtime from shutting down.
    std::process::exit(0)
}

async fn serve_http(server: CourtRulings, settings: &Settings) -> anyhow::Result<()> {
    // rmcp rejects unknown Host headers, so the public name must be listed.
    let hosts = [&settings.public_host, "localhost", "127.0.0.1", "::1"];
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_allowed_hosts(hosts)
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    let router = Router::new()
        .route("/health", get(async || "ok"))
        .nest_service("/mcp", service);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", settings.port)).await?;
    tracing::info!(port = settings.port, "listening");
    let mut terminate = signal(SignalKind::terminate())?;
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_stdio_is_a_known_argument() {
        let mode = |args: &[&str]| {
            Mode::from_args(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(mode(&[]).unwrap(), Mode::Http);
        assert_eq!(mode(&["--stdio"]).unwrap(), Mode::Stdio);
        for args in [&["--http"][..], &["--stdio", "x"]] {
            assert!(mode(args).unwrap_err().to_string().contains("--stdio"));
        }
    }
}
