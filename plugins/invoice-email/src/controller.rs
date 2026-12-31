//! `Controller/InvoiceEmailerController.php`.

use std::sync::Arc;

use kimai_rs::controller::{
    action, deny_access_unless_granted, deny_access_unless_granted_on, flash, redirect_to_route,
    render,
};
use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::doctrine::mapping::INVOICE;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_csrf::CsrfToken;

use crate::PERMISSION;
use crate::service::{EmailService, Refusal};

const CLASS: &str = "KimaiPlugin\\InvoiceEmailerBundle\\Controller\\InvoiceEmailerController";
pub(crate) const CONFIRM: &str = "invoice_emailer_confirm";
const LIST: &str = "admin_invoice_list";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = || vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "confirm", id(), confirm))
        .with_method(action(services, CLASS, "send", id(), send))
}

/// The invoice of the address, if the user can send it.
fn permitted(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let id = arguments.get(1).map_or(0, to_int);
    let invoice = run_now(manager.find(INVOICE, id.into())).map_err(throwable)?;
    let invoice = invoice.ok_or_else(|| {
        let message = HttpArgs::message("The invoice does not exist.");
        throwable(HttpException::not_found(message))
    })?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, PERMISSION)?;
    deny_access_unless_granted_on(services, "view_invoice", &Value::Object(invoice.clone()))?;
    if let Some(customer) = related(&invoice, "customer").map_err(throwable)? {
        deny_access_unless_granted_on(services, "access", &Value::Object(customer))?;
    }
    Ok(invoice)
}

/// `csrfId($invoice)`.
fn token_id(invoice: &Object) -> Result<String, Throwable> {
    let id = id(invoice).map_err(throwable)?;
    Ok(format!("invoice_emailer.send.{id}"))
}

/// Shows a text on the next page.
fn tell(
    services: &Services,
    request: &RequestHandle,
    kind: &str,
    id: &str,
) -> Result<(), Throwable> {
    let text = EmailService(services).translate(id, &PhpArray::new());
    flash(request, kind, &text.map_err(throwable)?)
}

/// Tells the user why there is no mail.
fn refuse(
    services: &Services,
    request: &RequestHandle,
    invoice: &Object,
    refusal: Refusal,
) -> Result<(), Throwable> {
    let reason = match refusal {
        Refusal::Reason(reason) => reason,
        Refusal::Failure(error) => {
            tracing::error!(
                invoice_id = id(invoice).unwrap_or_default(),
                error = %error.message,
                "Manual invoice email submission failed"
            );
            "invoice.emailer.error.generic"
        }
    };
    tell(services, request, "error", reason)
}

/// `confirm($invoice, $request)`.
fn confirm(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = permitted(services, arguments)?;
    let preview = match EmailService(services).preview(&invoice) {
        Ok(preview) => preview,
        Err(refusal @ Refusal::Reason(_)) => {
            refuse(services, request, &invoice, refusal)?;
            return redirect_to_route(services, request, LIST);
        }
        Err(Refusal::Failure(error)) => return Err(throwable(error)),
    };
    let parameters = php_array![
        "preview" => preview.to_value(),
        "csrf_id" => token_id(&invoice)?,
        "invoice" => Value::Object(invoice),
    ];
    let template = "@InvoiceEmailer/confirm.html.twig";
    render(services, request, template, parameters)
}

/// `send($invoice, $request)`.
fn send(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let invoice = permitted(services, arguments)?;
    let token = request.with(|request| request.request().get_string("_token", ""));
    let token = token.map_err(throwable)?;
    let token = CsrfToken::new(&token_id(&invoice)?, Some(&token.to_string_lossy()));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if !is_valid.map_err(throwable)? {
        let message = HttpArgs::message("Invalid CSRF token.");
        return Err(throwable(HttpException::access_denied(message)));
    }
    match EmailService(services).send(&invoice) {
        Ok(()) => tell(services, request, "success", "invoice.emailer.submitted")?,
        Err(refusal) => refuse(services, request, &invoice, refusal)?,
    }
    redirect_to_route(services, request, LIST)
}
