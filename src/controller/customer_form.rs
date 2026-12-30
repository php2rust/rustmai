//! `create()`, `edit()`, `permissions()`, `createTeam()` and `delete()` of
//! `src/Controller/CustomerController.php`: the pages with a form for one
//! customer.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_doctrine_bridge::form::values::QueryBuilderObject;
use symfony_form::extension::core::types::form_type;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::customer::{ROUTE, page_setup};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, flash_error, is_sent, show_save_error};
use super::timesheet_form::find;
use super::{
    deny_access_unless_granted, deny_access_unless_granted_on, flash, redirect_to,
    redirect_to_route, render, url,
};
use crate::budget::{Owner, Statistic};
use crate::customer::link;
use crate::doctrine::entity::{id, id_of, read_text};
use crate::doctrine::mapping::{CUSTOMER, USER};
use crate::error::{message, throwable};
use crate::form::customer::{CUSTOMER_EDIT_FORM, CUSTOMER_TEAM_PERMISSION_FORM};
use crate::form::select::CUSTOMER_TYPE;
use crate::form::team::TEAM_EDIT_FORM;
use crate::repository::choices;
use crate::services::Services;
use crate::team::add_teamlead;
use crate::team::service::TeamService;
use crate::user::User;

/// The page of a customer.
const DETAILS: &str = "customer_details";

/// The customer of the argument `id`.
fn find_customer(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    find(services, CUSTOMER, id)
}

/// The customer of the argument `id`, if the user has the permission for it.
pub(super) fn granted_customer(
    services: &Services,
    arguments: &[Value],
    attribute: &str,
) -> Result<Object, Throwable> {
    let customer = find_customer(services, arguments)?;
    deny_access_unless_granted_on(services, attribute, &Value::Object(customer.clone()))?;
    Ok(customer)
}

/// `getUser()` of a page for users.
pub(super) fn signed_in(services: &Services) -> Result<User, Throwable> {
    let user = services.current_user()?;
    user.ok_or_else(|| message("the form needs a user"))
}

/// The address of a page of a stored customer.
pub(super) fn customer_url(
    services: &Services,
    route: &str,
    customer: &Object,
) -> Result<Value, Throwable> {
    let id = id(customer).map_err(throwable)?;
    url(services, route, php_array!["id" => id])
}

/// `redirectToRoute('customer_details', …)`.
pub(super) fn redirect_to_details(
    services: &Services,
    customer: &Object,
) -> Result<Response, Throwable> {
    let url = customer_url(services, DETAILS, customer)?;
    redirect_to(url.to_php_string().unwrap_or_default(), 302)
}

/// `redirectToRouteAfterCreate('customer_details', …)`: the script of a
/// dialog reads the address from the header.
fn redirect_after_create(services: &Services, customer: &Object) -> Result<Response, Throwable> {
    let url = customer_url(services, DETAILS, customer)?;
    let url = url.to_php_string().unwrap_or_default();
    let headers = [("x-modal-redirect", url.clone())];
    RedirectResponse::new(url, 201, headers)
        .map(Response::from)
        .map_err(throwable)
}

/// The page with a form.
pub(super) fn show(
    services: &Services,
    request: &RequestHandle,
    template: &str,
    customer: &Object,
    form: &FormRef,
) -> Result<Response, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "customer" => Value::Object(customer.clone()),
        "form" => view_object(&view),
    ];
    render(services, request, template, parameters)
}

/// `createAction()`.
pub(super) fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_customer")?;
    let service = services.customer_service(request, &signed_in(services)?)?;
    let customer = service.create("").map_err(throwable)?;
    save(services, request, &customer)
}

/// `editAction($customer)`.
pub(super) fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = granted_customer(services, arguments, "edit")?;
    save(services, request, &customer)
}

/// `renderCustomerForm($customer, $request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    customer: &Object,
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let is_new = id_of(customer).map_err(throwable)?.is_none();
    let action = if is_new {
        url(services, "admin_customer_create", PhpArray::new())?
    } else {
        customer_url(services, "admin_customer_edit", customer)?
    };
    let value = Value::Object(customer.clone());
    let options = php_array![
        "action" => action,
        "method" => "POST",
        "include_budget" => services.is_granted_on("budget", &value)?,
        "include_time" => services.is_granted_on("time", &value)?,
    ];
    let form = services
        .form_factory(request, &user)?
        .create(CUSTOMER_EDIT_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.customer_service(request, &user)?.save(customer) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                if is_new {
                    return redirect_after_create(services, customer);
                }
                if services.is_granted_on("view", &value)? {
                    return redirect_to_details(services, customer);
                }
                let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new());
                let headers = headers.map_err(throwable)?;
                return Response::new(None::<&str>, 200, headers).map_err(throwable);
            }
            Err(error) => show_save_error(request, &error, &form)?,
        }
    }
    show(
        services,
        request,
        "customer/edit.html.twig",
        customer,
        &form,
    )
}

