//! `Controller/OvertimeReportController.php` and
//! `Controller/OvertimeAllReportController.php`.

use std::collections::BTreeMap;
use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::{Body, action, locale, redirect_to_route, render, signed_in, url};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{entities, property, sent_form, view_of, with_tabs};
use crate::form::{ALL_OVERTIME_FORM, OVERTIME_FORM};
use crate::people;
use crate::settings::Settings;
use crate::week::Weeks;
use crate::work::{DAY, date, durations_of_year};

const CLASS: &str = "KimaiPlugin\\ApprovalBundle\\Controller\\OvertimeReportController";
const ALL_CLASS: &str = "KimaiPlugin\\ApprovalBundle\\Controller\\OvertimeAllReportController";
const ALL_ROUTE: &str = "overtime_all_report";
const TAB: &str = "overtime_by_user";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let body: Body = of_user;
    Class::new(CLASS).with_method(action(services, CLASS, "overtimeByUser", vec![], body))
}

pub(crate) fn all_class(services: &Arc<Services>) -> Class {
    let body: Body = of_all;
    Class::new(ALL_CLASS).with_method(action(services, ALL_CLASS, "overtimeByUser", vec![], body))
}

/// `OvertimeReportController::overtimeByUser()`.
fn of_user(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let database = &services.database;
    let settings = Settings::load(database).map_err(throwable)?;
    if !settings.shows_overtime() {
        return redirect_to_route(services, request, crate::ROUTE);
    }
    let users = people::with_overtime(services)?;
    let users = entities(services, &users).map_err(throwable)?;
    let first = users.first().cloned().unwrap_or_default();
    let values = StdClass::object(php_array!["user" => first.clone()]);
    let options = php_array![
        "users" => PhpArray::list(users),
        "routePath" => url(services, ALL_ROUTE, PhpArray::new())?,
    ];
    let form = sent_form(services, request, OVERTIME_FORM, &values, options)?;
    let selected = property(&values, "user");
    let selected = if selected.is_null() { first } else { selected };
    let user = selected.as_object().map(User::from_entity).transpose();
    let user = user.map_err(throwable)?;
    let user = user.map_or_else(|| signed_in(services), Ok)?;
    let weeks = Weeks::new(database, &settings, locale(request));
    let entries = weeks.with_overtime(&user, None).map_err(throwable)?;
    let mut entries: Vec<Value> = entries.values().cloned().collect();
    entries.reverse();
    let parameters = php_array![
        "current_tab" => TAB,
        "form" => view_of(&form)?,
        "user" => selected,
        "weeklyEntries" => PhpArray::list(entries),
    ];
    let parameters = with_tabs(services, &settings, parameters)?;
    render(
        services,
        request,
        "@Approval/overtime_by_user.html.twig",
        parameters,
    )
}

/// `OvertimeAllReportController::overtimeByUser()`.
fn of_all(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let database = &services.database;
    let settings = Settings::load(database).map_err(throwable)?;
    if !settings.shows_overtime() {
        return redirect_to_route(services, request, crate::ROUTE);
    }
    let now = DateTimeImmutable::now();
    let values = StdClass::object(php_array!["date" => DateTime::object(now.clone())]);
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create(ALL_OVERTIME_FORM, values.clone(), PhpArray::new());
    let form = form.map_err(throwable)?;
    let is_valid = is_sent(request, &form)?;
    let day = date_of(&property(&values, "date")).filter(|_| is_valid);
    let day = day.unwrap_or(now);

    let users = people::with_overtime(services)?;
    let weeks = Weeks::new(database, &settings, locale(request));
    // The last submitted day of each user.
    let mut last: BTreeMap<i64, String> = BTreeMap::new();
    let mut order = Vec::new();
    for week in weeks.submitted(&users, None).map_err(throwable)? {
        let end = week.stored.map_or_default(|stored| stored.end);
        let known = last.entry(week.user).or_insert_with(|| {
            order.push((week.user, week.name));
            String::new()
        });
        if end > *known {
            *known = end;
        }
    }
    order.sort_by(|(_, a), (_, b)| compare(&a.as_str().into(), &b.as_str().into()));
    let mut entries = Vec::new();
    for (id, name) in order {
        let Some(user) = users.iter().find(|user| user.id() == id) else {
            continue;
        };
        let end = last.remove(&id).unwrap_or_default();
        let overtime = |day: &DateTimeImmutable| {
            let durations = durations_of_year(database, user, day)?;
            Ok(durations.as_ref().map_or(Value::Null, Value::from))
        };
        let of_last = date(&end).and_then(|end| overtime(&end));
        let entry = php_array![
            "userId" => id,
            "endDate" => end,
            "user" => name,
            "overtime" => of_last.map_err(throwable)?,
            "overtimeDate" => overtime(&day).map_err(throwable)?,
        ];
        entries.push(Value::from(entry));
    }
    let parameters = php_array![
        "current_tab" => TAB,
        "form" => view_of(&form)?,
        "weeklyEntries" => PhpArray::list(entries),
        "selectedDate" => day.format(DAY),
    ];
    let parameters = with_tabs(services, &settings, parameters)?;
    render(
        services,
        request,
        "@Approval/overtime_by_all.html.twig",
        parameters,
    )
}
