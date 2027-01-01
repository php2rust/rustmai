//! `Controller/WeekReportController.php`: the page with one week of a user.

use std::sync::Arc;

use kimai_rs::controller::{Body, action, locale, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, modify, utc_date};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{entities, history, property, sent_form, settings, to_approve, view_of, with_tabs};
use crate::approval::Approval;
use crate::form::WEEK_FORM;
use crate::settings::{EXPECTED_DURATION, SELF_APPROVE, Settings};
use crate::week::Weeks;
use crate::work::{Contract, DAY, durations_of_year, field, string};
use crate::{people, report};

const CLASS: &str = "KimaiPlugin\\ApprovalBundle\\Controller\\WeekReportController";
const HISTORY: &str = include_str!("history.sql");

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, body: Body| action(services, CLASS, name, vec![], body);
    let history = Class::new(CLASS)
        .with_method(method("settingsWorkdayHistory", history::hours))
        .with_method(method("createWorkdayHistory", history::create_hours))
        .with_method(method("deleteWorkdayHistoryAction", history::delete_hours));
    history
        .with_method(method("weekByUser", of_user))
        .with_method(method("toApprove", to_approve::list))
        .with_method(method("settings", settings::page))
}

/// `parseToHistoryView($userId, $startWeek)`.
fn history_of(weeks: &Weeks<'_>, user: i64, start: &DateTimeImmutable) -> Result<PhpArray, Thrown> {
    let zone = DateTimeImmutable::now().get_timezone();
    let rows = weeks
        .database
        .rows(HISTORY, &php_array![user, start.format(DAY)])?;
    let changes = rows.iter().map(|row| {
        let date = utc_date(&string(row, "date"))?.set_timezone(&zone);
        let change = php_array![
            "username" => string(row, "username"),
            "status" => string(row, "status"),
            "date" => DateTime::object(date),
            "message" => field(row, "message").clone(),
        ];
        Ok(Value::from(change))
    });
    let changes = changes.collect::<Result<Vec<_>, Thrown>>()?;
    Ok(PhpArray::list(changes))
}

/// The user and the day that the page shows.
struct Selection {
    entity: Value,
    user: User,
    day: DateTimeImmutable,
    days: DateTimeFactory,
}

/// `$canManageHimself`.
fn can_manage_own(services: &Services, settings: &Settings) -> Result<bool, Throwable> {
    Ok(services.is_granted(crate::VIEW_ALL)?
        || (services.is_granted(crate::VIEW_TEAM)? && settings.text(SELF_APPROVE) == "1"))
}

/// The values of the template from the database.
fn report_of(weeks: &Weeks<'_>, selection: &Selection) -> Result<PhpArray, Thrown> {
    let Selection { user, day, .. } = selection;
    let (database, settings) = (weeks.database, weeks.settings);
    let range = [
        selection.days.start_of_week(day)?,
        selection.days.end_of_week(day)?,
    ];
    let [start, end] = &range;
    let range = [start, end];
    let approval = Approval::of_week(database, user.id(), [&start.format(DAY), &end.format(DAY)])?;
    let (status, expected) = match &approval {
        Some(approval) => (approval.latest_status(database)?, approval.expected),
        None => (None, Contract::load(database, user)?.expected(start, end)?),
    };
    let [records, errors] = report::records(weeks, user.id(), range)?;
    let of_year = if settings.shows_overtime() {
        durations_of_year(database, user, end)?
    } else {
        None
    };
    let object = |date: DateTimeImmutable| DateTime::object(date);
    let days = report::days(start, end)?.into_iter().map(object);
    let mut values = php_array![
        "approve" => history_of(weeks, user.id(), day)?,
        "week" => weeks.label(day)?,
        "days" => php_array!["dateTimes" => PhpArray::list(days)],
        "rows" => report::times(database, user.id(), range)?,
        "current" => object(start.clone()),
        "next" => object(modify(start, "+1 week")?),
        "previous" => object(modify(start, "-1 week")?),
        "approveId" => approval.map_or(0, |approval| approval.id),
        "status" => status.unwrap_or_default(),
        "yearDuration" => of_year.as_ref().map_or(Value::Null, Value::from),
        "errors" => errors,
        "timesheet" => records,
        "approvePreviousWeeksMessage" => weeks.next(user)?.map_or(Value::Null, Value::from),
    ];
    if settings.is_on(EXPECTED_DURATION, true) {
        values.insert("expectedDuration", expected.into());
    }
    Ok(values)
}

/// The week of the first user, in whose time zone the page is.
fn days_of(user: &User) -> Result<DateTimeFactory, Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    Ok(DateTimeFactory::in_zone(&zone, starts_on_sunday(user)))
}

fn starts_on_sunday(user: &User) -> bool {
    user.first_day_of_week() == "sunday"
}

/// `weekByUser()`.
fn of_user(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let current = signed_in(services)?;
    let settings = Settings::load(&services.database).map_err(throwable)?;
    let users = people::with_weeks(services, &settings, true)?;
    let has_users = !users.is_empty();
    let first = users.first().unwrap_or(&current);
    let first_entity = entities(services, std::slice::from_ref(first)).map_err(throwable)?;
    let first_entity = first_entity.into_iter().next().unwrap_or_default();
    let days = days_of(first).map_err(throwable)?;
    let this_week = days.start_of_week(&days.date("now").map_err(throwable)?);
    let this_week = this_week.map_err(throwable)?;
    let values = StdClass::object(php_array![
        "user" => first_entity.clone(),
        "date" => DateTime::object(this_week.clone()),
    ]);
    let options = php_array![
        "timezone" => first.timezone(),
        "start_date" => property(&values, "date"),
        "users" => PhpArray::list(entities(services, &users).map_err(throwable)?),
    ];
    let form = sent_form(services, request, WEEK_FORM, &values, options)?;
    let selected = property(&values, "user");
    let entity = if selected.is_null() {
        first_entity
    } else {
        selected
    };
    let user = entity.as_object().map(User::from_entity).transpose();
    let selection = Selection {
        user: user.map_err(throwable)?.unwrap_or_else(|| first.clone()),
        entity,
        day: date_of(&property(&values, "date")).unwrap_or(this_week),
        days,
    };
    let weeks = Weeks::new(&services.database, &settings, locale(request));
    let mut parameters = report_of(&weeks, &selection).map_err(throwable)?;
    for (name, value) in [
        ("box_id", "user-week-report-box".into()),
        ("form", view_of(&form)?),
        ("user", selection.entity),
        ("current_tab", "weekly_report".into()),
        (
            "canManageHimself",
            can_manage_own(services, &settings)?.into(),
        ),
        ("currentUser", current.id().into()),
        ("isSuperAdmin", current.is_super_admin().into()),
        ("warningNoUsers", (!has_users).into()),
        (
            "selectedUserSundayIssue",
            starts_on_sunday(&selection.user).into(),
        ),
        ("currentUserSundayIssue", starts_on_sunday(&current).into()),
    ] {
        parameters.insert(name, value);
    }
    let parameters = with_tabs(services, &settings, parameters)?;
    render(
        services,
        request,
        "@Approval/report_by_user.html.twig",
        parameters,
    )
}
