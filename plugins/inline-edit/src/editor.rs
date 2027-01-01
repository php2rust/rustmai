//! `Service/EntryEditor.php`: changes the fields of a record and saves it with
//! the rules of Kimai.
//!
//! A time has the format `H:i`, a date `Y-m-d`, both in the time zone of the
//! user. A duration and a break are minutes.

use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::error::throwable;
use kimai_rs::timesheet::TrackingMode;
use kimai_rs::timesheet::record::{BillableMode, Timesheet};
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::ops::to_int;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use crate::choices::{fits, tag_names};
use crate::options::Options;
use crate::quick_creator::Failure;
use crate::trim;

const DATE: &str = "date";
const BEGIN: &str = "begin";
const END: &str = "end";
const DURATION: &str = "duration";
const BREAK: &str = "break";
const DESCRIPTION: &str = "description";
const PROJECT: &str = "project";
const ACTIVITY: &str = "activity";
const TAGS: &str = "tags";
const BILLABLE: &str = "billable";
/// The order of the changes: the day before the times, the times before the
/// duration, and the project before the activity.
const ORDER: [&str; 10] = [
    DATE,
    BEGIN,
    END,
    DURATION,
    BREAK,
    PROJECT,
    ACTIVITY,
    DESCRIPTION,
    TAGS,
    BILLABLE,
];

const DAY_FORMAT: &str = "Y-m-d";
pub(crate) const MINUTE: i64 = 60;
const DAY: i64 = 86400;
/// The minutes of a year. The database cannot store the dates of a much
/// longer duration.
const MOST_MINUTES: i64 = 525_600;

/// Edits the records of the user.
pub(crate) struct Editor<'a> {
    pub(crate) options: Options<'a>,
    pub(crate) request: &'a RequestHandle,
    pub(crate) user: &'a User,
}

/// `getLocalBegin($entry, $timezone)`.
fn local_begin(record: &Timesheet, zone: &DateTimeZone) -> Result<DateTimeImmutable, Failure> {
    let begin = record.begin()?;
    let begin = begin.ok_or(Failure::Refused("inline_edit.invalid_time"))?;
    Ok(begin.set_timezone(zone))
}

/// `$date->format($format)` as a number.
fn number(date: &DateTimeImmutable, format: &str) -> i64 {
    to_int(&date.format(format).into())
}

fn set_time(
    day: &DateTimeImmutable,
    hour: i64,
    minute: i64,
    second: i64,
) -> Result<DateTimeImmutable, Thrown> {
    let time = day.set_time(hour, minute, second, 0);
    time.map_err(|error| thrown(&error))
}

/// `parseTime($value, $day)`.
fn time_on(day: &DateTimeImmutable, value: &str) -> Result<DateTimeImmutable, Failure> {
    let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let parts = value.split_once(':');
    let parts = parts.filter(|(hour, minute)| {
        (1..=2).contains(&hour.len()) && minute.len() == 2 && is_number(hour) && is_number(minute)
    });
    let time = parts.map(|(hour, minute)| (to_int(&hour.into()), to_int(&minute.into())));
    let time = time.filter(|&(hour, minute)| hour <= 23 && minute <= 59);
    let (hour, minute) = time.ok_or(Failure::Refused("inline_edit.invalid_time"))?;
    Ok(set_time(day, hour, minute, 0)?)
}

/// `parseMinutes($value)`.
fn minutes(value: &str) -> Result<i64, Failure> {
    let is_number = !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
    let minutes = Some(value).filter(|value| is_number && value.len() <= 6);
    let minutes = minutes.map(|value| to_int(&value.into()));
    let minutes = minutes.filter(|minutes| *minutes <= MOST_MINUTES);
    minutes.ok_or(Failure::Refused("inline_edit.invalid_duration"))
}

/// `recalculateDuration($entry)`.
fn calculate_duration(record: &Timesheet) -> Result<(), Thrown> {
    if record.is_running()? {
        return Ok(());
    }
    record.set_duration(record.calculated_duration()?)
}

