//! Starts the HTTP server. See `README.md` for the environment variables.

use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use kimai_rs::config::Config;
use kimai_rs::server;
use kimai_rs::services::Application;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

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
