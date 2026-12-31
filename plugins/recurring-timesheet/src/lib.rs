//! A port of [`RecurringTimesheetBundle`](https://github.com/svenkrefeld/RecurringTimesheetBundle).
//!
//! A user marks a record as recurring, and a command that runs each day writes
//! the records that follow.

mod command;
mod form;
mod generator;
mod occurrence;
mod settings;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::form::FormContext;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::own_field::{Location, OwnField, Owner};
use kimai_rs::plugin::{Event, Kind, Metadata, Moment, PageView, Place, Plugin};
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::Messages;
use kimai_rs::validator::{RuleContext, violate};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::extension::core::types::{hidden_type, textarea_type};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::Run;
use crate::form::{INTERVAL_TYPE, RecurrenceIntervalType};
use crate::settings::{DESCRIPTION, INTERVAL, Interval, RECURRING, SERIES, Settings};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const MAX_DESCRIPTION: i64 = 500;
/// The length of a UUID.
const MAX_SERIES: i64 = 36;

fn length(max: i64) -> Result<Arc<Length>, Thrown> {
    let length = Length::new(LengthOptions {
        max: Some(max),
        ..LengthOptions::default()
    });
    length.map(Arc::new).map_err(kimai_rs::mail::exception)
}

/// The field that a list shows.
fn recurring() -> OwnField {
    OwnField {
        label: Some("recurring_timesheet.recurring".to_owned()),
        ..OwnField::new(RECURRING, YES_NO_TYPE)
    }
}

/// The plugin.
pub struct RecurringTimesheet;

impl Plugin for RecurringTimesheet {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "RecurringTimesheetBundle",
            name: "Recurring Timesheets",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(Run)?])
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(RecurrenceIntervalType)]
    }

    fn form_themes(&self) -> &'static [&'static str] {
        &["@RecurringTimesheet/form/recurrence.html.twig"]
    }

    /// `loadTimesheetMeta($event)`.
    fn own_fields(
        &self,
        _: &SystemConfiguration,
        owner: Owner,
        entity: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Timesheet {
            return Ok(Vec::new());
        }
        let record = Timesheet::from_object(entity.clone());
        let is_new = record.id()?.is_none();
        let mut settings = Settings::of(&record)?;
        // A copy does not continue the series of its original.
        if is_new && settings.series.is_some() {
            Settings::disable(&record)?;
            settings = Settings::of(&record)?;
        }
        let pattern = Regex::new(RegexOptions {
            pattern: Some("/^[a-f0-9-]*$/".into()),
            ..RegexOptions::default()
        });
        let first = (is_new && settings.interval.is_none()).then(|| Interval::WEEK.text());
        Ok(vec![
            OwnField {
                options: php_array!["help" => "recurring_timesheet.help"],
                order: 1000,
                ..recurring()
            },
            OwnField {
                label: Some("recurring_timesheet.interval".to_owned()),
                order: 1001,
                is_visible: false,
                value: first.map_or(Value::Null, Value::from),
                ..OwnField::new(INTERVAL, INTERVAL_TYPE)
            },
            OwnField {
                label: Some("recurring_timesheet.description".to_owned()),
                options: php_array![
                    "required" => false,
                    "help" => "recurring_timesheet.description_help",
                    "attr" => php_array!["rows" => 2],
                ],
                constraints: vec![length(MAX_DESCRIPTION)?],
                order: 1002,
                is_visible: false,
                ..OwnField::new(DESCRIPTION, textarea_type::CLASS)
            },
            OwnField {
                options: php_array!["label" => false],
                constraints: vec![
                    length(MAX_SERIES)?,
                    Arc::new(pattern.map_err(kimai_rs::mail::exception)?),
                ],
                order: 1003,
                is_visible: false,
                ..OwnField::new(SERIES, hidden_type::CLASS)
            },
        ])
    }

    /// `loadTimesheetField($event)`.
    fn own_columns(&self, owner: Owner, _: Location) -> Result<Vec<OwnField>, Thrown> {
        Ok(if owner == Owner::Timesheet {
            vec![recurring()]
        } else {
            Vec::new()
        })
    }

    /// `RecurringTimesheetValidator`.
    fn check_record(
        &self,
        _: &RuleContext,
        record: &Timesheet,
        context: &mut ExecutionContext,
    ) -> Result<(), ValidatorError> {
        let settings = Settings::of(record)?;
        if !settings.is_recurring {
            return Ok(());
        }
        if record.is_running()? {
            let message = "recurring_timesheet.end_required";
            violate(context, "end_time", message, PhpArray::new())?;
        }
        if settings.valid_interval().is_none() {
            let message = "recurring_timesheet.interval_invalid";
            violate(context, "metaFields", message, PhpArray::new())?;
        }
        Ok(())
    }

    /// `SeriesSubscriber`.
    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        if event.kind != Kind::Timesheet {
            return Ok(());
        }
        let records = event.records.iter().cloned().map(Timesheet::from_object);
        for record in records {
            match event.moment {
                Moment::CreatePre | Moment::UpdatePre | Moment::UpdateMultiplePre => {
                    Settings::synchronize(&record)?;
                }
                Moment::RestartPre => Settings::disable(&record)?,
                Moment::DuplicatePre if record.is_running()? => Settings::disable(&record)?,
                Moment::DuplicatePre => {
                    let original = event.other.cloned().map(Timesheet::from_object);
                    let original = original.as_ref().map(Settings::of).transpose()?;
                    let series = Settings::of(&record)?.series;
                    if series.is_some() && series == original.and_then(|original| original.series) {
                        Settings::clear_series(&record)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        if place != Place::Javascript || page.user.is_none() {
            return Ok(String::new());
        }
        let template = "@RecurringTimesheet/theme/javascript.html.twig";
        page.render(template, PhpArray::new())
    }
}
