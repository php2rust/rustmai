//! `Service/AutomaticInvoiceEmailService.php`.

use std::env;

use kimai_rs::controller::signed_in;
use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::filter::{
    FILTER_VALIDATE_BOOL, FILTER_VALIDATE_FLOAT, FILTER_VALIDATE_INT, filter_var,
};
use php2rs_compatibility_tools::value::{Object, Value};

use crate::PERMISSION;
use crate::service::{EmailService, Refusal};

const VARIABLE: &str = "INVOICE_EMAILER_AUTO_SEND";

/// `%env(bool:INVOICE_EMAILER_AUTO_SEND)%`.
pub(crate) fn is_enabled() -> bool {
    let value = Value::from(env::var(VARIABLE).unwrap_or_default());
    [
        FILTER_VALIDATE_BOOL,
        FILTER_VALIDATE_INT,
        FILTER_VALIDATE_FLOAT,
    ]
    .into_iter()
    .any(|filter| filter_var(&value, filter, &Value::Null).is_ok_and(|value| value.is_truthy()))
}

/// The user can send this invoice to its customer.
fn is_permitted(services: &Services, invoice: &Object) -> bool {
    let is_granted =
        |permission, subject: &Value| services.is_granted_on(permission, subject).unwrap_or(false);
    let Ok(customer) = related(invoice, "customer") else {
        return false;
    };
    is_granted(PERMISSION, &Value::Null)
        && is_granted("view_invoice", &Value::Object(invoice.clone()))
        && customer.is_none_or(|customer| is_granted("access", &Value::Object(customer)))
}

/// `sendIfEligible($invoice)`. The invoice stays, also when there is no mail.
pub(crate) fn send(services: &Services, invoice: &Object) {
    if signed_in(services).is_err() || !is_permitted(services, invoice) {
        return;
    }
    let invoice_id = id(invoice).unwrap_or_default();
    match EmailService(services).send(invoice) {
        Ok(()) => {}
        Err(Refusal::Reason(reason)) => {
            tracing::warn!(
                invoice_id,
                reason,
                "Automatic invoice email validation failed"
            );
        }
        Err(Refusal::Failure(error)) => {
            tracing::error!(
                invoice_id,
                error = %error.message,
                "Automatic invoice email submission failed"
            );
        }
    }
}