/// `setEnd($entry, $end)`.
fn set_end(record: &Timesheet, end: &DateTimeImmutable) -> Result<(), Thrown> {
    record.set_end(Some(end))?;
    calculate_duration(record)
}

/// `changeDate()`: the record keeps its times and its duration.
fn change_date(record: &Timesheet, value: &str, zone: &DateTimeZone) -> Result<(), Failure> {
    let day = DateTimeImmutable::create_from_format("!Y-m-d", value, Some(zone));
    let begin = local_begin(record, zone)?;
    let day = day.ok().filter(|day| day.format(DAY_FORMAT) == value);
    let day = day.ok_or(Failure::Refused("inline_edit.invalid_date"))?;
    let new_begin = set_time(&day, number(&begin, "G"), number(&begin, "i"), 0)?;
    let end = record.end()?;
    record.set_begin(&new_begin)?;
    if let Some(end) = end {
        let length = number(&end, "U") - number(&begin, "U");
        set_end(record, &modify(&new_begin, &format!("+{length} seconds"))?)?;
    }
    Ok(())
}

/// `changeBegin()`: the end keeps its time.
fn change_begin(record: &Timesheet, value: &str, zone: &DateTimeZone) -> Result<(), Failure> {
    let old_begin = local_begin(record, zone)?;
    let begin = time_on(&old_begin, value)?;
    record.set_begin(&begin)?;
    if let Some(end) = record.end()? {
        let end = end.set_timezone(zone);
        set_end(record, &fit_end(end, &old_begin, &begin)?)?;
    }
    Ok(())
}

/// `fitEnd()`: the end of a record of less than a day goes to the day of the
/// begin, if its time is after the new begin.
fn fit_end(
    end: DateTimeImmutable,
    old_begin: &DateTimeImmutable,
    begin: &DateTimeImmutable,
) -> Result<DateTimeImmutable, Thrown> {
    let [hour, minute, second] = ["G", "i", "s"].map(|format| number(&end, format));
    let same_day = set_time(begin, hour, minute, second)?;
    let length = number(&end, "U") - number(old_begin, "U");
    Ok(if length < DAY && same_day > *begin {
        same_day
    } else {
        end
    })
}

/// `changeEnd()`: an end before the begin is on the next day.
fn change_end(record: &Timesheet, value: &str, zone: &DateTimeZone) -> Result<(), Failure> {
    let begin = local_begin(record, zone)?;
    let mut end = time_on(&begin, value)?;
    if end <= begin {
        end = modify(&end, "+1 day")?;
    }
    Ok(set_end(record, &end)?)
}

/// `changeDuration()`: the end moves.
fn change_duration(record: &Timesheet, value: &str) -> Result<(), Failure> {
    let minutes = minutes(value)?;
    let begin = record.begin()?.filter(|_| minutes != 0);
    let begin = begin.ok_or(Failure::Refused("inline_edit.invalid_duration"))?;
    let seconds = minutes * MINUTE + record.pause()?;
    let end = modify(&begin, &format!("+{seconds} seconds"))?;
    Ok(set_end(record, &end)?)
}

/// `changeBillable()`: the form of Kimai also sets the two values.
fn change_billable(record: &Timesheet, is_billable: bool) -> Result<(), Thrown> {
    record.set_billable_mode(if is_billable {
        BillableMode::Yes
    } else {
        BillableMode::No
    })?;
    record.set_billable(is_billable)
}

/// The new values of the fields.
pub(crate) type Changes = [(String, String)];

/// The new value of a field.
fn change<'a>(changes: &'a Changes, field: &str) -> Option<&'a str> {
    let (_, value) = changes.iter().find(|(name, _)| name == field)?;
    Some(trim(value))
}

