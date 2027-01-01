//! A port of [`WeeklyTargetsBundle`](https://github.com/6801318d8d/WeeklyTargetsBundle).
//!
//! Targets for the time in a week, for projects and customers, with a report
//! and a command that sends a summary to a server of ntfy.

mod calculator;
mod command;
mod controller;
mod date_format;
mod form;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::form::FormContext;
use kimai_rs::form::fields::DURATION_TYPE;
use kimai_rs::own_field::{FieldContext, Location, OwnField, Owner};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, Thrown, php_array};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::exception::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// `WeeklyTargetsBundle::META_NAME`: the own field with the seconds.
const TARGET_FIELD: &str = "weekly_target";
/// `WeeklyTargetsBundle::META_TYPE`: the own field with the kind.
const KIND_FIELD: &str = "weekly_target_type";
/// A goal: the time must be as long.
const AT_LEAST: &str = "at_least";
/// A limit: the time must not be longer.
const AT_MOST: &str = "at_most";

/// `onReporting($event)`.
const REPORTS: [Report; 1] = [Report {
    route: "weekly_targets_report",
    label: "weekly_targets.title",
    icon: "project",
    domain: "reporting",
    permissions: &[("report:project", None)],
}];

/// `targetField($meta, $withHelp)`.
fn target_field() -> OwnField {
    OwnField {
        label: Some("weekly_targets.field".to_owned()),
        order: 100,
        ..OwnField::new(TARGET_FIELD, DURATION_TYPE)
    }
}

/// `typeField($meta)`.
fn kind_field() -> OwnField {
    let options = php_array![
        "choices" => php_array![
            "weekly_targets.type_at_least" => AT_LEAST,
            "weekly_targets.type_at_most" => AT_MOST,
        ],
        // A target without a kind is a goal.
        "placeholder" => false,
        "empty_data" => AT_LEAST,
        "search" => false,
        "help" => "weekly_targets.type_help",
    ];
    OwnField {
        label: Some("weekly_targets.type".to_owned()),
        order: 101,
        options,
        ..OwnField::new(KIND_FIELD, choice_type::CLASS)
    }
}

const fn has_target(owner: Owner) -> bool {
    matches!(owner, Owner::Customer | Owner::Project)
}

/// The plugin.
pub struct WeeklyTargets;

impl Plugin for WeeklyTargets {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WeeklyTargetsBundle",
            name: "Weekly targets",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Notify)?])
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), Error> {
        sections.push(date_format::section());
        Ok(())
    }

    fn own_fields(
        &self,
        _: &FieldContext<'_>,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if !has_target(owner) {
            return Ok(Vec::new());
        }
        let target = OwnField {
            options: php_array!["help" => "weekly_targets.field_help"],
            ..target_field()
        };
        Ok(vec![target, kind_field()])
    }

    fn own_columns(&self, owner: Owner, _: Location) -> Result<Vec<OwnField>, Thrown> {
        Ok(has_target(owner).then(target_field).into_iter().collect())
    }

    fn reports_priority(&self) -> i32 {
        100
    }

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::WeekForm)]
    }
}
