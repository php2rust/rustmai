//! The methods that change a user (`src/user/entity.rs`), with answers that
//! Kimai gave (`tests/recorded/record_users.php`).

use std::sync::LazyLock;

use kimai_rs::doctrine::Database;
use kimai_rs::doctrine::entity::{items, read};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::json;
use php2rs_compatibility_tools::value::{Object, Value};
use php2rs_doctrine_orm::object::construct;
use rstest::{fixture, rstest};
use serde_json::{Value as Json, json};

use crate::DATABASE_URL;

static USERS: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/users.json")).unwrap());

/// `new User()`.
#[fixture]
fn user() -> Object {
    // This declares the entities.
    Database::new(DATABASE_URL).unwrap();
    construct(USER, &[]).unwrap()
}

fn call(user: &Object, method: &str, arguments: &[Value]) -> Value {
    user.call_method(method, arguments).unwrap().unwrap()
}

/// What a getter gives, as JSON.
fn as_json(value: &Value) -> Json {
    serde_json::from_str(&json::encode(value)).unwrap()
}

/// The name and the value of each preference.
fn preferences(user: &Object) -> Json {
    let preferences = items(user, "preferences").unwrap();
    let pairs = preferences.iter().map(|preference| {
        let part = |name| as_json(&read(preference, name).unwrap());
        json!([part("name"), part("value")])
    });
    pairs.collect()
}

#[rstest]
#[case::new("new")]
#[case::roles("roles")]
#[case::removed_role("removed_role")]
#[case::other_roles("other_roles")]
#[case::language("language")]
#[case::language_and_locale("language_and_locale")]
#[case::no_language("no_language")]
#[case::password_reset("password_reset")]
#[case::password_reset_done("password_reset_done")]
#[case::password_reset_not_active("password_reset_not_active")]
#[case::long_texts("long_texts")]
#[case::no_texts("no_texts")]
fn changes(user: Object, #[case] name: &str) {
    let recorded = &USERS[name];
    for entry in recorded["calls"].as_array().unwrap() {
        let argument = json::php_value(&entry[1]);
        call(&user, entry[0].as_str().unwrap(), &[argument]);
    }
    let getters = recorded["values"].as_object().unwrap().keys();
    let values: serde_json::Map<_, _> = getters
        .map(|getter| (getter.clone(), as_json(&call(&user, getter, &[]))))
        .collect();
    let actual = json!({
        "calls": recorded["calls"],
        "values": values,
        "preferences": preferences(&user),
    });
    assert_eq!(*recorded, actual);
}

#[rstest]
fn a_user_always_has_a_name(user: Object) {
    let error = user.call_method("setUsername", &[Value::Null]).unwrap();
    let message = "App\\Entity\\User::setUsername(): Argument #1 ($username) must be of type string, null given";
    assert_eq!(message, error.unwrap_err().message.to_string_lossy());
}
