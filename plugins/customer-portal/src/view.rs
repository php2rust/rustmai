//! `Controller/ViewController.php`: the pages for a guest.

use std::sync::Arc;

use kimai_rs::budget::{Budget, Owner};
use kimai_rs::controller::{Body, action, find, number_of, redirect_to, render, url};
use kimai_rs::doctrine::entity::{id_of, read, read_text, related, text};
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{
    DateTimeImmutable, DateTimeZone, date_default_timezone_get,
};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use crate::entity::shows;
use crate::{repository, service};

const CLASS: &str = "KimaiPlugin\\CustomerPortalBundle\\Controller\\ViewController";
const DEFAULT_CURRENCY: &str = "EUR";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let key = || Parameter::new("shareKey").typed("string");
    let project = vec![key(), Parameter::new("project")];
    Class::new(CLASS)
        .with_method(method("indexAction", vec![key()], index))
        .with_method(method("viewCustomerAction", vec![key()], old_address))
        .with_method(method(
            "viewCustomerProjectAction",
            project,
            customer_project,
        ))
}

fn not_found(message: &str) -> Throwable {
    throwable(HttpException::not_found(HttpArgs::message(message)))
}

/// The portal with the key in the address.
fn portal_of(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let key = arguments.get(1).and_then(text).unwrap_or_default();
    let portal = repository::find_by_key(&services.database, &key).map_err(throwable)?;
    portal.ok_or_else(|| not_found("The portal does not exist."))
}

/// The page that asks for the password, if the guest did not give it yet.
fn password_page(
    services: &Arc<Services>,
    request: &RequestHandle,
    portal: &Object,
) -> Result<Option<Response>, Throwable> {
    let given = request.with(|request| request.request().get("spt-password", Value::Null));
    let given = text(&given.map_err(throwable)?);
    if service::has_access(services, request, portal, given.as_deref())? {
        return Ok(None);
    }
    let is_wrong = given.is_some()
        && request
            .with_mut(|request| request.is_method("POST"))
            .map_err(throwable)?;
    let parameters = php_array!["invalidPassword" => is_wrong];
    let page = "@CustomerPortal/view/auth.html.twig";
    render(services, request, page, parameters).map(Some)
}

/// `indexAction($sharedPortal)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let portal = portal_of(services, arguments)?;
    if let Some(page) = password_page(services, request, &portal)? {
        return Ok(page);
    }
    if let Some(customer) = related(&portal, "customer").map_err(throwable)? {
        return customer_view(services, request, &portal, &customer);
    }
    match related(&portal, "project").map_err(throwable)? {
        Some(project) => project_view(services, request, &portal, &project),
        None => Err(not_found(
            "Invalid shared portal: neither customer nor project is set",
        )),
    }
}

/// `viewCustomerProjectAction($sharedPortal, $project)`: a project of the
/// customer.
fn customer_project(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let portal = portal_of(services, arguments)?;
    let project = find(services, PROJECT, arguments.get(2).map_or(0, to_int))?;
    let customer = |entity: &Object| -> Result<Option<i64>, Throwable> {
        let customer = related(entity, "customer").map_err(throwable)?;
        let id = customer.as_ref().map(id_of).transpose();
        Ok(id.map_err(throwable)?.flatten())
    };
    if customer(&project)? != customer(&portal)? {
        let message = "Requested project does not match customer";
        return Err(throwable(SecurityError::access_denied(message)));
    }
    if let Some(page) = password_page(services, request, &portal)? {
        return Ok(page);
    }
    project_view(services, request, &portal, &project)
}

/// `viewCustomerAction($sharedPortal)`: an old address of the portal.
fn old_address(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let portal = portal_of(services, arguments)?;
    let key = read(&portal, "shareKey").map_err(throwable)?;
    let url = url(
        services,
        "customer_portal_view",
        php_array!["shareKey" => key],
    )?;
    redirect_to(text(&url).unwrap_or_default(), 302)
}

/// The month and the view that the guest selected.
struct Selection {
    year: i64,
    month: i64,
    details: String,
}

impl Selection {
    fn of(request: &RequestHandle) -> Result<Self, Throwable> {
        let now = DateTimeImmutable::now();
        request.with(|request| {
            let query = request.query();
            let number = |name: &str, format: &str| {
                if query.has(name) {
                    number_of(query, name)
                } else {
                    Ok(to_int(&now.format(format).into()))
                }
            };
            let details = query.get("details", "table".into()).map_err(throwable)?;
            Ok(Self {
                year: number("year", "Y")?,
                month: number("month", "n")?,
                details: text(&details).unwrap_or_default(),
            })
        })
    }
}

