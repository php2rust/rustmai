//! The firewall of the API (`src/security/api.rs`).

use kimai_rs::security::api::uses_api_firewall;
use rstest::rstest;
use symfony_http_foundation::request::Request;

use crate::API;

#[rstest]
fn a_request_uses_the_firewall_of_kimai(
    #[values(
        "api",
        "no slash",
        "page",
        "page with a token",
        "documentation",
        "documentation with a token",
        "encoded",
        "encoded slash",
        "encoded documentation",
        "other case",
        "query",
        "token",
        "old token"
    )]
    name: &str,
) {
    let recorded = &API["firewall"][name];
    let mut request = Request::create(recorded["uri"].as_str().unwrap()).unwrap();
    for (header, value) in recorded["headers"].as_object().unwrap() {
        let headers = request.headers_mut();
        headers
            .set(header.as_bytes(), value.as_str().unwrap(), true)
            .unwrap();
    }
    let matches = uses_api_firewall(&mut request).unwrap();
    assert_eq!(recorded["matches"], matches);
}
