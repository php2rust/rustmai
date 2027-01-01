//! `Controller/ManageController.php`.

use std::sync::Arc;

use kimai_rs::controller::data_table::{Columns, DataTable};
use kimai_rs::controller::form_page::{UPDATE_SUCCESS, flash_error, is_sent, show_save_error};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::search::{Search, query_object};
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, find, flash, redirect_to_route, render, signed_in,
    url,
};
use kimai_rs::doctrine::entity::{id, read_text, related, text};
use kimai_rs::error::throwable;
use kimai_rs::repository::query::{BaseQuery, Order};
use kimai_rs::services::Services;
use kimai_rs::validator::SaveError;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::entity::{PORTAL, has_password};
use crate::form::{KEEP_PASSWORD, PASSWORD, PortalForm};
use crate::time_record::MergeMode;
use crate::{PERMISSION, repository, service};

const CLASS: &str = "KimaiPlugin\\CustomerPortalBundle\\Controller\\ManageController";
pub(crate) const ROUTE: &str = "manage_shared_project_timesheets";
pub(crate) const CREATE_ROUTE: &str = "create_shared_project_timesheets";
pub(crate) const UPDATE_ROUTE: &str = "update_shared_project_timesheets";
pub(crate) const REMOVE_ROUTE: &str = "remove_shared_project_timesheets";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let portal = || {
        let portal = Parameter::new("sharedProject");
        vec![portal, Parameter::new("shareKey").typed("string")]
    };
    Class::new(CLASS)
        .with_method(method("index", vec![], index))
        .with_method(method("create", vec![], create))
        .with_method(method("update", portal(), update))
        .with_method(method("remove", portal(), remove))
}

fn columns() -> Columns {
    let mut columns = Columns::default();
    for (name, class) in [
        ("type", "alwaysVisible w-min"),
        ("name", "alwaysVisible"),
        ("url", "alwaysVisible"),
        ("password", "d-none"),
    ] {
        columns.add_column(name, php_array!["class" => class, "orderBy" => false]);
    }
    for name in [
        "record_merge_mode",
        "entry_user_visible",
        "entry_rate_visible",
        "annual_chart_visible",
        "monthly_chart_visible",
    ] {
        let column = php_array![
            "class" => "d-none text-center w-min",
            "orderBy" => false,
            "title" => format!("shared_project_timesheets.manage.table.{name}"),
        ];
        columns.add_column(name, column);
    }
    columns.add_column("actions", php_array!["class" => "actions alwaysVisible"]);
    columns
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let query = BaseQuery::new("id", Order::Ascending);
    let portals = repository::find_all(&services.database, &query).map_err(throwable)?;
    let table = DataTable {
        name: "shared_project_timesheets_manage".into(),
        query: query_object(
            "App\\Repository\\Query\\BaseQuery",
            &query,
            0,
            &Search::default(),
        ),
        records: portals.records,
        pagination: portals.pagination,
        pagination_route: None,
        reload_events: "kimai.sharedProject",
        search_form: None,
        batch_form: None,
        columns: columns(),
    };
    let page = PageSetup::new("shared_project_timesheets.title")
        .with_actions("customer_portal")
        .with_help("plugin-customer-portal.html");
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
        "RecordMergeMode" => MergeMode::names(),
    ];
    let page = "@CustomerPortal/manage/index.html.twig";
    render(services, request, page, parameters)
}

/// `create()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let kind = request.with(|request| request.query().get("type", Value::Null));
    let kind = text(&kind.map_err(throwable)?).unwrap_or_default();
    let Some(form) = PortalForm::from_type(&kind) else {
        return redirect_to_route(services, request, ROUTE);
    };
    let portal = construct(PORTAL, &[]).map_err(throwable)?;
    let action = url(services, CREATE_ROUTE, php_array!["type" => kind])?;
    show_form(services, request, &portal, form, action)
}

/// The portal in the address, which has the id and the key.
fn portal_of(services: &Services, arguments: &[Value]) -> Result<(Object, String), Throwable> {
    let portal = find(services, PORTAL, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, PERMISSION)?;
    let key = read_text(&portal, "shareKey").map_err(throwable)?;
    let given = arguments.get(2).and_then(text).unwrap_or_default();
    if key != given {
        let message = HttpArgs::message("Project not found");
        return Err(throwable(HttpException::not_found(message)));
    }
    Ok((portal, key))
}

/// `update($sharedProject, $shareKey)`.
fn update(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (portal, key) = portal_of(services, arguments)?;
    let customer = related(&portal, "customer").map_err(throwable)?;
    let form = customer.map_or(PortalForm::Project, |_| PortalForm::Customer);
    let id = id(&portal).map_err(throwable)?;
    let parameters = php_array!["sharedProject" => id, "shareKey" => key];
    let action = url(services, UPDATE_ROUTE, parameters)?;
    show_form(services, request, &portal, form, action)
}

/// Shows the form, or stores what the user sent.
fn show_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    portal: &Object,
    form: PortalForm,
    action: Value,
) -> Result<Response, Throwable> {
    let is_new = kimai_rs::doctrine::entity::id_of(portal)
        .map_err(throwable)?
        .is_none();
    let value = Value::Object(portal.clone());
    let options = php_array!["method" => "POST", "action" => action];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(form.class_name(), value.clone(), options)
        .map_err(throwable)?;
    let is_valid = is_sent(request, &form)?;
    let password = form.get(PASSWORD).map_err(throwable)?;
    if is_valid {
        let password = text(&password.get_data().map_err(throwable)?).unwrap_or_default();
        let store = if is_new {
            service::create
        } else {
            service::update
        };
        match store(&services.database, portal, &password) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, ROUTE);
            }
            Err(error) => show_save_error(request, &SaveError::Other(error), &form)?,
        }
    } else if !form.is_submitted() && has_password(portal).map_err(throwable)? {
        password.set_data(KEEP_PASSWORD.into()).map_err(throwable)?;
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array!["entity" => value, "form" => view_object(&view)];
    let page = "@CustomerPortal/manage/edit.html.twig";
    render(services, request, page, parameters)
}

/// `remove($sharedProject, $shareKey)`. The address has the secret key, so
/// another site cannot make it.
fn remove(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let (portal, _) = portal_of(services, arguments)?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    match services.database.remove(&portal) {
        Ok(()) => flash(request, "success", "action.delete.success")?,
        Err(error) => {
            let reason = error.message.to_string_lossy();
            flash_error(request, &reason, "action.delete.error")?;
        }
    }
    redirect_to_route(services, request, ROUTE)
}

/// The parameters of the addresses of one portal.
pub(crate) fn address_of(
    portal: &Object,
) -> Result<PhpArray, php2rs_compatibility_tools::value::Thrown> {
    let key = read_text(portal, "shareKey")?;
    Ok(php_array!["sharedProject" => id(portal)?, "shareKey" => key])
}
