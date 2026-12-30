//! The names of roles, with answers that Kimai gave
//! (`tests/recorded/record_roles.php`).

use kimai_rs::form::role::role_name;
use serde_json::{Value as Json, json};

#[test]
fn names_that_the_form_makes() {
    let recorded: Json = serde_json::from_str(include_str!("recorded/roles.json")).unwrap();
    let recorded = recorded["names"].as_array().unwrap();
    let names = recorded.iter().map(|entry| entry[0].as_str().unwrap());
    let actual: Vec<_> = names.map(|name| json!([name, role_name(name)])).collect();
    assert_eq!(&actual, recorded);
}
