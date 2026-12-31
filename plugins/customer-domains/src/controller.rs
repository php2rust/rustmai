//! `Controller/CustomerDomainsController.php`.

use std::sync::Arc;
use std::time::Duration;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, deny_access_unless_granted_on, flash, has_token, locale,
    redirect_to_route, render, signed_in,
};
use kimai_rs::error::throwable;
use kimai_rs::repository::customer;
use kimai_rs::repository::query::CustomerQuery;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::address;
use crate::notice::recipients;
use crate::watch::Watch;

const CLASS: &str = "KimaiPlugin\\CustomerDomainsBundle\\Controller\\CustomerDomainsController";
/// The box in the page of a customer.
pub(crate) const BOX: &str =
    "KimaiPlugin\\CustomerDomainsBundle\\Controller\\CustomerDomainsController::customerAction";
pub(crate) const ROUTE: &str = "customer_domains";
pub(crate) const PERMISSION: &str = "view_customer_domains";
const TOKEN: &str = "customer_domains_check";
const TOO_OLD: &str =
    "The page was open for too long. Go back, load it again and press the button once more.";
/// How long a person waits for the button.
const PATIENCE: Duration = Duration::from_secs(12);

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let customer = vec![Parameter::new("customer")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "indexAction", vec![], index))
        .with_method(action(services, CLASS, "checkAction", vec![], check))
        .with_method(action(services, CLASS, "customerAction", customer, details))
}

/// The customers that this person may see.
fn customers(services: &Services) -> Result<Vec<Object>, Throwable> {
    let query = CustomerQuery::new(services.viewer(&signed_in(services)?)?);
    let manager = services.database.manager().map_err(throwable)?;
    customer::find_all(manager, &query).map_err(throwable)
}

/// `indexAction()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let known = Watch::new(services).of(&customers(services)?);
    let parameters = php_array![
        "page_setup" => PageSetup::new("customer_domains.title").value(),
        "known" => known.map_err(throwable)?,
        "emails" => !recipients(services).is_empty(),
    ];
    render(
        services,
        request,
        "@CustomerDomains/index.html.twig",
        parameters,
    )
}

/// `checkAction()`: reads the dates now.
fn check(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    if !has_token(services, request, TOKEN)? {
        return Err(throwable(SecurityError::access_denied(TOO_OLD)));
    }
    let customers = customers(services)?;
    let read = || {
        let addresses = addresses(&customers)?;
        Watch::new(services).read(addresses, PATIENCE, true)
    };
    // That not every date could be read in one go has to be seen.
    let (kind, text, left) = match read() {
        Ok(0) => ("success", "customer_domains.checked", 0),
        Ok(left) => ("info", "customer_domains.checked_part", left),
        Err(error) => {
            flash(request, "error", &error.message.to_string_lossy())?;
            return redirect_to_route(services, request, ROUTE);
        }
    };
    let values = php_array!["%number%" => i64::try_from(left).unwrap_or(i64::MAX)];
    let translator = RequestTranslator::new(locale(request));
    let text = translator.trans(Some(text.as_bytes()), &values, None, None);
    let text = text.map_err(throwable)?;
    flash(request, kind, &text.to_string_lossy())?;
    redirect_to_route(services, request, ROUTE)
}

/// The addresses of all these customers, each one time.
pub(crate) fn addresses(customers: &[Object]) -> Result<Vec<String>, Thrown> {
    let mut all = Vec::new();
    for customer in customers {
        for address in address::of_customer(customer)? {
            if !all.contains(&address) {
                all.push(address);
            }
        }
    }
    Ok(all)
}

/// `customerAction($customer)`. The box is empty for a person without the
/// right, for whom the original adds no box.
fn details(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let customer = arguments.get(1).cloned().unwrap_or_default();
    if !services.is_granted(PERMISSION)? {
        return Response::new(None::<&str>, 200, ResponseHeaderBag::empty()).map_err(throwable);
    }
    deny_access_unless_granted_on(services, "view", &customer)?;
    let customers: Vec<_> = customer.as_object().cloned().into_iter().collect();
    let known = Watch::new(services).of(&customers).map_err(throwable)?;
    let template = "@CustomerDomains/customer.html.twig";
    render(services, request, template, php_array!["known" => known])
}
