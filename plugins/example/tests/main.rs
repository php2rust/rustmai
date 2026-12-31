//! The application with two plugins: the example, and one with only the parts
//! that the example does not have.

use example_plugin::Example;
use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::Database;
use kimai_rs::own_field::{self, Location, Owner};
use kimai_rs::plugin::{self, Metadata, Plugin};
use kimai_rs::routing::routes;
use kimai_rs::settings::{Settings, current};
use kimai_rs::timesheet::rounding::{self, Part};
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::preference::Field;
use kimai_rs::widget::WidgetObject;
use kimai_rs::wizard::{self, Step};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use rstest::{fixture, rstest};
use symfony_translation_contracts::TranslatorInterface as _;

/// A plugin with a page of its own after the first step for a new user, and
/// with another address for the page of the login.
struct Tour;

impl Plugin for Tour {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "TourBundle",
            name: "Tour",
            description: "",
            version: "0.1",
            homepage: "",
        }
    }

    fn routes(&self) -> &'static str {
        r#"{
            "homepage": {"path": "/tour", "defaults": {"_controller": "Tour::home"}},
            "tour": {"path": "/{_locale}/login", "defaults": {"_controller": "Tour::login"}}
        }"#
    }

    fn wizard_steps(&self) -> &'static [Step] {
        &[Step {
            id: "tour",
            route: "tour",
            order: 150,
        }]
    }
}

/// The program can get its plugins only one time.
#[fixture]
#[once]
fn plugins() {
    assert_eq!(
        plugin::install(vec![Box::new(Example), Box::new(Tour)]),
        Ok(())
    );
}

#[rstest]
fn names(#[from(plugins)] (): ()) {
    let names: Vec<_> = plugin::metadata().map(|metadata| metadata.name).collect();
    assert_eq!(names, ["Example", "Tour"]);
}

#[rstest]
fn a_second_installation_is_an_error(#[from(plugins)] (): ()) {
    assert!(plugin::install(vec![Box::new(Tour)]).is_err());
}

#[test]
fn two_plugins_with_the_same_id_are_an_error() {
    let error = plugin::install(vec![Box::new(Tour), Box::new(Example), Box::new(Tour)]);
    assert_eq!(error.unwrap_err(), "two plugins have the id TourBundle");
}

/// Routes of a plugin come before those of the application, but a route of the
/// application keeps its name.
#[rstest]
#[case::page_of_the_plugin("/de/admin/example", "example_index")]
#[case::plugin_first("/en/login", "tour")]
#[case::other_page("/en/timesheet/", "timesheet")]
#[case::same_name("/en/homepage", "homepage")]
fn routes_of_plugins(#[from(plugins)] (): (), #[case] path: &str, #[case] expected: &str) {
    let matcher = &routes().unwrap().matcher;
    let attributes = matcher.match_path(path.as_bytes()).unwrap();
    let route = attributes.get(&Key::from("_route")).unwrap();
    assert!(route.identical(&Value::from(expected)));
}

#[rstest]
#[case::super_admin("ROLE_SUPER_ADMIN", "clear_example", true)]
#[case::teamlead("ROLE_TEAMLEAD", "view_example", true)]
#[case::teamlead_cannot_delete("ROLE_TEAMLEAD", "clear_example", false)]
#[case::user("ROLE_USER", "view_example", false)]
#[case::usual_permission("ROLE_USER", "view_own_timesheet", true)]
fn permissions(
    #[from(plugins)] (): (),
    #[case] role: &str,
    #[case] permission: &str,
    #[case] expected: bool,
) {
    let permissions = &current().unwrap().permissions;
    assert_eq!(permissions[role].contains(permission), expected);
}

/// A program without plugins does not know the permission.
#[test]
fn permissions_without_the_plugin() {
    let settings = Settings::new(None).unwrap();
    assert!(!settings.permission_names.contains("view_example"));
}

#[rstest]
fn default_configuration(#[from(plugins)] (): ()) {
    let configuration = SystemConfiguration::new(&PhpArray::new()).unwrap();
    let greeting = configuration.find("example.greeting");
    assert!(greeting.identical(&Value::from("Good morning")));
}

