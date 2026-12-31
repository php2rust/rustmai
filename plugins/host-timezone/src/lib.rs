//! A port of [`HostTimezoneBundle`](https://github.com/Bucket1616/HostTimezoneBundle).
//!
//! The time zone of a user can follow the one of the browser.
//!
//! The PHP plugin stores a user also when the form with the changes is not valid.
//! Here the form stores the preference together with the other changes.

use std::any::Any;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::form::user_edit::USER_EDIT_TYPE;
use kimai_rs::form::{FormContext, is_on};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::user::entity::set_preference;
use kimai_rs::user::preference::Field;
use kimai_rs::user::{User, preference_of};
use php2rs_compatibility_tools::date::{DateTimeZone, date_default_timezone_set};
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_form::exception::Error as FormError;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_extension_interface::{
    FormTypeExtensionInterface, FormTypeExtensionRef,
};
use symfony_form::{form_event, form_events};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::event::{RequestEvent, ResponseEvent};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;
use symfony_security_core::authentication::token::storage::TokenStorageInterface as _;
use twig::Error;

/// `PREF_NAME`.
const PREFERENCE: &str = "follow_host_timezone";
/// `COOKIE_NAME`.
const COOKIE: &str = "kimai_client_tz";
const LABEL: &str = "Follow Browser Timezone";
/// The directory of the system with a file for each time zone. A file for an
/// old name is a link to the one with the new name.
const ZONES: &str = "/usr/share/zoneinfo";
/// The places of the values in the script, in their order.
const PLACES: [&str; 3] = ["{$enabledJson}", "{$cookieName}", "{$currentTz}"];

/// `filter_var($value, FILTER_VALIDATE_BOOLEAN)`.
fn is_true(value: Option<&str>) -> bool {
    let value = value.unwrap_or_default().trim().to_ascii_lowercase();
    ["1", "true", "on", "yes"].contains(&value.as_str())
}

/// `renderJavascript($event)`.
fn script(page: &PageView<'_>) -> Result<String, Error> {
    let Some(user) = page.user else {
        return Ok(String::new());
    };
    let values = [
        is_true(user.preference(PREFERENCE)).into(),
        COOKIE.into(),
        user.timezone().into(),
    ];
    let mut script = String::new();
    let mut rest = include_str!("script.html");
    for (place, value) in PLACES.into_iter().zip(values) {
        if let Some((start, end)) = rest.split_once(place) {
            script += start;
            script += &PageView::script_value(&value)?;
            rest = end;
        }
    }
    Ok(script + rest)
}

fn is_known(zone: &str) -> bool {
    DateTimeZone::list_identifiers(DateTimeZone::ALL, None)
        .is_ok_and(|names| names.iter().any(|name| name == zone))
}

/// `canonicalizeTimezone($tz)`: the name of the time zone that the program
/// knows.
fn known_zone(zone: &str) -> Option<String> {
    if is_known(zone) {
        return Some(zone.to_owned());
    }
    // `Asia/Calcutta`, but no path to another directory.
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || "/_+-".contains(letter);
    if !zone.starts_with(|letter: char| letter.is_ascii_alphabetic())
        || !zone.chars().all(is_letter)
    {
        return None;
    }
    let zones = fs::canonicalize(ZONES).ok()?;
    let file = fs::canonicalize(Path::new(ZONES).join(zone)).ok()?;
    let name = file.strip_prefix(zones).ok()?.to_str()?;
    is_known(name).then(|| name.to_owned())
}

/// `syncTimezone($event)`: stores the time zone that the browser sent.
fn synchronize(services: &Services, request: &RequestHandle) -> Result<(), Throwable> {
    let Some(account) = services.user()? else {
        return Ok(());
    };
    let Some(user) = User::of(&account).filter(|user| is_true(user.preference(PREFERENCE))) else {
        return Ok(());
    };
    let cookie = request.with(|request| request.cookies().get(COOKIE, Value::Null));
    let cookie = text(&cookie.map_err(throwable)?).unwrap_or_default();
    let Some(zone) = known_zone(cookie.trim()).filter(|zone| user.timezone() != zone) else {
        return Ok(());
    };
    let manager = services.database.manager().map_err(throwable)?;
    let entity = run_now(manager.find(USER, Value::Int(user.id()))).map_err(throwable)?;
    let Some(entity) = entity else {
        return Ok(());
    };
    set_preference(&entity, "timezone", Some(&zone)).map_err(throwable)?;
    services.database.store(&entity).map_err(throwable)?;

    // The request goes on with the new time zone.
    let user = User::from_entity(&entity).map_err(throwable)?;
    let user = user.with_default_preferences(&services.configuration);
    let token = services.token_storage.get_token().map_err(throwable)?;
    if let Some(token) = token {
        token.set_user(Arc::new(user)).map_err(throwable)?;
    }
    date_default_timezone_set(&zone);
    Ok(())
}

fn on_request(services: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    if event.is_main_request() {
        synchronize(services, event.get_request())?;
    }
    Ok(())
}

/// The user can have signed in with this request.
fn on_response(services: &Services, event: &mut ResponseEvent) -> Result<(), Throwable> {
    if event.is_main_request() {
        synchronize(services, event.get_request())?;
    }
    Ok(())
}

/// `UserEditTypeExtension`.
struct UserEditTypeExtension;

impl FormTypeExtensionInterface for UserEditTypeExtension {
    fn get_extended_types(&self) -> Vec<String> {
        vec![USER_EDIT_TYPE.to_owned()]
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), FormError> {
        if !is_on(options, "include_preferences") {
            return Ok(());
        }
        let field = php_array!["label" => LABEL, "mapped" => false];
        builder.add(PREFERENCE.into(), Some(YES_NO_TYPE), field)?;

        let show = form_event::listener(|event| {
            if let Some(user) = event.get_data().as_object() {
                let value = preference_of(user, PREFERENCE)?;
                let field = event.get_form().get(PREFERENCE)?;
                field.set_data(is_true(value.as_deref()).into())?;
            }
            Ok(())
        });
        builder.add_event_listener(form_events::POST_SET_DATA, show, 0)?;

        let apply = form_event::listener(|event| {
            if let Some(user) = event.get_data().as_object() {
                let value = event.get_form().get(PREFERENCE)?.get_data()?;
                let value = if value.is_truthy() { "1" } else { "0" };
                set_preference(user, PREFERENCE, Some(value))?;
            }
            Ok(())
        });
        builder.add_event_listener(form_events::POST_SUBMIT, apply, 0)
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\HostTimezoneBundle\\Form\\UserEditTypeExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The plugin.
pub struct HostTimezone;

impl Plugin for HostTimezone {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "HostTimezoneBundle",
            name: "Browser Timezone Sync",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn preference_values(&self, _: &SystemConfiguration) -> Vec<(&'static str, Option<String>)> {
        vec![(PREFERENCE, Some(String::new()))]
    }

    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        Ok(vec![Field {
            name: PREFERENCE,
            section: "locale",
            order: 201,
            class: YES_NO_TYPE,
            options: php_array!["label" => LABEL],
            constraints: Vec::new(),
            is_enabled: true,
        }])
    }

    fn form_extensions(&self, _: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(UserEditTypeExtension)]
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(services, dispatcher, KernelEvents::REQUEST, 7, on_request)?;
        listen(services, dispatcher, KernelEvents::RESPONSE, 0, on_response)
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::Javascript => script(page),
            _ => Ok(String::new()),
        }
    }
}
