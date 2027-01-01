//! `Controller/AdminMcpAuditController.php`: the pages with the log.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, has_token, redirect_to_route, render, signed_in, url,
};
use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::object::view_object as model;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::admin::INVALID_TOKEN;
use crate::audit::{self, Filter};
use crate::entity::AUDIT_LOG;
use crate::store::value_of;
use crate::{filter, settings, store};

const CLASS: &str = "KimaiPlugin\\McpBundle\\Controller\\AdminMcpAuditController";
pub(crate) const PERMISSION: &str = "mcp_audit_view";
const MANAGE: &str = "mcp_audit_manage";
pub(crate) const INDEX: &str = "mcp_admin_audit_index";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "indexAction", vec![], index))
        .with_method(action(services, CLASS, "showAction", id, show))
        .with_method(action(services, CLASS, "purgeAction", vec![], purge))
}

/// Entries before this time are too old, and how many days that is.
fn cutoff(services: &Services) -> Result<(DateTimeImmutable, i64), Throwable> {
    let days = settings::days(&services.configuration);
    let dates = DateTimeFactory::for_user(&signed_in(services)?).map_err(throwable)?;
    let now = dates.date("now").map_err(throwable)?;
    let cutoff = modify(&now, &format!("-{days} days")).map_err(throwable)?;
    Ok((cutoff, days))
}

/// What the template reads of the filter.
fn view(filter: &Filter) -> Value {
    let methods = [
        ("countFilter", filter.count().into()),
        ("getOrderBy", filter.base.order_by.as_str().into()),
        ("getOrder", filter.base.order.keyword().into()),
    ];
    model(
        "KimaiPlugin\\McpBundle\\Form\\Model\\McpAuditFilter",
        methods,
    )
}

/// `buildRouteParams($request)`: the query without the number of the page.
fn route_parameters(request: &RequestHandle) -> PhpArray {
    let form = Key::from("mcp_audit_toolbar_form");
    let mut query = request.with(|request| request.query().all().clone());
    if let Some(Value::Array(fields)) = query.get(&form) {
        let mut fields = fields.clone();
        fields.remove(&Key::from("page"));
        query.insert(form, fields.into());
    }
    query
}

/// `indexAction($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let options = php_array![
        "method" => "GET",
        "action" => url(services, INDEX, PhpArray::new())?,
    ];
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create(filter::FORM, filter::data(), options);
    let form = form.map_err(throwable)?;
    form.handle_request(&RequestObject::value(request.clone()))
        .map_err(throwable)?;
    let mut filter = filter::read(&form).map_err(throwable)?;

    let database = &services.database;
    let page = audit::search(database, &mut filter).map_err(throwable)?;
    let (cutoff, days) = cutoff(services)?;
    let old = audit::count_older(database, &cutoff).map_err(throwable)?;
    let setup = PageSetup::new("MCP Audit Logs").with_actions("mcp_audit");
    let view_of_form = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => setup.value(),
        "form" => view_object(&view_of_form),
        "filter" => view(&filter),
        "total" => page.pagination.total,
        "page" => filter.base.page,
        "page_count" => page.pagination.pages().max(1),
        "pagination" => Value::new_object(page),
        "retention_days" => days,
        "purge_cutoff" => value_of(cutoff),
        "purgeable_count" => old,
        "pagination_route_params" => route_parameters(request),
    ];
    render(services, request, "@Mcp/audit/index.html.twig", parameters)
}

/// `showAction($id)`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let id = arguments.get(1).map_or(0, to_int);
    let log = store::find(&services.database, AUDIT_LOG, id).map_err(throwable)?;
    let log = log.ok_or_else(|| {
        let message = format!("Unknown audit log entry: {id}");
        throwable(HttpException::not_found(HttpArgs::message(message)))
    })?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("MCP Audit Log Entry").value(),
        "log" => Value::Object(log),
    ];
    render(services, request, "@Mcp/audit/show.html.twig", parameters)
}

/// `purgeAction($request)`.
fn purge(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    deny_access_unless_granted(services, MANAGE)?;
    if !has_token(services, request, "mcp_audit_purge")? {
        flash(request, "error", INVALID_TOKEN)?;
        return redirect_to_route(services, request, INDEX);
    }
    let (cutoff, _) = cutoff(services)?;
    let count = audit::purge(&services.database, &cutoff).map_err(throwable)?;
    let (ending, date) = (ending(count), cutoff.format("Y-m-d"));
    let message = format!("Purged {count} audit log entr{ending} older than {date}.");
    flash(request, "success", &message)?;
    redirect_to_route(services, request, INDEX)
}

/// The end of the word "entry" for a number of them.
pub(crate) const fn ending(count: i64) -> &'static str {
    if count == 1 { "y" } else { "ies" }
}
