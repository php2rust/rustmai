//! `Controller/InvoiceEmailerController.php`.

use std::sync::Arc;

use kimai_rs::controller::{
    action, deny_access_unless_granted, deny_access_unless_granted_on, flash, redirect_to_route,
    signed_in,
};
use kimai_rs::doctrine::entity::related;
use kimai_rs::doctrine::mapping::INVOICE;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::PERMISSION;
use crate::service::EmailService;

const CLASS: &str = "KimaiPlugin\\InvoiceEmailerBundle\\Controller\\InvoiceEmailerController";
pub(crate) const ROUTE: &str = "invoice_emailer_send";
const LIST: &str = "admin_invoice_list";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = vec![Parameter::new("id").typed("int")];
    Class::new(CLASS).with_method(action(services, CLASS, "emailInvoice", id, email_invoice))
}

/// The link has no token, so another website could open it.
fn refuse_other_site(request: &RequestHandle) -> Result<(), Throwable> {
    let site = request.with(|request| request.headers().get("Sec-Fetch-Site", None));
    if site.is_some_and(|site| site.to_string_lossy() == "cross-site") {
        let message = HttpArgs::message("The request comes from another website.");
        return Err(throwable(HttpException::access_denied(message)));
    }
    Ok(())
}

fn find(services: &Services, id: i64) -> Result<Object, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let invoice = run_now(manager.find(INVOICE, id.into())).map_err(throwable)?;
    invoice.ok_or_else(|| {
        let message = HttpArgs::message("The invoice does not exist.");
        throwable(HttpException::not_found(message))
    })
}

/// `emailInvoice($invoice)`.
fn email_invoice(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = find(services, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, PERMISSION)?;
    let customer = related(&invoice, "customer").map_err(throwable)?;
    let customer = customer.map_or(Value::Null, Value::Object);
    deny_access_unless_granted_on(services, "access", &customer)?;
    refuse_other_site(request)?;
    let user = signed_in(services)?;
    let service = EmailService::new(services);
    let (kind, message) = match service.missing(&invoice).map_err(throwable)? {
        Some(missing) => ("error", missing),
        None if service.send(&invoice, Some(&user)) => ("success", "invoice.emailer_sent"),
        None => ("error", "invoice.emailer_error"),
    };
    let translator = RequestTranslator::new(kimai_rs::controller::locale(request));
    let domain = Some("system-configuration");
    let text = translator.trans(Some(message.as_bytes()), &PhpArray::new(), domain, None);
    flash(request, kind, &text.map_err(throwable)?.to_string_lossy())?;
    redirect_to_route(services, request, LIST)
}
