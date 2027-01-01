//! `Form/Extension/TimesheetDescriptionFormExtension.php` and
//! `Form/Extension/TimesheetEditFormExtension.php`: the form for the own
//! records of a user.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::fields::{DATE_PICKER_TYPE, DESCRIPTION_TYPE};
use kimai_rs::form::timesheet::TIMESHEET_EDIT_FORM;
use kimai_rs::form::{FormContext, is_on, option, text_option};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;
use symfony_form::{form_event, form_events};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::validator::ConstraintObject;

const DAY: &str = "begin_date";
/// The tracking mode in which the user gives only a duration.
const DURATION: &str = "duration_fixed_begin";

/// `new NotBlank()` as the constraints of a field.
fn filled() -> Value {
    let filled = NotBlank::new(NotBlankOptions::default());
    ConstraintObject::list(&[Arc::new(filled)])
}

/// `TimesheetDescriptionFormExtension`: each record needs a description,
/// because the customer sees it on the invoice.
pub(crate) struct RequiredDescription;

impl FormTypeExtensionInterface for RequiredDescription {
    fn get_extended_types(&self) -> Vec<String> {
        vec![TIMESHEET_EDIT_FORM.to_owned()]
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let name = "description";
        if !builder.has(name)? {
            return Ok(());
        }
        let attributes = builder.get(name)?.get_option("attr", Value::Null);
        let attributes = if attributes.is_null() {
            PhpArray::new().into()
        } else {
            attributes
        };
        let options = php_array![
            "required" => true,
            "attr" => attributes,
            "constraints" => filled(),
        ];
        builder.add(name.into(), Some(DESCRIPTION_TYPE), options)?;
        Ok(())
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\HappinessBundle\\Form\\Extension\\TimesheetDescriptionFormExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TimesheetEditFormExtension`: a field for the day when the form has only one
/// for the duration.
pub(crate) struct DayOfRecord(pub(crate) Arc<FormContext>);

/// Moves a record to a day. It keeps the time.
fn move_to(record: &Timesheet, day: &DateTimeImmutable) -> Result<(), Thrown> {
    let begin = record.begin()?;
    let time = begin.as_ref().map_or([0; 3], |begin| {
        ["H", "i", "s"].map(|part| begin.format(part).parse().unwrap_or_default())
    });
    let new = day.set_time(time[0], time[1], time[2], 0);
    let new = new.map_err(|error| thrown(&error))?;
    let end = record.end()?;
    if let (Some(begin), Some(end)) = (&begin, &end)
        && record.duration()?.is_none_or(|duration| duration == 0)
    {
        let length = end.get_timestamp() - begin.get_timestamp();
        let end = new.set_timestamp(new.get_timestamp() + length);
        record.set_end(Some(&end))?;
    }
    if begin.is_none_or(|begin| begin.get_timestamp() != new.get_timestamp()) {
        record.set_begin(&new)?;
    }
    Ok(())
}

impl FormTypeExtensionInterface for DayOfRecord {
    fn get_extended_types(&self) -> Vec<String> {
        vec![TIMESHEET_EDIT_FORM.to_owned()]
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let mode = self.0.configuration.find("timesheet.mode");
        let is_wanted = !is_on(options, "allow_begin_datetime")
            && is_on(options, "allow_duration")
            && mode == Value::from(DURATION);
        if !is_wanted || builder.has(DAY)? {
            return Ok(());
        }
        let record = Timesheet::of(&option(options, "data"));
        let begin = record.map_or(Ok(None), |record| record.begin())?;
        let zone = begin.map_or_else(
            || text_option(options, "timezone"),
            |begin| begin.get_timezone().get_name(),
        );
        let mut field = php_array![
            "model_timezone" => zone.as_str(),
            "view_timezone" => zone.as_str(),
            "label" => "date",
            "mapped" => false,
            "constraints" => filled(),
        ];
        let format = option(options, "date_format");
        if !format.is_null() {
            field.insert("format", format);
        }
        builder.add(DAY.into(), Some(DATE_PICKER_TYPE), field)?;

        let show = form_event::listener(|event| {
            let record = Timesheet::of(event.get_data());
            let begin = record.map_or(Ok(None), |record| record.begin())?;
            let Some(begin) = begin else {
                return Ok(());
            };
            event.get_form().get(DAY)?.set_data(DateTime::object(begin))
        });
        builder.add_event_listener(form_events::POST_SET_DATA, show, 0)?;
        let apply = form_event::listener(|event| {
            let Some(record) = Timesheet::of(event.get_data()) else {
                return Ok(());
            };
            let day = event.get_form().get(DAY)?.get_data()?;
            if let Some(day) = date_of(&day) {
                move_to(&record, &day)?;
            }
            Ok(())
        });
        builder.add_event_listener(form_events::SUBMIT, apply, 10)
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\HappinessBundle\\Form\\Extension\\TimesheetEditFormExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
