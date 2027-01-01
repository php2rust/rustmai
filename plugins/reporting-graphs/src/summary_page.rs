//! `Controller/SummaryController.php`: the work of a user or of all users by
//! project, customer, activity or user.

use std::sync::Arc;

use kimai_rs::controller::reporting::{Values, sent_form};
use kimai_rs::controller::{action, deny_access_unless_granted, find, locale, render, signed_in};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::{id, text};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::form::date_range::DateRange;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::assets::asset_version;
use crate::form::SUMMARY_FORM;
use crate::period::{DATE_RANGE, Days};
use crate::summary::{Grouping, build};
use crate::work::{bounds, hide_descriptions, rows, visible_users};
use crate::{SEE_OTHERS, SEE_OWN};

const CLASS: &str = "KimaiPlugin\\ReportingGraphsBundle\\Controller\\SummaryController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "index", vec![], index))
}

/// `getPeriod($range, $userIds, $factory)`: an empty period is for all days
/// with work.
fn days(
    services: &Services,
    dates: &DateTimeFactory,
    range: &DateRange,
    week: &DateRange,
    users: &[i64],
) -> Result<Days, Thrown> {
    if let (Some(begin), Some(end)) = (&range.begin, &range.end) {
        return Days::of(dates, begin, end);
    }
    if let Some([begin, end]) = bounds(&services.database, users)? {
        return Ok(Days { begin, end });
    }
    match (&week.begin, &week.end) {
        (Some(begin), Some(end)) => Days::of(dates, begin, end),
        _ => Err(Thrown::new("LogicException", "The week has no days.", 0)),
    }
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, SEE_OWN)?;
    let user = signed_in(services)?;
    let viewer = services.viewer(&user)?;
    let database = &services.database;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let can_select_user = services.is_granted(SEE_OTHERS)?;
    let now = dates.date("now").map_err(throwable)?;
    let week = DateRange {
        begin: Some(dates.start_of_week(&now).map_err(throwable)?),
        end: Some(dates.end_of_week(&now).map_err(throwable)?),
    };
    let values = Values::of(php_array![
        DATE_RANGE => Value::new_object(week.clone()),
        "user" => Value::Object(find(services, USER, user.id())?),
        "groupBy" => Grouping::Project.name(),
    ]);
    let options = php_array!["include_user" => can_select_user];
    let form = sent_form(services, request, SUMMARY_FORM, &values, options)?;

    // With an error in the form, the page shows the own work of this week.
    let (range, selected, grouping) = if form.is_valid().map_err(throwable)? {
        let selected = values.get("user");
        let selected = selected.as_object().map(id).transpose();
        let grouping = text(&values.get("groupBy")).unwrap_or_default();
        (
            DateRange::of(&values.get(DATE_RANGE)).unwrap_or_default(),
            selected.map_err(throwable)?,
            Grouping::of(&grouping),
        )
    } else {
        (week.clone(), Some(user.id()), Grouping::Project)
    };
    let selected = if can_select_user {
        selected
    } else {
        Some(user.id())
    };
    let users = match selected {
        Some(user) => vec![user],
        None => visible_users(database, &viewer, true).map_err(throwable)?,
    };
    let days = days(services, &dates, &range, &week, &users).map_err(throwable)?;
    let is_per_month = days.is_per_month().map_err(throwable)?;
    let mut rows = rows(database, &days, &users, is_per_month).map_err(throwable)?;
    hide_descriptions(database, &viewer, &mut rows).map_err(throwable)?;
    let summary = build(&rows, &days, grouping, &locale(request)).map_err(throwable)?;
    let query = request.with(|request| request.query().all().clone());
    let [previous, next] = days.neighbors(&query).map_err(throwable)?;
    let rates = if users == [user.id()] {
        "view_rate_own_timesheet"
    } else {
        "view_rate_other_timesheet"
    };
    let parameters = php_array![
        "form" => view_object(&form.create_view(None).map_err(throwable)?),
        "summary" => summary,
        "begin" => DateTime::object(days.begin),
        "end" => DateTime::object(days.end),
        "group_by" => grouping.name(),
        "show_rates" => services.is_granted(rates)?,
        "previous_query" => previous,
        "next_query" => next,
        "asset_version" => asset_version(),
    ];
    render(
        services,
        request,
        "@ReportingGraphs/summary.html.twig",
        parameters,
    )
}
