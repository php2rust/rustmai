//! The definitions of the console commands (`src/command/`), with those of
//! Kimai (`tests/recorded/record_commands.php`). `kimai:plugins` is not here,
//! because the port only lists the plugins and does not install them.

use kimai_rs::command::application;
use php2rs_compatibility_tools::value::php_array;
use rstest::rstest;
use serde_json::{Map, Value as Json};
use symfony_console::tester::application_tester::{ApplicationTester, RunOptions};

use crate::COMMANDS;

/// The options that Symfony gives to each command.
const SHARED: [&str; 8] = [
    "help",
    "quiet",
    "silent",
    "verbose",
    "version",
    "ansi",
    "no-ansi",
    "no-interaction",
];

/// The definition of a command, as `help --format=json` shows it.
fn definition(name: &str) -> Json {
    let mut application = application().unwrap();
    application.set_auto_exit(false);
    let mut tester = ApplicationTester::new(application);
    let input = php_array![
        "command" => "help",
        "command_name" => format!("kimai:{name}"),
        "--format" => "json",
    ];
    tester.run(input, RunOptions::default()).unwrap();
    serde_json::from_str(&tester.get_display(false).unwrap()).unwrap()
}

/// An argument or an option without the keys that Symfony 6.4, the version of
/// Kimai, does not write.
fn known_to_kimai(mut input: Json) -> Json {
    if let Some(keys) = input.as_object_mut() {
        keys.retain(|key, _| key != "is_deprecated" && key != "is_hidden");
    }
    input
}

/// The arguments or the options in their order, without the shared ones.
fn inputs(definition: &Json, kind: &str) -> Vec<Json> {
    let inputs = definition["definition"][kind].as_object().cloned();
    let inputs: Map<String, Json> = inputs.unwrap_or_default();
    let own = inputs
        .into_iter()
        .filter(|(name, _)| !SHARED.contains(&name.as_str()));
    own.map(|(_, input)| known_to_kimai(input)).collect()
}

#[rstest]
#[case::export_create("export:create")]
#[case::invoice_create("invoice:create")]
#[case::mail_test("mail:test")]
#[case::timesheet_stop_all("timesheet:stop-all")]
#[case::user_activate("user:activate")]
#[case::user_create("user:create")]
#[case::user_deactivate("user:deactivate")]
#[case::user_demote("user:demote")]
#[case::user_list("user:list")]
#[case::user_login_link("user:login-link")]
#[case::user_password("user:password")]
#[case::user_promote("user:promote")]
#[case::version("version")]
fn a_command_has_the_definition_of_kimai(
    #[case] name: &str,
    #[values("description", "arguments", "options")] part: &str,
) {
    let definition = definition(name);
    let own = if part == "description" {
        definition[part].clone()
    } else {
        Json::from(inputs(&definition, part))
    };
    assert_eq!(own, COMMANDS["commands"][name][part]);
}
