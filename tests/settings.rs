//! The settings of an installation, for each file in `tests/settings`
//! (`tests/recorded/record_settings.php`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;

use kimai_rs::json;
use kimai_rs::settings::Settings;
use php2rs_compatibility_tools::value::Value;
use rstest::rstest;
use serde_json::{Map, Value as Json, json};

static RECORDED: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/settings.json")).unwrap());

/// What the port makes from a file, as the script records it.
fn actual(text: &str) -> Json {
    let settings = match Settings::new(Some(text)) {
        Ok(settings) => settings,
        Err(error) => return json!({ "error": error }),
    };
    let sorted = |names: &std::collections::HashSet<String>| -> BTreeSet<String> {
        names.iter().cloned().collect()
    };
    let permissions: BTreeMap<_, _> = settings
        .permissions
        .iter()
        .map(|(role, names)| (role, sorted(names)))
        .collect();
    json!({
        "values": serde_json::from_str::<Json>(&json::encode(&Value::Array(settings.values.clone()))).unwrap(),
        "permissions": permissions,
        "names": sorted(&settings.permission_names),
        "rounding": settings.rounding,
        "rates": settings.rates.iter().map(|rate| json!([rate.days, rate.factor])).collect::<Vec<_>>(),
    })
}

/// What Kimai makes. The recorded file has only the differences from the file
/// without settings.
fn expected(name: &str) -> Json {
    let recorded = &RECORDED[name];
    if let Some(error) = recorded["error"].as_str() {
        // A later version of symfony/config ends this text with a period.
        let error = match error {
            error if error.contains("Permissible values") => format!("{error}."),
            error => error.to_owned(),
        };
        return json!({ "error": error });
    }
    let mut expected = RECORDED["empty"].as_object().unwrap().clone();
    for (part, value) in recorded.as_object().unwrap() {
        if part == "values" {
            let changed: Map<_, _> = value.as_object().cloned().unwrap_or_default();
            expected["values"].as_object_mut().unwrap().extend(changed);
        } else {
            expected[part] = value.clone();
        }
    }
    let days = |rate: &Json| -> Vec<String> {
        let days = rate["days"].as_array().unwrap().iter();
        days.map(|day| day.as_str().unwrap().to_lowercase())
            .collect()
    };
    let rates = match &expected["rates"] {
        Json::Object(rates) => rates
            .values()
            .map(|rate| json!([days(rate), rate["factor"].as_f64()]))
            .collect(),
        _ => Vec::new(),
    };
    expected["rates"] = rates.into();
    // Rules of the file take the place of the default rule.
    let rules = expected["rounding"].as_array().cloned().unwrap_or_default();
    let values = expected["values"].as_object_mut().unwrap();
    values.retain(|name, _| {
        let rule = name.strip_prefix("timesheet.rounding.");
        let rule = rule.and_then(|name| name.split_once('.'));
        rule.is_none_or(|(rule, _)| rules.iter().any(|known| known == rule))
    });
    // An unknown role gives Kimai the number 0 as the name of a permission.
    let names = expected["names"].as_array_mut().unwrap();
    names.retain(Json::is_string);
    // PHP has no key for a role whose names have no set.
    let permissions = expected["permissions"].as_object_mut().unwrap();
    permissions.retain(|_, names| names.as_array().is_some_and(|names| !names.is_empty()));
    expected.into()
}

#[rstest]
fn settings_of_a_file(#[files("tests/settings/*.yaml")] path: PathBuf) {
    let name = path.file_stem().unwrap().to_str().unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(actual(&text), expected(name));
}

#[rstest]
#[case::whole("host: '%env(PATH)%'", std::env::var("PATH").unwrap())]
#[case::part("host: 'a %env(trim:PATH)% b'", format!("a {} b", std::env::var("PATH").unwrap().trim()))]
fn value_of_an_environment_variable(#[case] line: &str, #[case] expected: String) {
    let text = format!("kimai:\n    ldap:\n        connection:\n            {line}\n");
    let settings = Settings::new(Some(&text)).unwrap();
    let host = settings.values.get(&"ldap.connection.host".into()).unwrap();
    assert_eq!(host.to_php_string().unwrap().to_string_lossy(), expected);
}

#[rstest]
#[case::unknown("%env(NO_SUCH_VARIABLE)%", "NO_SUCH_VARIABLE")]
#[case::processor("%env(json:PATH)%", "json")]
fn wrong_environment_variable(#[case] value: &str, #[case] part: &str) {
    let text = format!("kimai: {{ ldap: {{ connection: {{ host: '{value}' }} }} }}\n");
    assert!(Settings::new(Some(&text)).unwrap_err().contains(part));
}
