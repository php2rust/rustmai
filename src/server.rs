//! The web server in front of the kernel: the static files, then the front
//! controller.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::routing::get;
use symfony_http_foundation::POST_MAX_SIZE;
use symfony_http_foundation::sapi::Ini;
use symfony_runtime::error_handler::SymfonyErrorHandler;
use symfony_runtime::server::{FrontController, ServerConfig};
use tower_http::services::{ServeDir, ServeFile};

use crate::kernel::Kernel;
use crate::plugin::plugins;
use crate::services::Application;

/// The directory of the built assets, in the static directory and in URLs.
const ASSETS: &str = "build";
/// The logo and icon of the product, in the static directory.
const LOGO: &str = "logo.svg";
/// How long a browser keeps a file of a plugin: one hour.
const PLUGIN_CACHE: &str = "public, max-age=3600";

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
    let router = Arc::new(front_controller)
        .router()
        .nest_service(
            &format!("/{ASSETS}"),
            ServeDir::new(static_dir.join(ASSETS)),
        )
        .route_service(&format!("/{LOGO}"), ServeFile::new(static_dir.join(LOGO)));
    with_plugin_files(router)
}

/// Adds the files of the plugins for the browser.
fn with_plugin_files(mut router: Router) -> Router {
    for plugin in plugins() {
        for &(name, content) in plugin.files() {
            let kind = mime_guess::from_path(name).first_or_octet_stream();
            let headers = [
                (CONTENT_TYPE, kind.to_string()),
                (CACHE_CONTROL, PLUGIN_CACHE.to_owned()),
            ];
            let answer = move || async move { (headers, content) };
            router = router.route(&plugin.metadata().public_path(name), get(answer));
        }
    }
    router
}