impl Editor<'_> {
    /// `getEditableFields($entry)`.
    pub(crate) fn fields(&self, record: &Timesheet) -> Result<Vec<&'static str>, Throwable> {
        let services = self.options.services;
        let mode = TrackingMode::active(&services.configuration).map_err(throwable)?;
        let has_break = services.configuration.is_break_time_enabled();
        let can_change_billable = services.is_granted_on("edit_billable", &record.value())?;
        let fields = [
            (DESCRIPTION, true),
            (PROJECT, true),
            (ACTIVITY, true),
            (TAGS, true),
            (DATE, mode.can_edit_begin()),
            (BEGIN, mode.can_edit_begin()),
            (END, mode.can_edit_end()),
            (DURATION, mode.can_edit_duration()),
            (BREAK, has_break && mode.can_edit_duration()),
            (BILLABLE, can_change_billable),
        ];
        let fields = fields.into_iter().filter(|(_, can_edit)| *can_edit);
        Ok(fields.map(|(name, _)| name).collect())
    }

    /// `update($entry, $user, $changes)`.
    pub(crate) fn update(&self, record: &Timesheet, changes: &Changes) -> Result<(), Failure> {
        let editable = self.fields(record)?;
        let can_edit = |(name, _): &(String, String)| editable.contains(&name.as_str());
        if changes.is_empty() || !changes.iter().all(can_edit) {
            return Err(Failure::Refused("inline_edit.not_editable"));
        }
        let zone = DateTimeFactory::for_user(self.user)?.date("now")?;
        let zone = zone.get_timezone();
        for field in ORDER {
            if let Some(value) = change(changes, field) {
                self.change(record, field, value, changes, &zone)?;
            }
        }
        let services = self.options.services;
        let records = services.timesheet_service(self.request, self.user)?;
        records.validate(record)?;
        Ok(records.save(record)?)
    }

    /// `changeField()`.
    fn change(
        &self,
        record: &Timesheet,
        field: &str,
        value: &str,
        changes: &Changes,
        zone: &DateTimeZone,
    ) -> Result<(), Failure> {
        match field {
            DATE => change_date(record, value, zone),
            BEGIN => change_begin(record, value, zone),
            END => change_end(record, value, zone),
            DURATION => change_duration(record, value),
            BREAK => {
                record.set_pause(minutes(value)? * MINUTE)?;
                Ok(calculate_duration(record)?)
            }
            DESCRIPTION => {
                let description = Some(value).filter(|value| !value.is_empty());
                Ok(record.set_description(description)?)
            }
            PROJECT => self.change_project(record, value, change(changes, ACTIVITY)),
            ACTIVITY => self.change_activity(record, value),
            TAGS => self.change_tags(record, value),
            BILLABLE => Ok(change_billable(record, value == "1")?),
            _ => Err(Failure::Refused("inline_edit.not_editable")),
        }
    }

    /// `changeProject()`: without a new activity, the record keeps the one it
    /// has if the project permits it.
    fn change_project(
        &self,
        record: &Timesheet,
        project: &str,
        activity: Option<&str>,
    ) -> Result<(), Failure> {
        let project = self.options.choices.project(to_int(&project.into()))?;
        let project = project.ok_or(Failure::Refused("inline_edit.invalid_project"))?;
        let activity = match activity {
            None | Some("") => record.activity()?,
            Some(id) => self.options.activity(to_int(&id.into()), &project)?,
        };
        match activity {
            Some(activity) if fits(&activity, &project)? => {
                record.set_project(&project)?;
                Ok(record.set_activity(&activity)?)
            }
            _ => Err(Failure::Refused("inline_edit.choose_activity")),
        }
    }

    /// `changeActivity()`.
    fn change_activity(&self, record: &Timesheet, value: &str) -> Result<(), Failure> {
        let activity = match record.project()? {
            Some(project) => self.options.activity(to_int(&value.into()), &project)?,
            None => None,
        };
        let activity = activity.ok_or(Failure::Refused("inline_edit.invalid_activity"))?;
        Ok(record.set_activity(&activity)?)
    }

    /// `changeTags()`.
    fn change_tags(&self, record: &Timesheet, value: &str) -> Result<(), Failure> {
        let tags = self.options.tags(&tag_names(value))?;
        for tag in record.tags()? {
            record.remove_tag(&tag)?;
        }
        for tag in tags {
            record.add_tag(&tag)?;
        }
        Ok(())
    }
}
