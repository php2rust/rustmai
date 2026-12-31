//! `Controller/CustomerMonthlyActivityController.php`.

use std::sync::Arc;

use kimai_rs::controller::reporting::{Values, month, sent_form, template_file, users};
use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, start_of_month};
use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::ACTIVITY;
use kimai_rs::error::throwable;
use kimai_rs::reporting::statistic::Unit;
use kimai_rs::repository::find_by_ids;
use kimai_rs::repository::statistic::{StatisticQuery, by_user_and_work};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::form::REPORT_FORM;
use crate::totals::Totals;

const CLASS: &str =
    "KimaiPlugin\\UserActivityReportBundle\\Controller\\CustomerMonthlyActivityController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "report", vec![], report))
        .with_method(action(services, CLASS, "export", vec![], export))
        .with_method(action(services, CLASS, "reportGrouped", vec![], grouped))
        .with_method(action(
            services,
            CLASS,
            "exportGrouped",
            vec![],
            export_grouped,
        ))
}

/// `report()`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = parameters(services, request, false)?;
    let template = "@UserActivityReport/monthly_activities.html.twig";
    render(services, request, template, parameters)
}

/// `export()`.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = parameters(services, request, false)?;
    let template = "@UserActivityReport/monthly_activities_export.html.twig";
    template_file(services, request, template, parameters, "user-activity")
}

/// `reportGrouped()`.
fn grouped(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = parameters(services, request, true)?;
    let template = "@UserActivityReport/monthly_activities_grouped.html.twig";
    render(services, request, template, parameters)
}

/// `exportGrouped()`.
fn export_grouped(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = parameters(services, request, true)?;
    let template = "@UserActivityReport/monthly_activities_grouped_export.html.twig";
    let name = "user-activity-grouped";
    template_file(services, request, template, parameters, name)
}

/// `getData(…)`, and `buildGroupedData($data)` for the page with the groups.
fn parameters(
    services: &Arc<Services>,
    request: &RequestHandle,
    is_grouped: bool,
) -> Result<PhpArray, Throwable> {
    deny_access_unless_granted(services, "report:customer")?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let first = dates.date("now").and_then(|now| start_of_month(&now));
    let first = first.map_err(throwable)?;
    let values = Values::of(php_array![
        "date" => DateTime::object(first),
        "team" => Value::Null,
        "project" => Value::Null,
        "sumType" => "duration",
        "decimal" => false,
    ]);
    let form = sent_form(services, request, REPORT_FORM, &values, PhpArray::new())?;
    // With an error in the form, the page shows all users of this month.
    let (date, team) = if form.is_valid().map_err(throwable)? {
        (values.get("date"), values.get("team"))
    } else {
        (Value::Null, Value::Null)
    };
    let [begin, end] = month(&dates, &date).map_err(throwable)?;
    let project = values.get("project");
    let project = project.as_object().map(id).transpose().map_err(throwable)?;

    let all = users(services, &team)?;
    let query = StatisticQuery {
        unit: Unit::Day,
        begin: &begin,
        end: &end,
        users: &all,
        project,
        viewer: &services.viewer(&user)?,
    };
    let work = by_user_and_work(&services.database, &query).map_err(throwable)?;
    let totals = Totals::new(&all, &work);
    let manager = services.database.manager().map_err(throwable)?;
    let activities = find_by_ids(manager, ACTIVITY, &totals.activities(), &[]);
    let activities = activities.map_err(throwable)?;
    let ids: Result<Vec<_>, _> = activities.iter().map(id).collect();
    let keys = ids.map_err(throwable)?.into_iter().map(Key::Int);
    let entities = activities.iter().cloned().map(Value::Object);

    let working = totals.users();
    let working = working.iter().filter_map(|wanted| {
        let user = all.iter().find(|(id, _)| id == wanted);
        user.map(|(_, user)| user.clone())
    });
    let view = form.create_view(None).map_err(throwable)?;
    let mut parameters = php_array![
        "report_title" => "report_user_monthly_activity",
        "export_route" => "report_customer_monthly_activity_export",
        "form" => view_object(&view),
        "date" => DateTime::object(begin),
        "sumType" => values.get("sumType"),
        "users" => PhpArray::list(working),
        "activities" => keys.zip(entities).collect::<PhpArray>(),
        "activityTotals" => totals.value(),
        "hasData" => !all.is_empty(),
        "decimal" => values.get("decimal"),
    ];
    if is_grouped {
        let groups = totals.grouped(&activities).map_err(throwable)?;
        let route = "report_customer_monthly_activity_grouped_export";
        parameters.insert("export_route", route.into());
        let title = "report_user_monthly_activity_grouped";
        parameters.insert("report_title", title.into());
        parameters.insert("groupOrder", groups.order());
        parameters.insert("groupedTotals", groups.value());
    }
    Ok(parameters)
}
