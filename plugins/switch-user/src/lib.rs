//! A port of [`SwitchUserBundle`](https://github.com/ralf1070/SwitchUserBundle).
//!
//! A super administrator can see the program as another user.

use std::sync::Arc;

use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, locale, render};
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::locales;
use kimai_rs::menu::{Checker, MenuItem};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::repository::query::UserQuery;
use kimai_rs::repository::user;
use kimai_rs::security::switch_user_listener;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::{Messages, RequestTranslator};
use kimai_rs::user::ROLE_SUPER_ADMIN;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Value, php_array};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::event::RequestEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use symfony_security_core::authentication::token::{SwitchUserToken, TokenRef};
use symfony_security_core::user::user_interface::user_value;
use symfony_security_http::firewall::firewall_listener_interface::FirewallListenerInterface as _;
use symfony_translation_contracts::TranslatorInterface as _;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const CLASS: &str = "KimaiPlugin\\SwitchUserBundle\\Controller\\SwitchUserController";

/// `list($userRepository)`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, ROLE_SUPER_ADMIN)?;
    let mut query = UserQuery::new(services.viewer(&signed_in(services)?)?);
    query.viewer.sees_all_data = true;
    query.is_system_account = Some(false);
    let manager = services.database.manager().map_err(throwable)?;
    let users = user::find_all(manager, &query).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("switch_user").value(),
        "users" => PhpArray::list(users.into_iter().map(Value::Object)),
        "currentUser" => services.user()?.as_ref().map_or(Value::Null, user_value),
    ];
    render(
        services,
        request,
        "@SwitchUser/switch.html.twig",
        parameters,
    )
}

/// Whether a path belongs to the API, which has its own sign-in.
fn is_api(path: &[u8]) -> bool {
    path == b"/api" || path.starts_with(b"/api/")
}

/// `SwitchUserRequestListener`: `?_switch_user=name` changes the user, and
/// `?_switch_user=_exit` goes back.
fn switch(services: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    let request = event.get_request().clone();
    let path = request.with_mut(Request::get_path_info);
    if is_api(path.map_err(throwable)?.as_bytes()) {
        return Ok(());
    }
    let listener = switch_user_listener(services, ROLE_SUPER_ADMIN)?;
    if listener.supports(&request)? != Some(false) {
        listener.authenticate(event)?;
    }
    Ok(())
}

/// `$this->translator->trans($id, $parameters)`.
fn translate(services: &Services, id: &str, parameters: &PhpArray) -> Result<String, Error> {
    let request = services.request_stack.get_current_request();
    let locale = request.map_or_else(|| locales::DEFAULT.to_owned(), |request| locale(&request));
    let text = RequestTranslator::new(locale).trans(Some(id.as_bytes()), parameters, None, None);
    let text = text.map_err(|error| Error::runtime(error.to_string(), -1, None))?;
    Ok(text.to_string_lossy().into_owned())
}

/// `$token->getOriginalToken()`, for the token of another user.
fn original(token: &TokenRef) -> Option<&TokenRef> {
    let token = (&**token as &dyn PhpObject).downcast_ref::<SwitchUserToken>();
    token.map(SwitchUserToken::get_original_token)
}

/// The plugin.
pub struct SwitchUser;

impl Plugin for SwitchUser {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "SwitchUserBundle",
            name: "Switch User",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "list", vec![], list);
        vec![Class::new(CLASS).with_method(action)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_user_links(
        &self,
        services: &Services,
        links: &mut Vec<MenuItem>,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        let token = services.token_storage.get_token();
        let token = token.map_err(|error| Error::runtime(error.to_string(), -1, None))?;
        if let Some(original) = token.as_ref().and_then(original) {
            let name = original.get_user_identifier();
            let names = php_array!["%name%" => name];
            let label = translate(services, "switch_user.back_to", &names)?;
            links.push(
                MenuItem::page("switch_user_exit", label, "homepage", "fas fa-user-shield")
                    .with_route_arguments(php_array!["_switch_user" => "_exit"]),
            );
        } else if is_granted(ROLE_SUPER_ADMIN, &Value::Null)? {
            links.push(MenuItem::page(
                "switch_user",
                "switch_user",
                "switch_user_list",
                "fas fa-people-arrows",
            ));
        }
        Ok(())
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(services, dispatcher, KernelEvents::REQUEST, 7, switch)
    }
}
