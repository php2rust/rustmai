//! `Controller/WeeklyTargetsController.php`.

use std::sync::Arc;

use kimai_rs::controller::reporting::{Values, sent_form};
use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::calculator::Summary;
use crate::date_format::DateFormat;
use crate::form::WEEK_FORM;

const CLASS: &str = "KimaiPlugin\\WeeklyTargetsBundle\\Controller\\WeeklyTargetsController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "report", vec![], report))
}

/// `report()`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_reporting")?;
    deny_access_unless_granted(services, "report:project")?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let this_week = dates.date("now").and_then(|now| dates.start_of_week(&now));
    let this_week = this_week.map_err(throwable)?;
    let values = Values::of(php_array!["date" => DateTime::object(this_week.clone())]);
    let form = sent_form(services, request, WEEK_FORM, &values, PhpArray::new())?;
    // An invalid date shows the current week.
    let date = date_of(&values.get("date")).unwrap_or(this_week);
    let week = [dates.start_of_week(&date), dates.end_of_week(&date)];
    let [begin, end] = week.map(|date| date.map_err(throwable));
    let (begin, end) = (begin?, end?);
    let summary = Summary::load(&services.database, user.id(), &begin, &end);
    let form = form.create_view(None).map_err(throwable)?;
    let format = DateFormat::of(&services.configuration);
    let parameters = php_array![
        "report_title" => "weekly_targets.title",
        "form" => view_object(&form),
        "begin" => format.date(&begin),
        "end" => format.date(&end),
        "report" => summary.map_err(throwable)?.value(),
    ];
    render(
        services,
        request,
        "@WeeklyTargets/report.html.twig",
        parameters,
    )
}
