//! What php-saml makes of settings, times and messages
//! (`tests/recorded/record_saml.php`). `compare/saml.py` compares the sign-in,
//! also with encrypted messages.

use std::sync::LazyLock;

use kimai_rs::json::php_array;
use kimai_rs::saml::toolkit::response::{self, Failure};
use kimai_rs::saml::toolkit::settings::Settings;
use kimai_rs::saml::toolkit::url::{Address, Server};
use kimai_rs::saml::toolkit::{messages, metadata, time};
use rstest::rstest;
use serde_json::{Value as Json, json};

static RECORDED: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/saml.json")).unwrap());

/// php-saml says which part of a signature is wrong. The port has one text.
const SIGNATURE_ERRORS: [&str; 1] = ["Reference validation failed"];
const SIGNATURE_ERROR: &str = "Signature validation failed. SAML Response rejected";

fn settings(settings: &Json) -> Result<Settings, String> {
    let settings = settings.as_object().cloned().unwrap_or_default();
    Settings::new(&php_array(&settings)).map_err(|error| error.to_string())
}

#[test]
fn times() {
    let recorded = RECORDED["times"].as_array().unwrap();
    let actual = recorded.iter().map(|case| {
        let text = &case["text"];
        match time::parse(text.as_str().unwrap()) {
            Ok(time) => json!({ "text": text, "time": time }),
            Err(error) => json!({ "text": text, "error": error.to_string() }),
        }
    });
    assert_eq!(&actual.collect::<Vec<_>>(), recorded);
}

/// Without the parts that are new each time.
fn stable(text: &str) -> String {
    let mut parts = text.split('"');
    let mut result = parts.next().unwrap_or_default().to_owned();
    // The parts are a value and the text after it, one after the other.
    while let Some(value) = parts.next() {
        let is_new = ["ID=", "IssueInstant=", "validUntil="]
            .iter()
            .any(|name| result.ends_with(name));
        let value = if is_new { "" } else { value };
        let rest = parts.next().unwrap_or_default();
        result = format!("{result}\"{value}\"{rest}");
    }
    result
}

#[rstest]
#[case::usual("usual")]
#[case::nothing("nothing")]
#[case::no_provider("no provider")]
#[case::no_certificate("no certificate")]
#[case::wrong_addresses("wrong addresses")]
#[case::no_address("no address")]
#[case::signs_without_a_key("signs without a key")]
#[case::encrypts_without_a_certificate("encrypts without a certificate")]
#[case::contacts("contacts")]
#[case::wrong_contacts("wrong contacts")]
#[case::attributes("attributes")]
#[case::wrong_attributes("wrong attributes")]
#[case::context("context")]
#[case::no_context("no context")]
fn settings_make(#[case] name: &str) {
    let recorded = &RECORDED["settings"][name];
    let actual = settings(&recorded["settings"]).and_then(|settings| {
        let error = |error: kimai_rs::saml::toolkit::SamlError| error.to_string();
        let logout = messages::sign_out_request(&settings, "_1", 0, "a & b", Some("<1>"));
        Ok(json!({
            "settings": recorded["settings"],
            "metadata": stable(&metadata::metadata(&settings, "_1", 0).map_err(error)?),
            "request": stable(&messages::sign_in_request(&settings, "_1", 0)),
            "logout": stable(&logout.map_err(error)?),
        }))
    });
    let actual =
        actual.unwrap_or_else(|error| json!({ "settings": recorded["settings"], "error": error }));
    assert_eq!(&actual, recorded);
}

#[rstest]
#[case::signed_assertion("signed assertion")]
#[case::signed_message("signed message")]
#[case::both_signed("both signed")]
#[case::comment_in_the_name("comment in the name")]
#[case::no_signature("no signature")]
#[case::key_of_another_provider("key of another provider")]
#[case::changed_name("changed name")]
#[case::changed_role("changed role")]
#[case::other_assertion_first("other assertion first")]
#[case::other_assertion_last("other assertion last")]
#[case::signed_assertion_in_an_extension("signed assertion in an extension")]
#[case::signed_assertion_in_the_signature("signed assertion in the signature")]
#[case::same_id_two_times("same id two times")]
#[case::expired("expired")]
#[case::entity("entity")]
#[case::not_xml("not XML")]
fn message(#[case] name: &str) {
    let settings = settings(&RECORDED["connection"]).unwrap();
    let recorded = &RECORDED["messages"][name];
    let server = Server {
        host: Some("time.example.com".to_owned()),
        https: Some("on".to_owned()),
        request_uri: "/auth/saml/acs".to_owned(),
        script: "/index.php".to_owned(),
        ..Server::default()
    };
    let address = Address::new(server, &settings.base_url);
    let text = recorded["message"].as_str().unwrap();
    let now = RECORDED["now"].as_i64().unwrap();
    let actual = match response::read(&settings, &address, text, now) {
        Ok(user) => json!({
            "message": text,
            "name": user.name_id,
            "attributes": user.attributes.into_iter().map(|(name, values)| (name, values.into())).collect::<serde_json::Map<String, Json>>(),
            "session": user.session_index,
            "id": user.id,
            "assertion": user.assertion_id,
            "end": user.not_on_or_after,
        }),
        Err(Failure::Invalid(error) | Failure::Thrown(error)) => {
            json!({ "message": text, "error": error.to_string() })
        }
    };
    let mut expected = recorded.clone();
    if SIGNATURE_ERRORS
        .iter()
        .any(|error| expected["error"] == *error)
    {
        expected["error"] = SIGNATURE_ERROR.into();
    }
    assert_eq!(actual, expected);
}
