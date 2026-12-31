//! `Validator/TimesheetDescriptionRequiredValidator.php` and
//! `Validator/TimesheetFutureLimitValidator.php`.

use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::validator::{DOMAIN, violate};
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Thrown, php_array};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use crate::settings::{Future, Settings};

const MINUTE: i64 = 60;
const HOUR: i64 = 60;

/// The records from a day on need a description.
pub(crate) fn check_description(
    settings: &Settings<'_>,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if !settings.is_description_required() || record.is_running().map_err(Error::from)? {
        return Ok(());
    }
    let Some(begin) = record.begin()? else {
        return Ok(());
    };
    let day = begin.format("Y-m-d");
    if settings.required_since().is_some_and(|since| day < since) {
        return Ok(());
    }
    let min = settings.min_length();
    let description = record.description()?;
    let blanks = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
    let length = description.trim_matches(blanks).chars().count();
    if i64::try_from(length).is_ok_and(|length| length >= min) {
        return Ok(());
    }
    let message = "guidelines.validation.description_required";
    let parameters = php_array!["{{ min }}" => min.to_string()];
    violate(context, "description", message, parameters)
}

/// The last permitted second, and the message with its number.
fn limit(future: Future, begin: &DateTimeImmutable) -> Result<Option<(i64, &'static str)>, Thrown> {
    let zone: DateTimeZone = begin.get_timezone();
    let now = DateTimeImmutable::now().set_timezone(&zone);
    Ok(match future {
        Future::Kimai => None,
        // A record can end at midnight.
        Future::SameDay => {
            let end = now.modify("tomorrow").map_err(|error| thrown(&error))?;
            Some((end.get_timestamp(), "guidelines.validation.future_same_day"))
        }
        Future::Minutes(minutes) => {
            let message = if minutes % HOUR == 0 {
                "guidelines.validation.future_hours"
            } else {
                "guidelines.validation.future_minutes"
            };
            let end = now.get_timestamp() + minutes * MINUTE + MINUTE;
            Some((end, message))
        }
    })
}

/// A record is not too far in the future.
pub(crate) fn check_future(
    settings: &Settings<'_>,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let Some(begin) = record.begin()? else {
        return Ok(());
    };
    let Some((limit, message)) = limit(settings.future(), &begin)? else {
        return Ok(());
    };
    let minutes = settings.future_minutes();
    let count = if minutes % HOUR == 0 {
        minutes / HOUR
    } else {
        minutes
    };
    for (path, date) in [("begin_date", Some(begin)), ("end_time", record.end()?)] {
        if date.is_none_or(|date| date.get_timestamp() <= limit) {
            continue;
        }
        context
            .build_violation(message)?
            .set_translation_domain(DOMAIN)
            .set_parameter("{{ limit }}", count.to_string())
            .set_plural(count)
            .at_path(path)
            .add_violation()?;
    }
    Ok(())
}
