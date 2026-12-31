//! `Push/Pusher.php`: sends the message to the endpoints.

use std::path::Path;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::http_client::HttpClient;

use crate::servers::Servers;
use crate::store::EndpointStore;

const MAX_CONNECTIONS: i64 = 6;
const MAX_PUSHES: i64 = 50;
/// The seconds until a request stops.
const TIMEOUT: i64 = 5;
const MESSAGE: &str = "{\"type\":\"timesheets\"}";
/// The push server does not know the endpoint any more.
const GONE: [i64; 2] = [404, 410];
const FIRST_REFUSAL: i64 = 300;

/// `push($userIds)`: the endpoints with the status of the answer or the error.
pub(crate) fn push(data: &Path, users: &[i64]) -> PhpArray {
    let servers = Servers::from_environment();
    let mut results = PhpArray::new();
    let client = match HttpClient::create(PhpArray::new(), MAX_CONNECTIONS, MAX_PUSHES) {
        Ok(client) => client,
        Err(error) => {
            tracing::warn!("app_push: {error}");
            return results;
        }
    };
    let mut responses = Vec::new();
    for &user in users {
        for endpoint in EndpointStore::new(data, user).all() {
            let options = php_array![
                "headers" => php_array![
                    "Content-Type" => "application/json",
                    "TTL" => "300",
                    "Urgency" => "high",
                ],
                "body" => MESSAGE,
                "timeout" => TIMEOUT,
                "max_duration" => TIMEOUT,
            ];
            // The requests run at the same time, and the status waits for them.
            let url = servers.delivery_url(&endpoint.url);
            let response = client.request("POST", url.as_bytes(), options);
            responses.push((user, endpoint.url, response));
        }
    }
    for (user, url, response) in responses {
        let status = response.and_then(|response| response.get_status_code());
        let result = match status {
            Ok(status) => {
                on_status(data, user, &url, status);
                Value::Int(status)
            }
            Err(error) => {
                tracing::warn!("app_push: the message for the user {user} failed: {error}");
                error.to_string().into()
            }
        };
        results.insert(Key::from(&*url), result);
    }
    results
}

/// Forgets an endpoint that is gone.
fn on_status(data: &Path, user: i64, url: &str, status: i64) {
    if GONE.contains(&status) {
        match EndpointStore::new(data, user).remove(url) {
            Ok(_) => tracing::info!("app_push: removed an endpoint of the user {user}: {status}"),
            Err(error) => tracing::warn!("app_push: {error}"),
        }
    } else if status >= FIRST_REFUSAL {
        tracing::warn!("app_push: the server refused the message for the user {user}: {status}");
    }
}
