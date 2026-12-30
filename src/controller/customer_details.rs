//! `detailsAction()`, `projectsAction()`, `addCommentAction()`,
//! `addRateAction()` and `editRateAction()` of
//! `src/Controller/CustomerController.php`: the page of one customer.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{
    DateTimeImmutable, DateTimeZone, date_default_timezone_get,
};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;

use super::customer::page_setup;
use super::customer_form::{
    customer_url, flash_thrown, granted_customer, redirect_to_details, show, signed_in,
};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, is_sent};
use super::timesheet_form::find;
use super::{deny_access_unless_granted_on, flash, render, url};
use crate::budget::{Owner, Statistic};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::{id, read_text, related, write};
use crate::doctrine::getters::is_monthly_budget;
use crate::doctrine::mapping::{CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_RATE, USER};
use crate::error::throwable;
use crate::form::customer::{CUSTOMER_COMMENT_FORM, CUSTOMER_RATE_FORM};
use crate::repository::{customer as repository, project};
use crate::services::Services;
use crate::user::User;

/// The number of projects on the page of a customer.
const PROJECTS: i64 = 5;
/// `TimesheetQuery::STATE_NOT_EXPORTED`.
const NOT_EXPORTED: i64 = 5;

/// Entities as an array of PHP.
fn list(entities: Vec<Object>) -> Value {
    Value::Array(PhpArray::list(entities.into_iter().map(Value::Object)))
}

/// The time now for the signed-in user.
fn now(user: &User) -> Result<DateTimeImmutable, Throwable> {
    let dates = DateTimeFactory::for_user(user).map_err(throwable)?;
    dates.date("now").map_err(throwable)
}

/// The time now where the customer is.
fn time_of(customer: &Object) -> Result<Value, Thrown> {
    let zone = match read_text(customer, "timezone")?.as_str() {
        "" => date_default_timezone_get(),
        zone => DateTimeZone::new(zone).map_err(|error| thrown(&error))?,
    };
    let now = DateTimeImmutable::now().set_timezone(&zone);
    Ok(DateTime::object(now))
}

/// The addresses of the export and of the invoices with the open records of
/// the customer, for a user who can use them.
fn links(services: &Services, customer: &Object) -> Result<[Value; 2], Throwable> {
    let id = id(customer).map_err(throwable)?;
    let query = || {
        php_array![
            "customers[]" => id,
            "projects[]" => "",
            "daterange" => "",
            "exported" => NOT_EXPORTED,
        ]
    };
    let mut links = [Value::Null, Value::Null];
    if services.is_granted("create_export")? {
        let mut query = query();
        query.insert("preview", true.into());
        query.insert("billable", true.into());
        links[0] = url(services, "export", query)?;
    }
    if services.is_granted("view_invoice")? {
        let mut query = query();
        query.insert("billable", true.into());
        links[1] = url(services, "invoice", query)?;
    }
    Ok(links)
}

/// `getBudgetStatisticModel($customer, $today)`, for a user who sees a
/// budget.
fn statistic(
    services: &Services,
    customer: &Object,
    now: &DateTimeImmutable,
) -> Result<Value, Throwable> {
    let value = Value::Object(customer.clone());
    if !services.is_granted_on("budget", &value)? && !services.is_granted_on("time", &value)? {
        return Ok(Value::Null);
    }
    let load = || {
        let month = is_monthly_budget(customer)?.then_some(now);
        Statistic::load(&services.database, Owner::Customer, id(customer)?, month)
    };
    load().map(|statistic| statistic.value()).map_err(throwable)
}

/// The teams of the customer, for a user who can know them.
fn teams(services: &Services, customer: &Object) -> Result<Value, Throwable> {
    let value = Value::Object(customer.clone());
    let is_visible = services.is_granted_on("permissions", &value)?
        || services.is_granted_on("details", &value)?
        || services.is_granted("view_team")?;
    if !is_visible {
        return Ok(Value::Null);
    }
    let manager = services.database.manager().map_err(throwable)?;
    repository::teams(manager, customer)
        .map(list)
        .map_err(throwable)
}

