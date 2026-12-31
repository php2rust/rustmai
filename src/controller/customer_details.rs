//! `detailsAction()` and `projectsAction()` of
//! `src/Controller/CustomerController.php`: the page of one customer.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{
    DateTimeImmutable, DateTimeZone, date_default_timezone_get,
};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::customer::{COMMENTS, PAGES, page_setup};
use super::entity_pages::{EntityPages, can_see_teams, export_links, list, now, signed_in};
use super::timesheet_form::find;
use super::{deny_access_unless_granted_on, render};
use crate::doctrine::entity::read_text;
use crate::doctrine::mapping::CUSTOMER;
use crate::error::throwable;
use crate::own_field;
use crate::plugin::{self, DetailsPage};
use crate::repository::{customer as repository, project};
use crate::services::Services;

/// The number of projects on the page of a customer.
const PROJECTS: i64 = 5;

/// The time now where the customer is.
fn time_of(customer: &Object) -> Result<Value, Thrown> {
    let zone = match read_text(customer, "timezone")?.as_str() {
        "" => date_default_timezone_get(),
        zone => DateTimeZone::new(zone).map_err(|error| thrown(&error))?,
    };
    let now = DateTimeImmutable::now().set_timezone(&zone);
    Ok(DateTime::object(now))
}

/// `detailsAction($customer)`.
pub(super) fn details(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = PAGES.granted(services, arguments, "view")?;
    own_field::load(&services.configuration, &customer).map_err(throwable)?;
    let value = Value::Object(customer.clone());
    let user = signed_in(services)?;
    let manager = services.database.manager().map_err(throwable)?;
    let now = now(&user)?;
    let [export_url, invoice_url] = export_links(services, &customer, &Value::from(""))?;
    let rates = if services.is_granted_on("edit", &value)? {
        repository::rates(manager, &customer).map_err(throwable)?
    } else {
        Vec::new()
    };
    let stats = PAGES.statistic(services, &customer, &now)?;
    let (comments, comment_form) = if services.is_granted_on("comments", &value)? {
        let comments = repository::comments(manager, &customer).map_err(throwable)?;
        let (_, form) = EntityPages::comment_form(&COMMENTS, services, request, &user, &customer)?;
        let view = form.create_view(None).map_err(throwable)?;
        (list(comments), view_object(&view))
    } else {
        (Value::Null, Value::Null)
    };
    let teams = if can_see_teams(services, &customer)? {
        list(repository::teams(manager, &customer).map_err(throwable)?)
    } else {
        Value::Null
    };

    let payload = php_array!["customer" => value.clone()];
    let page = page_setup().with_entity_actions("customer", "customer_details", payload);
    let parameters = php_array![
        "page_setup" => page.value(),
        "customer" => value,
        "comments" => comments,
        "commentForm" => comment_form,
        "attachments" => PhpArray::new(),
        "stats" => stats,
        "teams" => teams,
        "customer_now" => time_of(&customer).map_err(throwable)?,
        "rates" => list(rates),
        "now" => DateTime::object(now),
        "boxes" => plugin::boxes(&DetailsPage::Customer(&customer)),
        "export_url" => export_url,
        "invoice_url" => invoice_url,
    ];
    render(services, request, "customer/details.html.twig", parameters)
}

/// `projectsAction($customer, $page)`: the box with the projects. The page of
/// the customer has it, and a script loads the other pages of the box.
pub(super) fn projects(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    // The address has the name `id`, and the page has the name `customer`.
    let mut ids = arguments.iter().skip(1).take(2);
    let id = ids.find(|id| !id.is_null()).map_or(0, to_int);
    let customer = find(services, CUSTOMER, id)?;
    let value = Value::Object(customer.clone());
    deny_access_unless_granted_on(services, "view", &value)?;
    let user = signed_in(services)?;
    let page = arguments.get(3).map_or(1, to_int);
    let manager = services.database.manager().map_err(throwable)?;
    let viewer = services.viewer(&user)?;
    let projects = project::page_of_customer(manager, &viewer, &customer, PROJECTS, page);
    let parameters = php_array![
        "customer" => value,
        "projects" => Value::new_object(projects.map_err(throwable)?),
        "page" => page,
        "now" => DateTime::object(now(&user)?),
    ];
    let template = "customer/embed_projects.html.twig";
    render(services, request, template, parameters)
}
