//! `config/routes.json`, the matcher and the URL generator.

use kimai_rs::routing::{Router, routes};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value};
use rstest::rstest;
use serde_json::Value as Json;
use symfony_routing::url_generator::ReferenceType;

use crate::RECORDED;

/// A value of the match for a path, as text.
fn matched(path: &str, name: &str) -> Option<String> {
    let attributes = routes().unwrap().matcher.match_path(path.as_bytes()).ok()?;
    let value = attributes.get(&Key::from(name))?.to_php_string()?;
    Some(value.to_string_lossy().into_owned())
}

#[rstest]
fn a_path_matches_the_route_of_kimai(
    #[values(
        "/en/login",
        "/de_CH/login",
        "/en/homepage",
        "/en/login/",
        "/en",
        "/",
        "/login",
        "/en/timesheet/",
        "/en/timesheet",
        "/en/timesheet/2",
        "/en/admin/customer/",
        "/en/wizard/intro",
        "/api/version",
        "/api/timesheets/5",
        "/xx/login",
        "/EN/login",
        "/en/nope",
        "/en/invoice/",
        "/en/profile/admin/edit",
        "/auth/2fa"
    )]
    path: &str,
    #[values("_route", "_locale", "page", "id")] name: &str,
) {
    let expected = match &RECORDED["matches"][path][name] {
        Json::Null => None,
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    };
    assert_eq!(matched(path, name), expected);
}

#[rstest]
fn a_route_gives_the_url_of_kimai(#[values(0, 1, 2, 3, 4, 5, 6, 7, 8)] index: usize) {
    let case = &RECORDED["urls"][index];
    let parameters: PhpArray = case["parameters"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, value)| {
            let value = value
                .as_str()
                .map_or_else(|| Value::Int(value.as_i64().unwrap()), Value::from);
            (name.as_str(), value)
        })
        .collect();
    let route = case["route"].as_str().unwrap();
    let router = Router::new().unwrap();
    let url = router.generate(route.as_bytes(), parameters, ReferenceType::AbsolutePath);
    let url = url
        .ok()
        .as_ref()
        .map(PhpString::to_string_lossy)
        .map(Into::into);
    assert_eq!(url, case["url"].as_str().map(str::to_owned));
}
