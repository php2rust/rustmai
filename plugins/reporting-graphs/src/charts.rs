//! `EventSubscriber/`, except the list of the reports: the charts above the
//! reports about one user, and the scripts of the other pages.

use kimai_rs::controller::{locale, url};
use kimai_rs::date_time_factory::{DateTimeFactory, end_of_month, modify, start_of_month, year_of};
use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT};
use kimai_rs::error::{exception, throwable};
use kimai_rs::form::date_range::link_text;
use kimai_rs::plugin::PageView;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use twig::Error;

use crate::assets::asset_version;
use crate::period::{DATE_RANGE, DAY, Days, part, quarter_end, quarter_start};
use crate::routes::{
    USER_MONTH, USER_PERIOD, USER_QUARTER, USER_WEEK, USER_YEAR, USERS_MONTH, USERS_QUARTER,
    USERS_WEEK, USERS_YEAR,
};
use crate::summary::{Grouping, build};
use crate::user_report::shown_days;
use crate::work::{Row, rows, visible_users};
use crate::{SEE_OTHERS, SEE_OWN};

/// The reports about one user, with the texts of the links between them.
const VIEWS: [(&str, &str); 5] = [
    (USER_WEEK, "summary.view.week"),
    (USER_MONTH, "summary.view.month"),
    (USER_QUARTER, "summary.view.quarter"),
    (USER_YEAR, "summary.view.year"),
    (USER_PERIOD, "summary.view.period"),
];

/// The length of the period of each report.
const PERIODS: [(&str, &str); 9] = [
    (USER_WEEK, "week"),
    (USER_MONTH, "month"),
    (USER_QUARTER, "quarter"),
    (USER_YEAR, "year"),
    (USER_PERIOD, "period"),
    (USERS_WEEK, "week"),
    (USERS_MONTH, "month"),
    (USERS_QUARTER, "quarter"),
    (USERS_YEAR, "year"),
];

/// `getString($request, $name)`: a text in the query of the page.
pub(crate) fn query_text(request: &RequestHandle, name: &str) -> String {
    let value = request.with(|request| request.query().all().get(&Key::from(name)).cloned());
    match value {
        Some(Value::String(value)) => value.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

/// A day in the query, in the time zone of a user.
pub(crate) fn query_day(
    request: &RequestHandle,
    name: &str,
    user: &User,
) -> Result<Option<DateTimeImmutable>, Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    let day = query_text(request, name);
    Ok(DateTimeImmutable::create_from_format("!Y-m-d", &day, Some(&zone)).ok())
}

/// `getUserId($request, $viewer)`: the charts show the user of the table,
/// who is one that the form offers.
fn selected_user(
    services: &Services,
    request: &RequestHandle,
    viewer: &User,
) -> Result<i64, Throwable> {
    let requested = query_text(request, "user");
    let is_number = requested.bytes().all(|digit| digit.is_ascii_digit());
    let requested = requested.parse().ok().filter(|id| is_number && *id != 0);
    let Some(requested) = requested.filter(|id| *id != viewer.id()) else {
        return Ok(viewer.id());
    };
    if !services.is_granted(SEE_OTHERS)? {
        return Ok(viewer.id());
    }
    let users = visible_users(&services.database, &services.viewer(viewer)?, false);
    let is_visible = users.map_err(throwable)?.contains(&requested);
    Ok(if is_visible { requested } else { viewer.id() })
}

/// `getPeriod($route, $request, $viewer)`.
fn period(route: &str, request: &RequestHandle, viewer: &User) -> Result<Days, Thrown> {
    let dates = DateTimeFactory::for_user(viewer)?;
    if route == USER_PERIOD
        && let Some(days) = shown_days(request, &dates)
    {
        return Ok(days);
    }
    let day = match query_day(request, "date", viewer)? {
        Some(day) => day,
        None if matches!(route, USER_YEAR | USER_PERIOD) => dates.start_of_year()?,
        None => dates.date("now")?,
    };
    let [begin, end] = match route {
        USER_WEEK => [dates.start_of_week(&day)?, dates.end_of_week(&day)?],
        USER_MONTH => [start_of_month(&day)?, end_of_month(&day)?],
        USER_QUARTER => [quarter_start(&day)?, quarter_end(&day)?],
        _ => {
            let [_, end] = year_of(&day)?;
            [day, end]
        }
    };
    Days::of(&dates, &begin, &end)
}

/// `DetailLinks`: the pages of the customers and projects that the user can
/// see.
fn detail_links(services: &Services, rows: &[Row]) -> Result<PhpArray, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let links = |class, route, ids: Vec<i64>| {
        let mut links = PhpArray::new();
        for entity in find_by_ids(manager, class, &ids, &[]).map_err(throwable)? {
            let id = id(&entity).map_err(throwable)?;
            if services.is_granted_on("view", &Value::Object(entity))? {
                links.insert(id, url(services, route, php_array!["id" => id])?);
            }
        }
        Ok::<_, Throwable>(links)
    };
    let customers = rows.iter().map(|row| row.customer.id).collect();
    let projects = rows.iter().map(|row| row.project.id).collect();
    Ok(php_array![
        "customers" => links(CUSTOMER, "customer_details", customers)?,
        "projects" => links(PROJECT, "project_details", projects)?,
    ])
}

