mod app;
mod args;
mod command;
mod mac;
mod presence;
mod ubus;

use anyhow::{Context, Result};
use clap::Parser;
#[cfg(test)]
use mockall_double::double;
use tokio::net::TcpListener;
use tracing::{error, info};

use crate::{args::Args, ubus::Ubus};

#[cfg(test)]
#[double]
use crate::command::CommandRunner;
#[cfg(not(test))]
use crate::command::CommandRunner;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args = Args::parse();
    tracing_subscriber::fmt()
        .with_env_filter(&args.log_level)
        .with_ansi(false)
        .with_target(true)
        .init();

    #[cfg(test)]
    let runner = CommandRunner::default();
    #[cfg(not(test))]
    let runner = CommandRunner::new(args.ubus.clone(), args.command_timeout());
    let ubus = Ubus::new(runner);
    let (presence_tx, presence_rx) =
        tokio::sync::watch::channel(crate::presence::PresenceSnapshot::unknown());
    let app = app::router(presence_rx);

    let listener = TcpListener::bind(args.listen)
        .await
        .context("binding HTTP listener")?;
    info!(address = %listener.local_addr().context("reading listener address")?, "wifi presence server listening");

    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    tokio::select! {
        result = presence::run_poller(ubus, args, presence_tx) => {
            let result = result.context("presence poller stopped");
            if let Err(error) = &result {
                error!(error = ?error, "presence poller stopped");
            }
            result?;
        }
        result = server => {
            let result = result.context("HTTP server stopped");
            if let Err(error) = &result {
                error!(error = ?error, "HTTP server stopped");
            }
            result?;
        }
    }
    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        error!(%error, "failed to install shutdown handler");
    }
}