/// A new comment of the user, and `getCommentForm($comment)`.
fn comment_form(
    services: &Services,
    request: &RequestHandle,
    user: &User,
    customer: &Object,
) -> Result<(Object, FormRef), Throwable> {
    let comment = construct(CUSTOMER_COMMENT, &[Value::Object(customer.clone())]);
    let comment = comment.map_err(throwable)?;
    let author = find(services, USER, user.id())?;
    write(&comment, "createdBy", Value::Object(author)).map_err(throwable)?;
    let options = php_array![
        "action" => customer_url(services, "customer_comment_add", customer)?,
        "method" => "POST",
    ];
    let form = services
        .form_factory(request, user)?
        .create(
            CUSTOMER_COMMENT_FORM,
            Value::Object(comment.clone()),
            options,
        )
        .map_err(throwable)?;
    Ok((comment, form))
}

/// `detailsAction($customer)`.
pub(super) fn details(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = granted_customer(services, arguments, "view")?;
    let value = Value::Object(customer.clone());
    let user = signed_in(services)?;
    let manager = services.database.manager().map_err(throwable)?;
    let now = now(&user)?;
    let [export_url, invoice_url] = links(services, &customer)?;
    let rates = if services.is_granted_on("edit", &value)? {
        repository::rates(manager, &customer).map_err(throwable)?
    } else {
        Vec::new()
    };
    let stats = statistic(services, &customer, &now)?;
    let (comments, comment_form) = if services.is_granted_on("comments", &value)? {
        let comments = repository::comments(manager, &customer).map_err(throwable)?;
        let (_, form) = comment_form(services, request, &user, &customer)?;
        let view = form.create_view(None).map_err(throwable)?;
        (list(comments), view_object(&view))
    } else {
        (Value::Null, Value::Null)
    };
    let teams = teams(services, &customer)?;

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
        // Only plugins add boxes.
        "boxes" => PhpArray::new(),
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

/// `addCommentAction($customer)`.
pub(super) fn add_comment(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = granted_customer(services, arguments, "comments")?;
    let user = signed_in(services)?;
    let (comment, form) = comment_form(services, request, &user, &customer)?;
    if is_sent(request, &form)?
        && let Err(error) = services.database.store(&comment)
    {
        flash_thrown(request, &error, UPDATE_ERROR)?;
    }
    redirect_to_details(services, &customer)
}

/// `rateFormAction($customer, $rate, $formUrl)`.
fn save_rate(
    services: &Arc<Services>,
    request: &RequestHandle,
    customer: &Object,
    rate: &Object,
    action: Value,
) -> Result<Response, Throwable> {
    let options = php_array!["action" => action, "method" => "POST"];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(CUSTOMER_RATE_FORM, Value::Object(rate.clone()), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.database.store(rate) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_details(services, customer);
            }
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
    }
    show(
        services,
        request,
        "customer/form.html.twig",
        customer,
        &form,
    )
}

/// `addRateAction($customer)`.
pub(super) fn add_rate(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = granted_customer(services, arguments, "edit")?;
    let rate = construct(CUSTOMER_RATE, &[]).map_err(throwable)?;
    write(&rate, "customer", Value::Object(customer.clone())).map_err(throwable)?;
    let action = customer_url(services, "admin_customer_rate_add", &customer)?;
    save_rate(services, request, &customer, &rate, action)
}

/// `editRateAction($customer, $rate)`.
pub(super) fn edit_rate(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let rate_id = arguments.get(2).map_or(0, to_int);
    // The arguments are entities before a permission is necessary.
    let customer = find(services, CUSTOMER, arguments.get(1).map_or(0, to_int))?;
    let rate = find(services, CUSTOMER_RATE, rate_id)?;
    deny_access_unless_granted_on(services, "edit", &Value::Object(customer.clone()))?;
    let customer_id = id(&customer).map_err(throwable)?;
    let owner = related(&rate, "customer").map_err(throwable)?;
    let owner_id = owner.as_ref().map(id).transpose().map_err(throwable)?;
    if owner_id != Some(customer_id) {
        let message = "Trying to edit rate and customer that do not belong together.";
        return Err(throwable(SecurityError::access_denied(message)));
    }
    let parameters = php_array!["id" => customer_id, "rate" => rate_id];
    let action = url(services, "admin_customer_rate_edit", parameters)?;
    save_rate(services, request, &customer, &rate, action)
}
