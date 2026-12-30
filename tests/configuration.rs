//! `src/Configuration/SystemConfiguration.php`.

use kimai_rs::configuration::SystemConfiguration;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use rstest::{fixture, rstest};

#[fixture]
fn defaults() -> SystemConfiguration {
    SystemConfiguration::new(&PhpArray::default()).unwrap()
}

#[rstest]
#[case::text("user.theme", Value::from("auto"))]
#[case::unknown("no.such.setting", Value::Null)]
fn default_settings(defaults: SystemConfiguration, #[case] name: &str, #[case] expected: Value) {
    assert!(defaults.find(name).identical(&expected));
}

#[rstest]
#[case::off("0", false)]
#[case::on("1", true)]
#[case::empty("", false)]
fn a_stored_text_gets_the_type_of_the_default(#[case] stored: &str, #[case] expected: bool) {
    let stored = php_array!["user.login" => stored];
    let configuration = SystemConfiguration::new(&stored).unwrap();
    assert!(
        configuration
            .find("user.login")
            .identical(&Value::Bool(expected))
    );
}

#[rstest]
#[case::login_form_on("1", "1", true)]
#[case::login_form_off("1", "0", false)]
#[case::login_form_off_without_saml("0", "0", true)]
fn a_password_reset_needs_the_login_form(
    #[case] saml: &str,
    #[case] login: &str,
    #[case] expected: bool,
) {
    let stored = php_array![
        "saml.activate" => saml,
        "user.login" => login,
        "user.password_reset" => "1",
    ];
    let configuration = SystemConfiguration::new(&stored).unwrap();
    assert_eq!(configuration.is_password_reset_active(), expected);
}
