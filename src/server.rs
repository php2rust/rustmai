//! The web server in front of the kernel: the static files, then the front
//! controller.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use axum::Router;
use symfony_http_foundation::POST_MAX_SIZE;
use symfony_http_foundation::sapi::Ini;
use symfony_runtime::error_handler::SymfonyErrorHandler;
use symfony_runtime::server::{FrontController, ServerConfig};
use tower_http::services::{ServeDir, ServeFile};

use crate::kernel::Kernel;
use crate::services::Application;

/// The directory of the built assets, in the static directory and in URLs.
const ASSETS: &str = "build";
/// The logo and icon of the product, in the static directory.
const LOGO: &str = "logo.svg";

/// The application at an address, with the files of the static directory.
pub fn router(application: Arc<Application>, address: SocketAddr, static_dir: &Path) -> Router {
    let server = ServerConfig {
        server_addr: address,
        client_max_body_size: 2 * POST_MAX_SIZE,
        ..ServerConfig::default()
    };
    let kernel = Arc::new(move || Kernel::boot(&application));
    let front_controller = FrontController::new(server, Ini::default(), kernel)
        // `autoload_runtime.php`: a page for an error that no listener handles.
        .with_bootstrap(Arc::new(|| SymfonyErrorHandler::register(false)));
    Arc::new(front_controller)
        .router()
        .nest_service(
            &format!("/{ASSETS}"),
            ServeDir::new(static_dir.join(ASSETS)),
        )
        .route_service(&format!("/{LOGO}"), ServeFile::new(static_dir.join(LOGO)))
}
