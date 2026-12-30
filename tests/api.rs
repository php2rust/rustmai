//! The firewall of the API (`src/security/api.rs`) and the rules for the
//! parameters (`src/api/parameters.rs`).

use kimai_rs::api::parameters::Rule;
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

#[rstest]
#[case::any("any", Rule::Any)]
#[case::digits("digits", Rule::Digits)]
#[case::digits_or_a_word("digits or all", Rule::DigitsOr("all"))]
#[case::words("one of", Rule::OneOf(&["ASC", "DESC"]))]
#[case::date("date", Rule::DateTime)]
#[case::date_or_day("date or day", Rule::DateOrDateTime)]
fn a_rule_accepts_the_same_texts_as_in_kimai(#[case] name: &str, #[case] rule: Rule) {
    let recorded = &API["rules"][name];
    let texts = recorded["texts"].as_array().unwrap();
    let accepted = texts
        .iter()
        .filter(|text| rule.accepts(text.as_str().unwrap()));
    let accepted: Vec<_> = accepted.collect();
    let expected: Vec<_> = recorded["accepted"].as_array().unwrap().iter().collect();
    assert_eq!(expected, accepted);
}