/// `ReportViewLinks`: the same time in the other reports about the user.
fn view_links(
    services: &Services,
    request: &RequestHandle,
    dates: &DateTimeFactory,
    current: &str,
    days: &Days,
) -> Result<PhpArray, Throwable> {
    let today = dates.date("today").map_err(throwable)?;
    let day = if today >= days.begin && today <= days.end {
        &today
    } else {
        &days.begin
    };
    let kept = request.with(|request| {
        let query = request.query().all().iter();
        let kept = query.filter(|(name, _)| ["user", "sumType"].map(Key::from).contains(name));
        kept.map(|(name, value)| (name.clone(), value.clone()))
            .collect::<PhpArray>()
    });
    let mut links = Vec::new();
    for (route, label) in VIEWS {
        if route == current {
            continue;
        }
        let start = match route {
            USER_MONTH => modify(day, "first day of this month"),
            USER_QUARTER => quarter_start(day),
            USER_YEAR => dates.date(&format!("{:04}-01-01", part(day, "Y"))),
            _ => Ok(day.clone()),
        };
        let mut parameters = kept.clone();
        if route == USER_PERIOD {
            parameters.insert(DATE_RANGE, link_text(&days.begin, &days.end).into());
        } else {
            let start = start.map_err(throwable)?;
            parameters.insert("date", start.format(DAY).into());
        }
        let link = php_array![
            "label" => label,
            "url" => url(services, route, parameters)?,
        ];
        links.push(link.into());
    }
    Ok(PhpArray::list(links))
}

/// The values of the charts above a report about one user.
fn chart_values(
    services: &Services,
    request: &RequestHandle,
    viewer: &User,
    route: &str,
) -> Result<PhpArray, Throwable> {
    let user = selected_user(services, request, viewer)?;
    let days = period(route, request, viewer).map_err(throwable)?;
    let is_per_month = days.is_per_month().map_err(throwable)?;
    let rows = rows(&services.database, &days, &[user], is_per_month).map_err(throwable)?;
    let summary = build(&rows, &days, Grouping::Project, &locale(request));
    let dates = DateTimeFactory::for_user(viewer).map_err(throwable)?;
    Ok(php_array![
        "summary" => summary.map_err(throwable)?,
        "detail_links" => detail_links(services, &rows)?,
        "view_links" => view_links(services, request, &dates, route, &days)?,
        "asset_version" => asset_version(),
    ])
}

/// `onContentStart($event)` of the three classes.
pub(crate) fn content(page: &PageView<'_>) -> Result<String, Error> {
    let Some(route) = page.route else {
        return Ok(String::new());
    };
    if route == "report_project_details" {
        let parameters = php_array!["asset_version" => asset_version()];
        return page.render(
            "@ReportingGraphs/project_details_assets.html.twig",
            parameters,
        );
    }
    if route == "reporting" {
        let periods = PERIODS.map(|(route, period)| (route, Value::from(period)));
        let parameters = php_array![
            "periods" => PhpArray::from_iter(periods),
            "asset_version" => asset_version(),
        ];
        return page.render("@ReportingGraphs/report_overview.html.twig", parameters);
    }
    let Some(user) = page.user else {
        return Ok(String::new());
    };
    if !VIEWS.iter().any(|(view, _)| *view == route) || !(page.is_granted)(SEE_OWN, &Value::Null)? {
        return Ok(String::new());
    }
    let services = page.database.services();
    let request = services
        .as_ref()
        .and_then(|services| services.request_stack.get_main_request());
    let (Some(services), Some(request)) = (services, request) else {
        return Ok(String::new());
    };
    let values = chart_values(&services, &request, user, route);
    let values = values.map_err(|error| Error::from(exception(&error)))?;
    page.render("@ReportingGraphs/report_charts.html.twig", values)
}

/// `DashboardLinksSubscriber`: the report behind a box of the dashboard.
pub(crate) fn report_of_box(id: &str) -> Option<(&'static str, &'static str)> {
    Some(match id {
        "DurationToday" | "DurationWeek" => (SEE_OTHERS, USERS_WEEK),
        "DurationMonth" => (SEE_OTHERS, USERS_MONTH),
        "DurationYear" => (SEE_OTHERS, USERS_YEAR),
        "userDurationToday" | "userDurationWeek" => (SEE_OWN, USER_WEEK),
        "userDurationMonth" => (SEE_OWN, USER_MONTH),
        "userDurationYear" => (SEE_OWN, USER_YEAR),
        _ => return None,
    })
}