/// The time now where the customer is.
fn now_of(customer: Option<&Object>) -> Result<DateTimeImmutable, Thrown> {
    let zone = customer.map(|customer| read_text(customer, "timezone"));
    let zone = match zone.transpose()?.as_deref() {
        None | Some("") => date_default_timezone_get(),
        Some(zone) => DateTimeZone::new(zone).map_err(|error| thrown(&error))?,
    };
    Ok(DateTimeImmutable::now().set_timezone(&zone))
}

/// The parameters that the two pages have in common.
fn parameters(
    services: &Services,
    portal: &Object,
    selection: &Selection,
    project: Option<&Object>,
) -> Result<PhpArray, Thrown> {
    let (database, year, month) = (&services.database, selection.year, selection.month);
    let records = repository::time_records(database, portal, (year, month), project)?;
    let rate: f64 = records.iter().map(|record| record.rate).sum();
    let duration: i64 = records.iter().map(|record| record.duration).sum();
    let records = records
        .into_iter()
        .map(super::time_record::TimeRecord::value);
    let records = PhpArray::list(records);
    let per_month = if shows(portal, "annualChartVisible")? {
        repository::chart_stats(database, portal, (year, None), project)?
    } else {
        Value::Null
    };
    let has_month_chart = shows(portal, "monthlyChartVisible")?;
    let per_day = if has_month_chart && selection.details == "chart" {
        repository::chart_stats(database, portal, (year, Some(month)), project)?
    } else {
        Value::Null
    };
    Ok(php_array![
        "portal" => Value::Object(portal.clone()),
        "timeRecords" => records,
        "rateSum" => rate,
        "durationSum" => duration,
        "year" => year,
        "month" => month,
        "statsPerMonth" => per_month,
        "monthlyChartVisible" => has_month_chart,
        "statsPerDay" => per_day,
        "detailsMode" => selection.details.as_str(),
    ])
}

/// The budgets of some entities.
fn budgets(
    services: &Services,
    owner: Owner,
    entities: &[Object],
    now: &DateTimeImmutable,
) -> Result<Vec<Value>, Thrown> {
    let budgets = Budget::load_all(&services.database, owner, entities, now)?;
    budgets.iter().map(|(_, budget)| budget.value()).collect()
}

/// `renderCustomerView($sharedPortal, $request)`.
fn customer_view(
    services: &Arc<Services>,
    request: &RequestHandle,
    portal: &Object,
    customer: &Object,
) -> Result<Response, Throwable> {
    let selection = Selection::of(request)?;
    let load = || -> Result<PhpArray, Thrown> {
        let mut parameters = parameters(services, portal, &selection, None)?;
        let now = now_of(Some(customer))?;
        let own = std::slice::from_ref(customer);
        let stats = budgets(services, Owner::Customer, own, &now)?;
        let projects = repository::projects(&services.database, portal)?;
        let project_stats = budgets(services, Owner::Project, &projects, &now)?;
        parameters.insert("customer", Value::Object(customer.clone()));
        parameters.insert("currency", read(customer, "currency")?);
        parameters.insert("stats", stats.into_iter().next().unwrap_or_default());
        parameters.insert("projectStats", PhpArray::list(project_stats).into());
        Ok(parameters)
    };
    let page = "@CustomerPortal/view/customer.html.twig";
    render(services, request, page, load().map_err(throwable)?)
}

/// `renderProjectView($sharedProject, $project, $request)`.
fn project_view(
    services: &Arc<Services>,
    request: &RequestHandle,
    portal: &Object,
    project: &Object,
) -> Result<Response, Throwable> {
    let selection = Selection::of(request)?;
    let load = || -> Result<PhpArray, Thrown> {
        let mut parameters = parameters(services, portal, &selection, Some(project))?;
        let customer = related(project, "customer")?;
        let now = now_of(customer.as_ref())?;
        let currency = match &customer {
            Some(customer) => read(customer, "currency")?,
            None => DEFAULT_CURRENCY.into(),
        };
        let own = std::slice::from_ref(project);
        let stats = budgets(services, Owner::Project, own, &now)?;
        parameters.insert("project", Value::Object(project.clone()));
        parameters.insert("currency", currency);
        parameters.insert("stats", stats.into_iter().next().unwrap_or_default());
        Ok(parameters)
    };
    let page = "@CustomerPortal/view/project.html.twig";
    render(services, request, page, load().map_err(throwable)?)
}
