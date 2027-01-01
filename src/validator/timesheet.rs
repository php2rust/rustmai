//! `src/Validator/Constraints/Timesheet*Validator.php`: the rules for a time
//! record.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_validator::constraint::Constraint;
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use super::{DOMAIN, RuleContext, TimesheetConstraint, budget, violate};
use crate::doctrine::entity::{id_of, read, related};
use crate::format;
use crate::lockdown::Lockdown;
use crate::plugin::plugins;
use crate::security::teams;
use crate::security::timesheet::is_project_locked;
use crate::timesheet::record::Timesheet;
use crate::timesheet::{TrackingMode, duration};

/// `TimesheetLongRunningValidator`: no record can be longer than a year.
const LONGEST_DURATION: i64 = 31_536_000;

/// `TimesheetFutureTimes::BEGIN_IN_FUTURE_ERROR`.
pub const BEGIN_IN_FUTURE: &str = "kimai-timesheet-future-times-01";
/// `TimesheetFutureTimes::END_IN_FUTURE_ERROR`.
pub const END_IN_FUTURE: &str = "kimai-timesheet-future-times-02";

/// The rules that a constraint has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// The services with the tag `TimesheetConstraint`.
    All,
    /// `TimesheetDeactivated`, which the entity has a second time.
    Deactivated,
}

/// One rule. It adds a violation for a record that breaks it.
type Rule = fn(&RuleContext, &Timesheet, &mut ExecutionContext) -> Result<(), Error>;

/// The rules, in the order of the container of Symfony.
const RULES: [Rule; 13] = [
    check_basics,
    budget::check,
    check_visibility,
    check_export,
    check_future,
    check_lockdown,
    check_length,
    check_sign,
    check_overlap,
    check_project_lock,
    check_restart,
    check_teams,
    check_zero,
];

/// `TimesheetValidator`.
pub(super) struct TimesheetValidator(pub(super) Arc<RuleContext>);

impl ConstraintValidatorInterface for TimesheetValidator {
    fn validate(
        &self,
        value: &Value,
        constraint: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let constraint = constraint.downcast_ref::<TimesheetConstraint>();
        let (Some(constraint), Some(record)) = (constraint, Timesheet::of(value)) else {
            let message = "The rules are only for a time record.";
            return Err(Thrown::new("LogicException", message, 0).into());
        };
        match constraint.scope {
            Scope::All => {
                for rule in RULES {
                    rule(&self.0, &record, context)?;
                }
                let mut plugins = plugins().iter();
                plugins.try_for_each(|plugin| plugin.check_record(&self.0, &record, context))
            }
            Scope::Deactivated => check_visibility(&self.0, &record, context),
        }
    }
}

/// A violation without parameters.
fn refuse(context: &mut ExecutionContext, path: &str, message: &str) -> Result<(), Error> {
    violate(context, path, message, PhpArray::new())
}

/// The same with a code, for the callers that permit it.
fn refuse_with(
    context: &mut ExecutionContext,
    path: &str,
    message: &str,
    code: &str,
) -> Result<(), Error> {
    context
        .build_violation(message)?
        .at_path(path)
        .set_translation_domain(DOMAIN)
        .set_code(code)
        .add_violation()
}

fn is_on(rules: &RuleContext, name: &str) -> bool {
    let name = format!("timesheet.rules.{name}");
    rules.configuration.find(&name).is_truthy()
}

/// `TimesheetBasicValidator`.
fn check_basics(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let (begin, end) = (record.begin()?, record.end()?);
    match (&begin, &end) {
        (None, _) => refuse(context, "begin_date", "You must submit a begin date.")?,
        (Some(begin), Some(end)) if begin > end => {
            let message = "End date must not be earlier then start date.";
            refuse(context, "end_date", message)?;
        }
        _ => {}
    }

    let (activity, project) = (record.activity()?, record.project()?);
    if activity.is_none() && is_on(rules, "require_activity") {
        refuse(context, "activity", "An activity needs to be selected.")?;
    }
    let Some(project) = project else {
        return refuse(context, "project", "A project needs to be selected.");
    };
    if let Some(activity) = activity {
        let owner = related(&activity, "project")?;
        let is_global = owner.is_none();
        if owner.is_some_and(|owner| !Arc::ptr_eq(&owner, &project)) {
            let message = "Project mismatch, project specific activity and timesheet project are \
                           different.";
            refuse(context, "project", message)?;
        }
        if is_global && !read(&project, "globalActivities")?.is_truthy() {
            let message = "Global activities are forbidden for the selected project.";
            refuse(context, "activity", message)?;
        }
    }
    check_project_period(&project, begin.as_ref(), end.as_ref(), context)
}

