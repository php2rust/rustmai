//! `Controller/RetainerBalanceController.php`: the hours that are left of
//! each month, for the administrator.

use std::sync::Arc;

use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, locale, redirect_to, render, signed_in, url,
};
use kimai_rs::doctrine::entity::id;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::numeric::{is_numeric, round, string_to_float};
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpString, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::balance::{hours, is_retainer, months, projects, replace, start};
use crate::month::{Balance, Month};
use crate::page::{current_month, not_found, project, text_of};
use crate::{ADMIN, BALANCE_OF_PROJECT, DOMAIN, SPACES};

const CLASS: &str = "KimaiPlugin\\HappinessBundle\\Controller\\RetainerBalanceController";
/// `CSRF_ID`.
const TOKEN: &str = "happiness_retainer_adjustment";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let project = || vec![Parameter::new("id")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "project", project(), show))
        .with_method(action(services, CLASS, "adjust", project(), adjust))
}

/// The first month as a template shows it.
fn start_text(project: &Object) -> Result<Value, Thrown> {
    let start = start(project)?;
    Ok(start.map_or(Value::Null, |month| month.text().into()))
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ADMIN)?;
    let user = signed_in(services)?;
    let load = || {
        let now = current_month(&user)?;
        let projects = projects(&services.database)?.into_iter();
        let rows = projects.map(|project| {
            let months = months(&services.database, &project, now)?;
            Ok::<_, Thrown>(Value::from(php_array![
                "hours" => hours(&project)?,
                "start" => start_text(&project)?,
                "current" => months.last().map_or(Value::Null, Balance::value),
                "project" => Value::Object(project),
            ]))
        });
        rows.collect::<Result<Vec<_>, _>>()
    };
    let parameters = php_array!["rows" => PhpArray::list(load().map_err(throwable)?)];
    let template = "@Happiness/retainer-balance/index.html.twig";
    render(services, request, template, parameters)
}

/// A project of the address with hours for each month (`assertRetainer()`).
fn retainer(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let project = project(services, arguments)?;
    deny_access_unless_granted(services, ADMIN)?;
    if is_retainer(&project).map_err(throwable)? {
        Ok(project)
    } else {
        Err(not_found())
    }
}

/// `project($project)`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = retainer(services, arguments)?;
    let user = signed_in(services)?;
    let load = || {
        let months = months(&services.database, &project, current_month(&user)?)?;
        Ok::<_, Thrown>(php_array![
            "hours" => hours(&project)?,
            "start" => start_text(&project)?,
            "months" => PhpArray::list(months.iter().rev().map(Balance::value)),
            "csrf_id" => TOKEN,
            "project" => Value::Object(project.clone()),
        ])
    };
    let parameters = load().map_err(throwable)?;
    let template = "@Happiness/retainer-balance/project.html.twig";
    render(services, request, template, parameters)
}

/// The month of the form, and the hours for it. An empty field removes the
/// hours, and zero is a number as any other.
fn change(project: &Object, month: &str, hours: &str) -> Result<Option<Change>, Thrown> {
    let (Some(month), Some(start)) = (Month::read(month), start(project)?) else {
        return Ok(None);
    };
    let is_number = hours.is_empty() || is_numeric(hours.as_bytes());
    if month < start || !is_number {
        return Ok(None);
    }
    let number = (!hours.is_empty()).then(|| round(string_to_float(hours.as_bytes()), 2));
    Ok(Some((month, number)))
}

type Change = (Month, Option<f64>);

/// `adjust($project, $request, $adjustments)`.
fn adjust(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = retainer(services, arguments)?;
    let sent = |name| request.with(|request| text_of(request.request(), name));
    let token = CsrfToken::new(TOKEN, Some(&sent("_token")?));
    if !services
        .csrf_tokens
        .is_token_valid(&token)
        .map_err(throwable)?
    {
        return Err(throwable(SecurityError::access_denied(
            "Invalid CSRF token",
        )));
    }
    let hours = sent("hours")?.trim_matches(SPACES).replace(',', ".");
    if let Some((month, hours)) = change(&project, &sent("month")?, &hours).map_err(throwable)? {
        replace(&services.database, &project, month, hours).map_err(throwable)?;
        flash(request, "success", "action.update.success")?;
    } else {
        let key = b"happiness.retainer_balance.adjust_invalid";
        let translator = RequestTranslator::new(locale(request));
        let text = translator.trans(Some(key), &PhpArray::new(), Some(DOMAIN), None);
        flash(
            request,
            "error",
            &text.map_err(throwable)?.to_string_lossy(),
        )?;
    }
    let parameters = php_array!["id" => id(&project).map_err(throwable)?];
    let address = url(services, BALANCE_OF_PROJECT, parameters)?;
    let address: PhpString = address.to_php_string().unwrap_or_default();
    redirect_to(address, 302)
}
