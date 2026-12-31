//! `src/Timesheet/TrackingMode/*.php`: the first times of a new record.

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{PhpArray, Thrown};

use super::TrackingMode;
use super::record::Timesheet;
use super::rounding::Rounding;
use super::service::parameter;
use crate::configuration::SystemConfiguration;
use crate::user::User;

/// The times of a record for whole days (`setBeginEndFromRequest()`).
const FIRST_HOUR: i64 = 10;
const LAST_HOUR: i64 = 18;

/// The time zone of the record, or else that of its user.
fn zone(record: &Timesheet, user: &User) -> Result<DateTimeZone, Thrown> {
    if let Some(begin) = record.begin()? {
        return Ok(begin.get_timezone());
    }
    DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))
}

/// Sets the times and the duration between them.
fn set_period(
    record: &Timesheet,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<(), Thrown> {
    record.set_end(Some(end))?;
    record.set_duration(Some(end.get_timestamp() - begin.get_timestamp()))
}

/// `setBeginEndFromRequest()`: the days `begin` and `end`.
fn set_days(record: &Timesheet, user: &User, parameters: &PhpArray) -> Result<(), Thrown> {
    let zone = zone(record, user)?;
    let day = |name| {
        let text = parameter(parameters, name)?;
        DateTimeImmutable::create_from_format("Y-m-d", &text, Some(&zone)).ok()
    };
    let Some(begin) = day("begin") else {
        return Ok(());
    };
    record.set_begin(&begin)?;
    let Some(end) = day("end") else {
        return Ok(());
    };
    let at =
        |day: &DateTimeImmutable, hour| day.set_time(hour, 0, 0, 0).map_err(|error| thrown(&error));
    // The date of the record is an object that changes with its time.
    let (begin, end) = (at(&begin, FIRST_HOUR)?, at(&end, LAST_HOUR)?);
    record.set_begin(&begin)?;
    set_period(record, &begin, &end)
}

/// `setFromToFromRequest()`: the times `from` and `to`.
fn set_times(record: &Timesheet, user: &User, parameters: &PhpArray) -> Result<(), Thrown> {
    let time = |name| -> Result<Option<DateTimeImmutable>, Thrown> {
        let zone = zone(record, user)?;
        let text = parameter(parameters, name);
        Ok(text.and_then(|text| DateTimeImmutable::new(&text, Some(&zone)).ok()))
    };
    let Some(begin) = time("from")? else {
        return Ok(());
    };
    record.set_begin(&begin)?;
    match time("to")? {
        Some(end) => set_period(record, &begin, &end),
        None => Ok(()),
    }
}

impl TrackingMode {
    /// `create($timesheet, $request)`: gives a new record of the
    /// user its times.
    ///
    /// # Errors
    ///
    /// A setting is no time.
    pub(super) fn create(
        self,
        configuration: &SystemConfiguration,
        record: &Timesheet,
        user: &User,
        parameters: &PhpArray,
    ) -> Result<(), Thrown> {
        if let Self::Plugin(mode) = self {
            return mode.create(configuration, record, user, parameters);
        }
        if matches!(self, Self::Default) {
            set_days(record, user, parameters)?;
            set_times(record, user, parameters)?;
        }
        if record.begin()?.is_none() {
            let now = DateTimeImmutable::now().set_timezone(&zone(record, user)?);
            record.set_begin(&now)?;
        }
        match self {
            Self::Default => round(configuration, record),
            Self::DurationFixedBegin => set_default_begin(configuration, record),
            Self::Punch | Self::Plugin(_) => Ok(()),
        }
    }
}

fn round(configuration: &SystemConfiguration, record: &Timesheet) -> Result<(), Thrown> {
    let rounding = Rounding::new(configuration);
    rounding.round_begin(record)?;
    if record.is_running()? {
        return Ok(());
    }
    rounding.round_end(record)?;
    if record.duration()?.is_some() {
        rounding.round_duration(record)?;
    }
    Ok(())
}

/// Each record of a day has the same begin.
fn set_default_begin(
    configuration: &SystemConfiguration,
    record: &Timesheet,
) -> Result<(), Thrown> {
    let Some(begin) = record.begin()? else {
        return Ok(());
    };
    let time = configuration.find("timesheet.default_begin");
    let time = time.to_php_string().unwrap_or_default();
    let time = DateTimeImmutable::new(&time.to_string_lossy(), Some(&begin.get_timezone()));
    let time = time.map_err(|error| thrown(&error))?;
    let part = |format| time.format(format).parse().unwrap_or_default();
    let begin = begin.set_time(part("H"), part("i"), 0, 0);
    record.set_begin(&begin.map_err(|error| thrown(&error))?)
}
