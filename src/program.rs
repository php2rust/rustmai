//! `bin/console` and `public/index.php`: the program with its plugins.

use std::env;
use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::plugin::{self, Plugin};
use crate::services::Application;
use crate::{command, server};

/// Starts the HTTP server, or executes a console command when there are
/// arguments. See `README.md` for the environment variables.
///
/// # Errors
///
/// A setting or a plugin is not valid, or the server cannot start.
pub fn run(plugins: Vec<Box<dyn Plugin>>) -> Result<(), Box<dyn Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    plugin::install(plugins)?;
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