/// `teamPermissionsAction($customer)`.
pub(super) fn permissions(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let customer = granted_customer(services, arguments, "permissions")?;
    let user = signed_in(services)?;
    let value = Value::Object(customer.clone());
    let options = php_array![
        "action" => customer_url(services, "admin_customer_permissions", &customer)?,
        "method" => "POST",
    ];
    let form = services
        .form_factory(request, &user)?
        .create(CUSTOMER_TEAM_PERMISSION_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.customer_service(request, &user)?.store(&customer) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                if services.is_granted_on("view", &value)? {
                    return redirect_to_details(services, &customer);
                }
                return redirect_to_route(services, request, ROUTE);
            }
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
    }
    let template = "customer/permissions.html.twig";
    show(services, request, template, &customer, &form)
}

/// `createTeam($customer)`: a team with the name of the customer, which the
/// user leads.
pub(super) fn create_team(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = find_customer(services, arguments)?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "create_team")?;
    let value = Value::Object(customer.clone());
    deny_access_unless_granted_on(services, "permissions", &value)?;
    let user = signed_in(services)?;
    let service = services.team_service(request, &user)?;
    let name = read_text(&customer, "name").map_err(throwable)?;
    let team = TeamService::create(&name).map_err(throwable)?;
    add_teamlead(&team, &find(services, USER, user.id())?).map_err(throwable)?;
    link(&customer, &team, true).map_err(throwable)?;

    let options = php_array![
        "action" => customer_url(services, "customer_team_create", &customer)?,
        "method" => "POST",
    ];
    let form = services
        .form_factory(request, &user)?
        .create(TEAM_EDIT_FORM, Value::Object(team.clone()), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match service.save(&team) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_after_create(services, &customer);
            }
            Err(error) => flash_thrown(request, &error.into_thrown(), UPDATE_ERROR)?,
        }
    }
    let template = "customer/form.html.twig";
    show(services, request, template, &customer, &form)
}

/// `flashUpdateException()` and `flashDeleteException()`.
pub(super) fn flash_thrown(
    request: &RequestHandle,
    error: &Thrown,
    key: &str,
) -> Result<(), Throwable> {
    flash_error(request, &error.message.to_string_lossy(), key)
}

/// The form that asks before a customer is deleted. The projects can go to
/// another customer.
fn delete_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    user: &User,
    customer: &Object,
) -> Result<FormRef, Throwable> {
    let attributes = php_array![
        "data-form-event" => "kimai.customerDelete",
        "data-msg-success" => "action.delete.success",
        "data-msg-error" => "action.delete.error",
    ];
    let builder = services
        .form_factory(request, user)?
        .create_builder(
            form_type::CLASS,
            Value::Null,
            php_array!["attr" => attributes],
        )
        .map_err(throwable)?;
    let ignored = id(customer).map_err(throwable)?;
    let (database, viewer) = (Arc::clone(&services.database), services.viewer(user)?);
    let others = QueryBuilderObject::value(Arc::new(move || {
        choices::customers(database.manager()?, &viewer, &[], Some(ignored))
    }));
    let options = php_array!["query_builder" => others, "required" => false];
    builder
        .add("customer".into(), Some(CUSTOMER_TYPE), options)
        .map_err(throwable)?;
    let action = customer_url(services, "admin_customer_delete", customer)?;
    let action = action.to_php_string().unwrap_or_default();
    builder
        .set_action(&action.to_string_lossy())
        .map_err(throwable)?;
    builder.set_method("POST").map_err(throwable)?;
    builder.get_form().map_err(throwable)
}

/// `deleteAction($customer)`.
pub(super) fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let customer = granted_customer(services, arguments, "delete")?;
    let user = signed_in(services)?;
    let customer_id = id(&customer).map_err(throwable)?;
    let statistic = Statistic::load(&services.database, Owner::Customer, customer_id, None);
    let statistic = statistic.map_err(throwable)?;
    let form = delete_form(services, request, &user, &customer)?;
    if is_sent(request, &form)? {
        let field = form.get("customer").map_err(throwable)?;
        let replacement = field.get_data().map_err(throwable)?;
        let service = services.customer_service(request, &user)?;
        match service.delete(&customer, replacement.as_object()) {
            Ok(()) => flash(request, "success", "action.delete.success")?,
            Err(error) => flash_thrown(request, &error, "action.delete.error")?,
        }
        return redirect_to_route(services, request, ROUTE);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "customer" => Value::Object(customer),
        "stats" => php_array![
            "counter" => statistic.counter,
            "duration" => statistic.duration,
        ],
        "form" => view_object(&view),
    ];
    render(services, request, "customer/delete.html.twig", parameters)
}
