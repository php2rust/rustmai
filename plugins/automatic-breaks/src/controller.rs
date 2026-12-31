//! `Controller/SettingsController.php` and `Api/NotificationController.php`.

use std::sync::Arc;

use kimai_rs::api;
use kimai_rs::controller::form_page::{UPDATE_SUCCESS, is_sent};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, deny_access_unless_granted_on, flash, locale,
    redirect_to_route, render, signed_in,
};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::repository::configuration;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::form::{SETTINGS_TYPE, form_data, policy};
use crate::notice::Receipt;
use crate::policy::{KEY, MAX_RULES, Policy};

const SETTINGS: &str = "KimaiPlugin\\AutomaticBreaksBundle\\Controller\\SettingsController";
const NOTIFICATION: &str = "KimaiPlugin\\AutomaticBreaksBundle\\Api\\NotificationController";
pub(crate) const ROUTE: &str = "automatic_breaks_settings";
pub(crate) const PERMISSION: &str = "system_configuration";
const NO_CONTENT: i64 = 204;

pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    let id = vec![Parameter::new("id")];
    let settings = action(services, SETTINGS, "index", vec![], index);
    let notification = action(services, NOTIFICATION, "get", id, notification);
    vec![
        Class::new(SETTINGS).with_method(settings),
        Class::new(NOTIFICATION).with_method(notification),
    ]
}

/// `index($request, …)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, PERMISSION)?;
    let stored = Policy::of(&services.configuration).map_err(throwable)?;
    let data = form_data(&stored, &services.database).map_err(throwable)?;
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(SETTINGS_TYPE, data.into(), PhpArray::new())
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        if let Some(policy) = policy(&form.get_data().map_err(throwable)?) {
            let json = policy.json().map_err(throwable)?;
            let manager = services.database.manager().map_err(throwable)?;
            configuration::save(manager, &[(KEY, json.into())]).map_err(throwable)?;
            flash(request, "success", UPDATE_SUCCESS)?;
            return redirect_to_route(services, request, ROUTE);
        }
        let text = Some(&b"automatic_breaks.invalid"[..]);
        let translator = RequestTranslator::new(locale(request));
        let text = translator.trans(text, &PhpArray::new(), None, None);
        let error = FormError::message(text.map_err(throwable)?.to_string_lossy());
        form.add_error(error).map_err(throwable)?;
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("automatic_breaks.title").value(),
        "form" => view_object(&view),
        "max_rules" => i64::try_from(MAX_RULES).unwrap_or(i64::MAX),
        "breaks_enabled" => services.configuration.is_break_time_enabled(),
    ];
    let template = "@AutomaticBreaks/settings.html.twig";
    render(services, request, template, parameters)
}

fn not_found(message: &str) -> Throwable {
    HttpException::not_found(HttpArgs::message(message)).throwable()
}

/// `/^[a-z]{2,3}(?:_[A-Za-z]{2,8}){0,2}$/D`.
fn is_locale(name: &str) -> bool {
    let mut parts = name.split('_');
    let is_language = parts.next().is_some_and(|language| {
        (2..=3).contains(&language.len()) && language.bytes().all(|b| b.is_ascii_lowercase())
    });
    let parts: Vec<_> = parts.collect();
    let is_part = |part: &&str| {
        (2..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphabetic())
    };
    is_language && parts.len() <= 2 && parts.iter().all(is_part)
}

/// `get($timesheet, $request, $formatter)`.
fn notification(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let id = arguments.get(1).cloned().unwrap_or_default();
    let manager = services.database.manager().map_err(throwable)?;
    let record = run_now(manager.find(TIMESHEET, id)).map_err(throwable)?;
    let record = record.map(Timesheet::from_object);
    let record = record.ok_or_else(|| not_found("Not Found"))?;
    deny_access_unless_granted_on(services, "view", &record.value())?;
    let receipt = Receipt::of(&record).map_err(throwable)?;
    let mut response = if let Some(receipt) = receipt {
        let present = locale(request);
        let wanted = request.with(|request| request.query().get_string("locale", present.as_str()));
        let wanted = wanted.ok().map(|name| name.to_string_lossy().into_owned());
        let wanted = wanted.filter(|locale| is_locale(locale));
        let locale = wanted.ok_or_else(|| not_found("Invalid locale."))?;
        api::response(&receipt.message(&locale).map_err(throwable)?.into())?
    } else {
        let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
        Response::new(Some(""), NO_CONTENT, headers).map_err(throwable)?
    };
    let headers = response.headers_mut();
    let cache = headers.set(b"Cache-Control", "private, no-store", true);
    cache.map_err(throwable)?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::is_locale;

    #[rstest]
    #[case::language("de", true)]
    #[case::region("de_CH", true)]
    #[case::script("zh_Hant_TW", true)]
    #[case::three_letters("gsw", true)]
    #[case::one_letter("d", false)]
    #[case::hyphen("de-CH", false)]
    #[case::too_many("zh_Hant_TW_x", false)]
    #[case::empty_part("de_", false)]
    #[case::path("../de", false)]
    #[case::empty("", false)]
    fn locales(#[case] name: &str, #[case] expected: bool) {
        assert_eq!(is_locale(name), expected);
    }
}
