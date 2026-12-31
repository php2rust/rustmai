//! `Tools/GetActiveTimer.php`, `Tools/StartTimer.php`, `Tools/StopTimer.php`,
//! `Tools/UpdateActiveTimer.php` and `Tools/TagApplier.php`.

use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::{TAG, TIMESHEET};
use kimai_rs::repository::query::Visibility;
use kimai_rs::repository::tag;
use kimai_rs::repository::timesheet::active_entries;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::service::TimesheetService;
use kimai_rs::user::external;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use super::{Context, number, text_of, texts_of};
use crate::failure::Failure;
use crate::output::{self, ATOM};
use crate::server::given;

impl Context<'_> {
    /// `getActiveEntries($user)`.
    fn active(&self) -> Result<Vec<Timesheet>, Thrown> {
        let records = active_entries(self.manager()?, Some(self.viewer.id))?;
        Ok(records.into_iter().map(Timesheet::from_object).collect())
    }

    fn timesheets(&self) -> Result<TimesheetService, Failure> {
        let services = self.services;
        Ok(services.timesheet_service(self.request, &self.user)?)
    }

    /// Stops the tool if the user has no permission for the record.
    fn require_on(&self, record: &Timesheet, permission: &str) -> Result<(), Failure> {
        if self.services.is_granted_on(permission, &record.value())? {
            return Ok(());
        }
        Err(Failure::Refused(format!(
            "Permission denied — you are not allowed to {permission} this timesheet entry, for \
             example because it falls within a locked-down period."
        )))
    }

    /// `TagApplier::replace($timesheet, $names)`: a tag that does not exist
    /// becomes a new one.
    fn replace_tags(&self, record: &Timesheet, names: &Value) -> Result<(), Failure> {
        for tag in record.tags()? {
            record.remove_tag(&tag)?;
        }
        let database = &self.services.database;
        for name in texts_of(names) {
            let repository = database.manager()?.get_repository(TAG)?;
            let criteria = php_array!["name" => name.as_str()];
            let known = run_now(repository.find_one_by(&criteria, None))?;
            let tag = known.map_or_else(|| tag::create(database, &name), Ok)?;
            record.add_tag(&tag)?;
        }
        Ok(())
    }

    /// `parseBegin($value)`.
    fn begin(&self, value: &str) -> Result<DateTimeImmutable, Failure> {
        let zone = DateTimeZone::new(self.user.timezone()).ok();
        let parse = |format| DateTimeImmutable::create_from_format(format, value, zone.as_ref());
        parse(ATOM)
            .or_else(|_| parse("Y-m-d\\TH:i:s"))
            .map_err(|_| {
                Failure::Refused(format!(
                    "Could not understand the start time \"{value}\". Use ISO-8601, e.g. \
                     2026-08-01T09:30:00+02:00."
                ))
            })
    }

    fn account(&self) -> Result<Object, Failure> {
        let account = external::load(&self.services.database, &self.user)?;
        let message = "No authenticated Kimai user for this request.";
        account.ok_or_else(|| Failure::refused(message))
    }
}

/// `GetActiveTimer::execute($arguments)`.
pub(super) fn get_active(context: &Context<'_>, _: &PhpArray) -> Result<PhpArray, Failure> {
    let running = context.active()?;
    let running = running.iter().map(output::timesheet);
    let running = running.collect::<Result<Vec<_>, _>>()?;
    let count = running.len();
    Ok(php_array![
        "running" => PhpArray::list(running.into_iter().map(Value::Array)),
        "count" => number(count),
    ])
}

/// `StartTimer::execute($arguments)`. The settings say how many timers can run
/// at the same time, so a new timer does not always stop the others.
pub(super) fn start(context: &Context<'_>, arguments: &PhpArray) -> Result<PhpArray, Failure> {
    let needle = |name| given(arguments, name).unwrap_or(&Value::Null);
    let project = context.project(needle("project"), Visibility::Visible)?;
    let activity = context.activity(needle("activity"), Some(&project), Visibility::Visible)?;
    let before = context.active()?;

    let record = Timesheet::new(&context.account()?)?;
    let service = context.timesheets()?;
    service.prepare(&record, &PhpArray::new())?;
    record.set_project(&project)?;
    record.set_activity(&activity)?;
    if let Some(description) = text_of(arguments, "description") {
        record.set_description(Some(&description))?;
    }
    if let Some(begin) = text_of(arguments, "begin") {
        record.set_begin(&context.begin(&begin)?)?;
    }
    if let Some(tags) = given(arguments, "tags") {
        context.replace_tags(&record, tags)?;
    }
    service.save(&record)?;

    let (mut stopped, mut running) = (vec![], vec![]);
    for other in &before {
        let entry = Value::Array(output::timesheet(other)?);
        if other.end()?.is_some() {
            stopped.push(entry);
        } else {
            running.push(entry);
        }
    }
    let mut answer = php_array![
        "started" => output::timesheet(&record)?,
        "stopped" => PhpArray::list(stopped),
    ];
    if !running.is_empty() {
        answer.insert(Key::from("still_running"), PhpArray::list(running).into());
    }
    Ok(answer)
}

/// `StopTimer::execute($arguments)`.
pub(super) fn stop(context: &Context<'_>, arguments: &PhpArray) -> Result<PhpArray, Failure> {
    let record = if let Some(number) = given(arguments, "id").map(to_int) {
        let record = run_now(context.manager()?.find(TIMESHEET, Value::Int(number)))?;
        let record = record.map(Timesheet::from_object);
        let is_own = |record: &Timesheet| {
            let user = record.user()?.map(|user| id(&user)).transpose()?;
            Ok::<_, Thrown>(user == Some(context.viewer.id))
        };
        match record {
            Some(record) if is_own(&record)? => record,
            _ => {
                let message = format!("No timesheet entry of yours found with ID {number}.");
                return Err(Failure::Refused(message));
            }
        }
    } else {
        let running = context.active()?.into_iter().next();
        let message = "No timer is currently running, so there is nothing to stop.";
        running.ok_or_else(|| Failure::refused(message))?
    };
    context.require_on(&record, "stop")?;
    context.timesheets()?.stop(&record)?;
    Ok(php_array!["timer" => output::timesheet(&record)?])
}

/// `UpdateActiveTimer::execute($arguments)`.
pub(super) fn update_active(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let running = context.active()?.into_iter().next();
    let message = "No timer is currently running, so there is nothing to update.";
    let record = running.ok_or_else(|| Failure::refused(message))?;
    context.require_on(&record, "edit")?;
    if let Some(description) = text_of(arguments, "description") {
        record.set_description(Some(&description))?;
    }
    if let Some(tags) = given(arguments, "tags") {
        context.replace_tags(&record, tags)?;
    }
    context.timesheets()?.save(&record)?;
    Ok(php_array!["timer" => output::timesheet(&record)?])
}
