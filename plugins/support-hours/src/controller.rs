//! `Controller/SupportHoursReportController.php` and
//! `Controller/SupportHoursSettingsController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::UPDATE_SUCCESS;
use kimai_rs::controller::{
    action, attachment, deny_access_unless_granted, flash, has_token, locale, number_of,
    redirect_to_route, render, signed_in,
};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::period::Period;
use crate::report::{Report, count};
use crate::settings::{
    Choice, Settings, customers, ids, is_email, list, matching, projects, split_list,
};
use crate::workbook::{CONTENT_TYPE, file, file_name};
use crate::{REPORT, SETTINGS};

const REPORT_CLASS: &str =
    "KimaiPlugin\\SupportHoursBundle\\Controller\\SupportHoursReportController";
const SETTINGS_CLASS: &str =
    "KimaiPlugin\\SupportHoursBundle\\Controller\\SupportHoursSettingsController";
const TITLE: &str = "support_hours.title";
/// The token of the settings, which has the name of their page.
const TOKEN: &str = SETTINGS;
const PER_PAGE: usize = 50;
const UNPROCESSABLE: i64 = 422;

pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    vec![
        Class::new(REPORT_CLASS)
            .with_method(action(services, REPORT_CLASS, "report", vec![], report))
            .with_method(action(services, REPORT_CLASS, "export", vec![], export)),
        Class::new(SETTINGS_CLASS)
            .with_method(action(services, SETTINGS_CLASS, "edit", vec![], edit))
            .with_method(action(services, SETTINGS_CLASS, "save", vec![], save)),
    ]
}

/// The attributes `#[IsGranted]` of a class.
fn check(services: &Services, permission: &str) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "view_reporting")?;
    deny_access_unless_granted(services, permission)
}

/// The numbers in a field for some values.
fn numbers(fields: &PhpArray, name: &str) -> Vec<i64> {
    let values = match fields.get(&Key::from(name)) {
        Some(Value::Array(values)) => values.values().cloned().collect(),
        Some(value) => vec![value.clone()],
        None => Vec::new(),
    };
    let texts = values.iter().filter(|value| value.as_array().is_none());
    ids(texts.filter_map(text))
}

/// `resolvePeriod($request)`: the period, and the text of an error.
fn period(
    services: &Services,
    request: &RequestHandle,
) -> Result<(Period, Option<&'static str>), Throwable> {
    let field = |name: &str| {
        let value = request.with(|request| request.query().get(name, Value::Null));
        let value = value.map_err(throwable)?;
        Ok::<_, Throwable>(text(&value).unwrap_or_default())
    };
    let user = signed_in(services)?;
    let (month, from, to) = (field("month")?, field("from")?, field("to")?);
    let read = || {
        let today = DateTimeFactory::for_user(&user)?.date("today")?;
        let zone = today.get_timezone();
        let (period, error) = if !from.is_empty() || !to.is_empty() {
            match Period::of_days(&from, &to, &zone) {
                Ok(period) => (period, "support_hours.error.invalid_range"),
                Err(_) => (None, "support_hours.error.reversed_range"),
            }
        } else if month.is_empty() {
            return Ok((Period::last_month(&today)?, None));
        } else {
            let period = Period::of_month(&month, &zone)?;
            (period, "support_hours.error.invalid_month")
        };
        Ok::<_, Thrown>(match period {
            Some(period) => (period, None),
            None => (Period::last_month(&today)?, Some(error)),
        })
    };
    read().map_err(throwable)
}

/// `selectedCustomers($request)`.
fn selected(request: &RequestHandle) -> Vec<i64> {
    request.with(|request| numbers(request.query().all(), "customers"))
}

/// `report($request)`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, REPORT)?;
    let template = "@SupportHours/report.html.twig";
    let settings = Settings::of(services);
    if !settings.has_criterion() {
        let parameters = php_array!["report_title" => TITLE, "configured" => false];
        return render(services, request, template, parameters);
    }
    let (period, error) = period(services, request)?;
    let all = Report::new(&services.database, &settings, &period).map_err(throwable)?;
    // Only the customers with support in this period can be selected.
    let options = PhpArray::list(all.customers().iter().map(|customer| {
        let option = php_array!["id" => customer.id, "name" => customer.name];
        Value::from(option)
    }));
    let selected = selected(request);
    let report = all.only(&selected);

    let pages = report.entries().len().div_ceil(PER_PAGE).max(1);
    let page = request.with(|request| number_of(request.query(), "page"))?;
    let page = usize::try_from(page).unwrap_or(1).clamp(1, pages);
    let first = (page - 1) * PER_PAGE;
    let mut query = period.query();
    query.insert("customers", list(&selected).into());
    let parameters = php_array![
        "report_title" => TITLE,
        "configured" => true,
        "report" => report.value(),
        "period" => period.value(),
        "period_label" => period.label(&locale(request)).map_err(throwable)?,
        "error" => error.map_or(Value::Null, Value::from),
        "customer_options" => options,
        "selected_customers" => list(&selected),
        "query" => query,
        "page_entries" => report.page(first, PER_PAGE),
        "page" => count(page),
        "pages" => count(pages),
        "first_index" => count(first + 1),
    ];
    render(services, request, template, parameters)
}

