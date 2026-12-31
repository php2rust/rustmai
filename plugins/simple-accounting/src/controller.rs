//! `Controller/SimpleAccountingController.php`.

use std::sync::Arc;

use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, locale, redirect_to, redirect_to_route, render,
    signed_in, url,
};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::entry::{Sent, Sums, delete, entries, project_of};

const CLASS: &str = "KimaiPlugin\\SimpleAccountingBundle\\Controller\\SimpleAccountingController";
pub(crate) const ROUTE: &str = "simple_accounting_index";
const DETAILS: &str = "simple_accounting_project_details";
/// The original has no check: each user sees the amounts of all projects.
pub(crate) const PERMISSION: &str = "view_invoice";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = || vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "projectDetails", id(), details))
        .with_method(action(services, CLASS, "deleteEntry", id(), delete_entry))
}

/// The forms of the page have no token, so another website cannot send them.
fn refuse_other_site(request: &RequestHandle) -> Result<(), Throwable> {
    let site = request.with(|request| request.headers().get("Sec-Fetch-Site", None));
    if site.is_some_and(|site| site.to_string_lossy() == "cross-site") {
        let message = HttpArgs::message("The request comes from another website.");
        return Err(throwable(HttpException::access_denied(message)));
    }
    Ok(())
}

/// `flashSuccess($translator->trans($message))`: the texts are not in the
/// domain of the messages for the next page.
fn flash_success(request: &RequestHandle, message: &str) -> Result<(), Throwable> {
    let translator = RequestTranslator::new(locale(request));
    let text = translator.trans(Some(message.as_bytes()), &PhpArray::new(), None, None);
    let text = text.map_err(throwable)?;
    flash(request, "success", &text.to_string_lossy())
}

fn id_of(arguments: &[Value]) -> i64 {
    arguments.get(1).map_or(0, to_int)
}

/// `index($projectRepository)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let manager = services.database.manager().map_err(throwable)?;
    let repository = manager.get_repository(PROJECT).map_err(throwable)?;
    let projects = run_now(repository.find_all()).map_err(throwable)?;
    let projects = PhpArray::list(projects.into_iter().map(Value::Object));
    let parameters = php_array!["projects" => projects];
    let template = "@SimpleAccounting/index.html.twig";
    render(services, request, template, parameters)
}

fn project(services: &Services, id: i64) -> Result<Object, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let project = run_now(manager.find(PROJECT, id.into())).map_err(throwable)?;
    project.ok_or_else(|| {
        let message = HttpArgs::message("The project does not exist.");
        throwable(HttpException::not_found(message))
    })
}

fn redirect_to_project(services: &Services, id: i64) -> Result<Response, Throwable> {
    let url = url(services, DETAILS, php_array!["id" => id])?;
    redirect_to(url.to_php_string().unwrap_or_default(), 302)
}

/// Stores what the form sends.
fn save(services: &Services, request: &RequestHandle, project: i64) -> Result<(), Throwable> {
    let field = |name: &str| {
        let value = request.with(|request| request.request().get(name, Value::Null));
        value.map_err(throwable)
    };
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let date = field("date")?;
    let date = date.to_php_string().filter(|_| date.is_truthy());
    let sent = Sent {
        amount: to_float(&field("amount")?),
        comment: field("comment")?,
        date: date.and_then(|date| dates.date(&date.to_string_lossy()).ok()),
    };
    let database = &services.database;
    let entry = field("entry_id")?;
    if !entry.is_truthy() {
        sent.insert(database, project).map_err(throwable)?;
        return flash_success(request, "partial_billing.flash.entry_created");
    }
    let entry = to_int(&entry);
    if project_of(database, entry).map_err(throwable)?.is_some() {
        sent.update(database, entry).map_err(throwable)?;
        flash_success(request, "partial_billing.flash.entry_updated")?;
    }
    Ok(())
}

/// `projectDetails($id, $request, …)`.
fn details(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let id = id_of(arguments);
    let project = project(services, id)?;
    let is_post = request.with_mut(|request| request.is_method("POST"));
    if is_post.map_err(throwable)? {
        refuse_other_site(request)?;
        save(services, request, id)?;
        return redirect_to_project(services, id);
    }
    let database = &services.database;
    let parameters = php_array![
        "project" => Value::Object(project),
        "stats" => Sums::load(database, id).map_err(throwable)?.value(),
        "entries" => entries(database, id).map_err(throwable)?,
        "error_msg" => Value::Null,
    ];
    let template = "@SimpleAccounting/view.html.twig";
    render(services, request, template, parameters)
}

/// `deleteEntry($id, …)`.
fn delete_entry(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    refuse_other_site(request)?;
    let (database, id) = (&services.database, id_of(arguments));
    let Some(project) = project_of(database, id).map_err(throwable)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    delete(database, id).map_err(throwable)?;
    flash_success(request, "partial_billing.flash.entry_deleted")?;
    redirect_to_project(services, project)
}