/// The record must be between the begin and the end of the project.
fn check_project_period(
    project: &Object,
    begin: Option<&DateTimeImmutable>,
    end: Option<&DateTimeImmutable>,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    const NOT_STARTED: &str = "The project has not started at that time.";
    const ENDED: &str = "The project is finished at that time.";
    let first = date_of(&read(project, "start")?);
    let last = date_of(&read(project, "end")?);
    let is_before = |date: &DateTimeImmutable| first.as_ref().is_some_and(|first| date < first);
    let is_after = |date: &DateTimeImmutable| last.as_ref().is_some_and(|last| date > last);
    if let Some(begin) = begin {
        if is_before(begin) {
            refuse(context, "begin_date", NOT_STARTED)?;
        } else if is_after(begin) {
            refuse(context, "begin_date", ENDED)?;
        }
    }
    match end {
        Some(end) if is_after(end) => refuse(context, "end_date", ENDED),
        Some(end) if is_before(end) => refuse(context, "end_date", NOT_STARTED),
        _ => Ok(()),
    }
}

/// `TimesheetDeactivatedValidator`: nobody can start work on something that
/// is hidden.
fn check_visibility(
    _: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if !record.is_running()? && record.id()?.is_some() {
        return Ok(());
    }
    let customer = record.customer()?;
    for (path, entity) in [
        ("activity", record.activity()?),
        ("project", record.project()?),
        ("customer", customer),
    ] {
        let Some(entity) = entity else {
            continue;
        };
        if !read(&entity, "visible")?.is_truthy() {
            let message = format!("Cannot start a disabled {path}.");
            refuse(context, path, &message)?;
        }
    }
    Ok(())
}

/// `TimesheetExportedValidator`.
fn check_export(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if record.id()?.is_none()
        || !record.is_exported()?
        || rules.is_granted("edit_export", &record.value())?
    {
        return Ok(());
    }
    refuse(context, "exported", "This timesheet is already exported.")
}

/// `TimesheetFutureTimesValidator`.
fn check_future(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if is_on(rules, "allow_future_times") {
        return Ok(());
    }
    let now = DateTimeImmutable::now().get_timestamp();
    // The rounding can give a time that is a little later than now.
    let latest = |name: &str| {
        let name = format!("timesheet.rounding.default.{name}");
        now + to_int(&rules.configuration.find(&name)) * 60 + 60
    };
    let is_later = |date: Option<DateTimeImmutable>, latest: i64| {
        date.is_some_and(|date| latest < date.get_timestamp())
    };
    if is_later(record.begin()?, latest("begin")) {
        let message = "The begin date cannot be in the future.";
        refuse_with(context, "begin_date", message, BEGIN_IN_FUTURE)?;
    }
    if is_later(record.end()?, latest("end")) {
        let message = "The end date cannot be in the future.";
        refuse_with(context, "end_time", message, END_IN_FUTURE)?;
    }
    Ok(())
}

/// `TimesheetLockdownValidator`.
fn check_lockdown(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let lockdown = Lockdown::new(&rules.configuration);
    let Some(begin) = record.begin()?.filter(|_| lockdown.is_active()) else {
        return Ok(());
    };
    if rules.is_granted("lockdown_override_timesheet", &Value::Null)? {
        return Ok(());
    }
    let ignores_grace = rules.is_granted("lockdown_grace_timesheet", &Value::Null)?;
    if lockdown.is_editable(&begin, &DateTimeImmutable::now(), ignores_grace) {
        return Ok(());
    }
    let message = "This period is locked, please choose a later date.";
    refuse(context, "begin_date", message)
}

/// `TimesheetLongRunningValidator`.
fn check_length(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let Some(duration) = record.calculated_duration()? else {
        return Ok(());
    };
    if duration > LONGEST_DURATION {
        return refuse(context, "duration", "Maximum duration exceeded.");
    }
    let setting = "timesheet.rules.long_running_duration";
    let maximum = to_int(&rules.configuration.find(setting)) * 60;
    if maximum <= 0 || duration <= maximum {
        return Ok(());
    }
    let message = "Maximum duration of {{ value }} hours exceeded.";
    let parameters = php_array!["{{ value }}" => duration::format(maximum)];
    violate(context, "duration", message, parameters)
}

/// `TimesheetNegativeDurationValidator`.
fn check_sign(
    _: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if record.calculated_duration()?.is_some_and(i64::is_negative) {
        return refuse(context, "duration", "Duration cannot be negative.");
    }
    Ok(())
}