#[rstest]
#[case::plugin("de", "example.title", "Beispiel")]
#[case::fallback("fr", "example.title", "Example")]
#[case::application("de", "action.save", "Speichern")]
fn texts(#[from(plugins)] (): (), #[case] locale: &str, #[case] id: &str, #[case] expected: &str) {
    let translator = RequestTranslator::new(locale.to_owned());
    let text = translator.trans(Some(id.as_bytes()), &PhpArray::new(), None, None);
    assert_eq!(String::from_utf8_lossy(&text.unwrap()), expected);
}

#[rstest]
fn boxes(#[from(plugins)] (): ()) {
    assert!(WidgetObject::named("ExampleEvents").is_some());
}

#[rstest]
#[case::before("intro", None, Some("tour"))]
#[case::step("tour", Some("wizard_intro"), Some("wizard_profile"))]
#[case::last("profile", Some("tour"), None)]
#[case::unknown("nope", None, None)]
fn steps_for_a_new_user(
    #[from(plugins)] (): (),
    #[case] id: &str,
    #[case] previous: Option<&str>,
    #[case] next: Option<&str>,
) {
    let around = [wizard::previous(id), wizard::next(id)];
    assert_eq!(
        around.map(|step| step.map(|step| step.route)),
        [previous, next]
    );
}

#[rstest]
fn preferences() {
    let names: Vec<_> = Example.preference_columns(Location::List).unwrap();
    let names: Vec<_> = names.iter().map(|field: &Field| field.name).collect();
    assert_eq!(names, ["example_mood"]);
}

/// The lists and files show the visible fields in the order of the plugin.
#[rstest]
#[case::customer(Owner::Customer, &["example_kind", "example_since", "example_origin", "example_secret"])]
#[case::project(Owner::Project, &["example_code", "example_costs"])]
#[case::activity(Owner::Activity, &["example_level"])]
#[case::record(Owner::Timesheet, &["example_place", "example_urgent", "example_visitors", "example_way"])]
fn columns_of_own_fields(#[from(plugins)] (): (), #[case] owner: Owner, #[case] expected: &[&str]) {
    // This declares the entities.
    Database::new("mysql://nobody@127.0.0.1:1/none").unwrap();
    let columns = own_field::columns(owner, Location::Export).unwrap();
    let names: Vec<_> = columns
        .iter()
        .map(|field| own_field::name(field).unwrap())
        .collect();
    assert_eq!(names, expected);
}

/// The answers are those of `ShortRounding` in the bundle.
#[rstest]
#[case::begin(Part::Begin, 1000, 900, 1800)]
#[case::exact_begin(Part::Begin, 1800, 900, 1800)]
#[case::end(Part::End, 1000, 900, 900)]
#[case::duration(Part::Duration, 1799, 900, 900)]
#[case::no_step(Part::End, 1000, 0, 1000)]
fn rounding_of_the_plugin(
    #[from(plugins)] (): (),
    #[case] part: Part,
    #[case] seconds: i64,
    #[case] step: i64,
    #[case] expected: i64,
) {
    let mode = rounding::modes().find(|mode| mode.id() == "short");

    assert_eq!(
        mode.map(|mode| mode.round(part, seconds, step)),
        Some(expected)
    );
}

#[rstest]
fn modes_of_the_plugin_come_last(#[from(plugins)] (): ()) {
    assert_eq!(
        rounding::modes().last().map(rounding::RoundingMode::id),
        Some("short")
    );
}

/// The break comes before the calculation of the duration, and the higher
/// price after that of the rate.
#[rstest]
fn order_of_the_calculators() {
    let priorities = Example
        .record_calculators()
        .iter()
        .map(|added| added.priority());

    assert_eq!(priorities.collect::<Vec<_>>(), [1000, 150]);
}

/// Symfony's `assets:install` makes these addresses.
#[rstest]
#[case::plugin(Example.metadata(), "/bundles/example/js/list.js")]
#[case::other_plugin(Tour.metadata(), "/bundles/tour/js/list.js")]
fn names_the_address_of_a_file(#[case] metadata: Metadata, #[case] address: &str) {
    assert_eq!(metadata.public_path("js/list.js"), address);
}
