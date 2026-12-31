//! Starts the HTTP server, or executes a console command when there are
//! arguments. See `README.md` for the environment variables.

use std::env;
use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use kimai_rs::config::Config;
use kimai_rs::services::Application;
use kimai_rs::{command, server};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

fn main() -> Result<(), Box<dyn Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    if env::args_os().len() > 1 {
        // The standard output is for the answer of the command.
        log.with_writer(std::io::stderr).init();
        command::application()?.run_default()?;
        return Ok(());
    }
    log.init();
    serve()
}

#[tokio::main]
async fn serve() -> Result<(), Box<dyn Error>> {
    let config = Config::from_env()?;
    let listener = TcpListener::bind(config.listen_addr).await?;
    let address = listener.local_addr()?;
    let static_dir = config.static_dir.clone();
    let application = Arc::new(Application::new(config)?);
    tracing::info!("listening on http://{address}");

    let router = server::router(application, address, &static_dir);
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service).await?;
    Ok(())
}