/// `export($request)`.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, REPORT)?;
    let (period, _) = period(services, request)?;
    let settings = Settings::of(services);
    let report = Report::new(&services.database, &settings, &period).map_err(throwable)?;
    let report = report.only(&selected(request));
    let locale = locale(request);
    let content = file(&report, &locale).map_err(throwable)?;
    let name = file_name(&period, &locale).map_err(throwable)?;
    attachment(content, &name, CONTENT_TYPE)
}

/// `edit()`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, SETTINGS)?;
    settings_page(services, request, &Settings::of(services), PhpArray::new())
}

/// `renderSettings($values, $errors, $status)`.
fn settings_page(
    services: &Arc<Services>,
    request: &RequestHandle,
    shown: &Settings,
    errors: PhpArray,
) -> Result<Response, Throwable> {
    let has_errors = !errors.is_empty();
    let database = &services.database;
    let projects = projects(database).map_err(throwable)?;
    let customers = customers(database).map_err(throwable)?;
    let options = projects.iter().map(|project| project.choice.value());
    let parameters = php_array![
        "report_title" => TITLE,
        "values" => shown.value(),
        "errors" => errors,
        "project_options" => PhpArray::list(options),
        "customer_options" => PhpArray::list(customers.iter().map(Choice::value)),
        "matching_projects" => matching(&Settings::of(services), &projects),
    ];
    let template = "@SupportHours/settings.html.twig";
    let mut response = render(services, request, template, parameters)?;
    if has_errors {
        response
            .set_status_code(UNPROCESSABLE, None)
            .map_err(throwable)?;
    }
    Ok(response)
}

/// `save($request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services, SETTINGS)?;
    if !has_token(services, request, TOKEN)? {
        flash(request, "error", "action.csrf.error")?;
        return redirect_to_route(services, request, SETTINGS);
    }
    let posted = request.with(|request| request.request().all().clone());
    let items = |name: &str| {
        let list = posted.get(&Key::from(name));
        let list = list.filter(|list| list.as_array().is_none()).and_then(text);
        split_list(&list.unwrap_or_default())
    };
    let settings = Settings {
        recipients: items("recipients"),
        names: items("project_names"),
        projects: numbers(&posted, "project_ids"),
        customers: numbers(&posted, "customer_ids"),
    };
    let errors = errors(services, &settings).map_err(throwable)?;
    if !errors.is_empty() {
        let errors = errors.into_iter().map(|(name, values)| {
            let key = format!("support_hours.settings.error.{name}");
            Value::from(php_array!["key" => key, "params" => values])
        });
        return settings_page(services, request, &settings, PhpArray::list(errors));
    }
    settings.save(&services.database).map_err(throwable)?;
    flash(request, "success", UPDATE_SUCCESS)?;
    redirect_to_route(services, request, SETTINGS)
}

/// The names of the texts about wrong settings, with their values.
fn errors(
    services: &Services,
    settings: &Settings,
) -> Result<Vec<(&'static str, PhpArray)>, Thrown> {
    let mut errors = Vec::new();
    let addresses = settings.recipients.iter().map(String::as_str);
    let wrong: Vec<_> = addresses.filter(|address| !is_email(address)).collect();
    if !wrong.is_empty() {
        let values = php_array!["%emails%" => wrong.join(", ")];
        errors.push(("invalid_emails", values));
    }
    let known: Vec<_> = projects(&services.database)?
        .iter()
        .map(|project| project.choice.id)
        .collect();
    let are_projects = settings.projects.iter().all(|id| known.contains(id));
    let known: Vec<_> = customers(&services.database)?
        .iter()
        .map(|customer| customer.id)
        .collect();
    if !are_projects || !settings.customers.iter().all(|id| known.contains(id)) {
        errors.push(("unknown_ids", PhpArray::new()));
    }
    if !settings.has_criterion() {
        errors.push(("no_criterion", PhpArray::new()));
    }
    Ok(errors)
}