/// `hasRecordForTime($timesheet)`: another record of the user that has ended
/// has some of the time.
///
/// # Errors
///
/// What the database reports.
pub fn has_record_for_time(rules: &RuleContext, record: &Timesheet) -> Result<bool, Thrown> {
    let owner = record.user()?.map_or(Ok(None), |owner| id_of(&owner))?;
    let Some(begin) = record.begin()? else {
        return Ok(false);
    };
    // One second less on each side, so that a record can begin when the one
    // before it ends.
    let text = |date: &DateTimeImmutable, change: i64| {
        let utc = DateTimeImmutable::create_from_timestamp(date.get_timestamp() + change);
        utc.map(|date| Value::from(date.format("Y-m-d H:i:s")))
            .map_err(|error| php2rs_compatibility_tools::date::object::thrown(&error))
    };
    let begin = text(&begin, 1)?;
    let mut parameters = vec![owner.map_or(Value::Null, Value::Int), begin.clone()];
    let mut overlaps = "? BETWEEN start_time AND end_time".to_owned();
    if let Some(end) = record.end()? {
        let end = text(&end, -1)?;
        overlaps.push_str(
            " OR ? BETWEEN start_time AND end_time OR start_time BETWEEN ? AND ? \
             OR end_time BETWEEN ? AND ?",
        );
        parameters.extend([end.clone(), begin.clone(), end.clone(), begin, end]);
    }
    let mut sql = format!(
        "SELECT COUNT(*) AS counter FROM kimai2_timesheet \
         WHERE `user` = ? AND end_time IS NOT NULL AND ({overlaps})"
    );
    if let Some(id) = record.id()? {
        sql.push_str(" AND id <> ?");
        parameters.push(Value::Int(id));
    }
    let found = rules.database.rows(&sql, &PhpArray::list(parameters))?;
    let counter = found.first().and_then(|row| row.get(&Key::from("counter")));
    Ok(counter.is_some_and(|counter| to_int(counter) > 0))
}

/// `TimesheetOverlappingValidator`.
fn check_overlap(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if let (Some(begin), Some(end)) = (record.begin()?, record.end()?)
        && begin > end
    {
        return Ok(());
    }
    if is_on(rules, "allow_overlapping_records") || !has_record_for_time(rules, record)? {
        return Ok(());
    }
    let message = "You already have an entry for this time.";
    refuse(context, "begin_date", message)
}

/// `TimesheetProjectLockedValidator`.
fn check_project_lock(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if !is_project_locked(record.object(), record.begin()?.as_ref())? {
        return Ok(());
    }
    let project = record.project()?;
    let date = project.map_or(Ok(Value::Null), |project| read(&project, "lockedUntil"))?;
    let date = match date_of(&date) {
        Some(date) => {
            let owner = rules.owner(record)?;
            format::date_short(owner.locale(), &date.get_timezone().get_name(), &date)?
        }
        None => String::new(),
    };
    let message = "The project is locked until %date%, please choose a later date.";
    violate(context, "begin_date", message, php_array!["%date%" => date])
}

/// `TimesheetRestartValidator`: a record without an end runs again. It must
/// be the last problem that the user sees.
fn check_restart(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if !record.is_running()?
        || context.get_violations().count() > 0
        || rules.is_granted("start", &record.value())?
    {
        return Ok(());
    }
    let mode = TrackingMode::active(&rules.configuration)?;
    let path = if mode.can_edit_end() {
        "end_date"
    } else if mode.can_edit_duration() {
        "duration"
    } else {
        "start_date"
    };
    let message = "You are not allowed to start this timesheet record.";
    refuse(context, path, message)
}

/// `hasAssociationChanged()`: the record had another project or activity.
fn has_changed(
    record: &Timesheet,
    stored: &PhpArray,
    name: &str,
    current: &Object,
) -> Result<bool, Thrown> {
    if record.id()?.is_none() {
        return Ok(true);
    }
    let Some(Value::Object(original)) = stored.get(&Key::from(name)) else {
        return Ok(true);
    };
    if Arc::ptr_eq(original, current) {
        return Ok(false);
    }
    let (original, current) = (id_of(original)?, id_of(current)?);
    Ok(original.is_none() || original != current)
}

/// `TimesheetTeamAccessValidator`: the user can keep a project or an activity
/// that the team lost, but cannot select it.
fn check_teams(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let viewer = &rules.viewer;
    if viewer.sees_all_data {
        return Ok(());
    }
    let unit_of_work = rules.database.manager()?.get_unit_of_work();
    let stored = unit_of_work.get_original_entity_data(record.object());
    if let Some(project) = record.project()?
        && has_changed(record, &stored, "project", &project)?
        && !teams::check_project(viewer, &project)?
    {
        let message = "You are not allowed to use this project.";
        refuse(context, "project", message)?;
    }
    if let Some(activity) = record.activity()?
        && has_changed(record, &stored, "activity", &activity)?
        && !teams::check_activity(viewer, &activity)?
    {
        let message = "You are not allowed to use this activity.";
        refuse(context, "activity", message)?;
    }
    Ok(())
}

/// `TimesheetZeroDurationValidator`.
fn check_zero(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if is_on(rules, "allow_zero_duration") || record.is_running()? {
        return Ok(());
    }
    if record.calculated_duration()?.unwrap_or(0) == 0 {
        return refuse(context, "duration", "Duration cannot be zero.");
    }
    Ok(())
}
