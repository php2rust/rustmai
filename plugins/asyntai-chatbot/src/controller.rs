//! `Controller/AsyntaiController.php`: the page with the settings.

use std::sync::Arc;

use kimai_rs::controller::form_page::flash_error;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, flash, redirect_to_route, render};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_EMAIL, filter_var};
use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;

use crate::settings::{
    Settings, clean_script_url, is_valid_site_id, origin, save_connection, save_display, trim,
};

const CLASS: &str = "KimaiPlugin\\AsyntaiChatbotBundle\\Controller\\AsyntaiController";
pub(crate) const ROUTE: &str = "asyntai_chatbot";
pub(crate) const PERMISSION: &str = "system_configuration";
const CSRF_ID: &str = "asyntai_chatbot";

/// What a form of the page does with the request.
type Change = fn(&Services, &RequestHandle) -> Result<(), Throwable>;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let forms: [(_, Change); 3] = [("connect", connect), ("display", display), ("reset", reset)];
    let mut class = Class::new(CLASS).with_method(action(services, CLASS, "index", vec![], index));
    for (name, change) in forms {
        let run = move |services: &Arc<Services>, request: &RequestHandle, _: &[Value]| {
            submit(services, request, change)
        };
        class = class.with_method(action(services, CLASS, name, vec![], run));
    }
    class
}

fn deny_access(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, PERMISSION)
}

/// `$request->request->getString($name)`.
fn field(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get_string(name, ""));
    let value = value.map_err(throwable)?;
    Ok(value.to_string_lossy().into_owned())
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let settings = Settings(&services.configuration);
    let parameters = php_array![
        "page_setup" => PageSetup::new("asyntai.title").value(),
        "site_id" => settings.site_id().unwrap_or_default(),
        "account_email" => settings.account_email(),
        "show_users" => settings.shows_to_users(),
        "show_login" => settings.shows_on_login(),
        "origin" => origin(),
        "csrf_id" => CSRF_ID,
    ];
    let template = "@AsyntaiChatbot/index.html.twig";
    render(services, request, template, parameters)
}

/// Checks the token of a form, changes the settings, and shows the page again.
fn submit(
    services: &Services,
    request: &RequestHandle,
    change: Change,
) -> Result<Response, Throwable> {
    deny_access(services)?;
    let token = field(request, "_token")?;
    let token = CsrfToken::new(CSRF_ID, Some(&token));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if is_valid.map_err(throwable)? {
        change(services, request)?;
    } else {
        flash_error(request, "", "action.csrf.error")?;
    }
    redirect_to_route(services, request, ROUTE)
}

/// `connect($request)`.
fn connect(services: &Services, request: &RequestHandle) -> Result<(), Throwable> {
    let site_id = field(request, "site_id")?;
    let site_id = trim(&site_id);
    if !is_valid_site_id(site_id) {
        return flash_error(request, "", "asyntai.connect_invalid");
    }
    let email = field(request, "account_email")?;
    let email = trim(&email);
    let is_email = filter_var(&email.into(), FILTER_VALIDATE_EMAIL, &Value::Null);
    let is_email = is_email.is_ok_and(|email| email != Value::Bool(false));
    let script_url = clean_script_url(&field(request, "script_url")?);
    save_connection(
        services,
        site_id,
        &script_url,
        if is_email { email } else { "" },
    )?;
    flash(request, "success", "asyntai.connect_done")
}

/// `display($request)`.
fn display(services: &Services, request: &RequestHandle) -> Result<(), Throwable> {
    let has = |name: &str| request.with(|request| request.request().has(name));
    save_display(services, [has("show_users"), has("show_login")])?;
    flash(request, "success", "asyntai.display_saved")
}

/// `reset($request)`.
fn reset(services: &Services, request: &RequestHandle) -> Result<(), Throwable> {
    save_connection(services, "", "", "")?;
    flash(request, "success", "asyntai.reset_done")
}
