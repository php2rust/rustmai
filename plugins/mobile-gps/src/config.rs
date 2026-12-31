//! `Service/GpsConfigService.php` and `Controller/GpsConfigController.php`:
//! if a client can store places, and the area of the work.

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::controller::{action, deny_access_unless_granted, locale, signed_in};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::entity::preference;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface;

const CLASS: &str = "KimaiPlugin\\KimaiMobileGPSInfoBundle\\Controller\\GpsConfigController";
/// The preference of a user.
pub(crate) const PREFERENCE: &str = "gps_tracking_enabled";
/// The setting for all users.
pub(crate) const TRACKING: &str = "gps.tracking_enabled";
pub(crate) const GEOFENCE: &str = "gps.geofence_enabled";
pub(crate) const LATITUDE: &str = "gps.geofence_center_lat";
pub(crate) const LONGITUDE: &str = "gps.geofence_center_lng";
pub(crate) const RADIUS: &str = "gps.geofence_radius";
pub(crate) const NOTIFY_AFTER: &str = "gps.geofence_notify_after";
pub(crate) const RESTRICT: &str = "gps.geofence_restrict_mobile_tracking";
/// `DEFAULT_GEOFENCE_NOTIFY_AFTER`: the minutes.
pub(crate) const DEFAULT_NOTIFY_AFTER: i64 = 5;

/// If a setting is active. Without a value, it is not.
pub(crate) fn is_on(configuration: &SystemConfiguration, name: &str) -> bool {
    configuration.find(name).is_truthy()
}

/// `isUserTrackingEnabled($user)`: active, if the user has no preference.
fn is_on_for(value: Option<&Value>) -> bool {
    value.is_none_or(Value::is_truthy)
}

/// `buildHelpText()`: the explanation, and if the tracking is active for the
/// user.
pub(crate) fn help(
    services: &Services,
    user: &Object,
    is_global: bool,
) -> Result<String, Throwable> {
    let request = services.request_stack.get_current_request();
    let locale = request.map_or_else(String::new, |request| locale(&request));
    let translator = RequestTranslator::new(locale);
    let text = |key: &str| {
        let text = translator.trans(Some(key.as_bytes()), &PhpArray::new(), None, None);
        text.map(|text| text.to_string_lossy().into_owned())
            .map_err(throwable)
    };
    let stored = preference(user, PREFERENCE).map_err(throwable)?;
    let stored = stored.map(|stored| kimai_rs::user::preference::value(&stored));
    let stored = stored.transpose().map_err(throwable)?;
    let mut status = if is_global && is_on_for(stored.as_ref()) {
        text("gps.user_tracking.status.active")?
    } else {
        text("gps.user_tracking.status.inactive")?
    };
    if !is_global {
        status.push(' ');
        status.push_str(&text("gps.user_tracking.status.global_disabled")?);
    }
    let explanation = text("gps.user_tracking.help.explanation")?;
    let label = text("gps.user_tracking.effective_status")?;
    Ok(format!("{explanation}\n{label}: {status}"))
}

/// `getGeofencesConfig()`: the area, if all its values are there.
fn geofences(configuration: &SystemConfiguration) -> PhpArray {
    let value = |name| {
        let value = configuration.find(name);
        let is_empty = value.to_php_string().is_none_or(|text| text.is_empty());
        (!is_empty).then_some(value)
    };
    let values = (value(LATITUDE), value(LONGITUDE), value(RADIUS));
    let (Some(latitude), Some(longitude), Some(radius)) = values else {
        return PhpArray::new();
    };
    if !is_on(configuration, GEOFENCE) {
        return PhpArray::new();
    }
    let minutes = value(NOTIFY_AFTER).map_or(DEFAULT_NOTIFY_AFTER, |minutes| to_int(&minutes));
    let geofence = php_array![
        "id" => "default",
        "name" => "Workplace",
        "enabled" => true,
        "center_lat" => to_float(&latitude),
        "center_lng" => to_float(&longitude),
        "radius" => to_int(&radius),
        "notify_after_minutes" => minutes,
        "restrict_mobile_tracking" => is_on(configuration, RESTRICT),
    ];
    PhpArray::list([geofence.into()])
}

/// `getConfig()`.
fn config(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let configuration = &services.configuration;
    let user = signed_in(services)?;
    let is_global = is_on(configuration, TRACKING);
    let is_user = is_on_for(user.preference(PREFERENCE).map(Value::from).as_ref());
    let answer = php_array![
        "global_enabled" => is_global,
        "user_enabled" => is_user,
        "effective" => is_global && is_user,
        "geofences" => geofences(configuration),
    ];
    JsonResponse::new(answer.into(), 200, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// `GpsConfigController`.
pub(crate) fn controller(services: &Arc<Services>) -> Class {
    let action = action(services, CLASS, "getConfig", vec![], config);
    Class::new(CLASS).with_method(action)
}
