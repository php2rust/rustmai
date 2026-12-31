//! The client for requests to other servers.

use php2rs_compatibility_tools::value::PhpArray;
use symfony_http_client::Result;
use symfony_http_client::http_client::HttpClient;
use symfony_http_client::native_http_client::NativeHttpClient;

const MAX_HOST_CONNECTIONS: i64 = 6;
const MAX_PENDING_PUSHES: i64 = 50;

/// `HttpClient::create()` with the values of Symfony.
///
/// # Errors
///
/// What the constructor of the client reports.
pub fn create() -> Result<NativeHttpClient> {
    HttpClient::create(PhpArray::new(), MAX_HOST_CONNECTIONS, MAX_PENDING_PUSHES)
}
