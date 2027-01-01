//! `EventSubscriber/SystemConfigurationSubscriber.php`.

use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_form::extension::core::types::{integer_type, text_type};
use symfony_validator::constraints::Common;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error;

use crate::config::{
    DEFAULT_NOTIFY_AFTER, GEOFENCE, LATITUDE, LONGITUDE, NOTIFY_AFTER, RADIUS, RESTRICT, TRACKING,
};

/// A setting with its texts.
fn setting(name: &'static str, class: &'static str) -> Setting {
    Setting::new(name, class)
        .message(name)
        .optional()
        .option("help", format!("{name}.help"))
}

/// A setting that is active or not.
fn switch(name: &'static str) -> Setting {
    setting(name, YES_NO_TYPE).default(false)
}

/// A whole number.
fn number(name: &'static str, min: i64, max: i64) -> Result<Setting, Error> {
    let range = Range::new(RangeOptions {
        min: Value::Int(min),
        max: Value::Int(max),
        ..RangeOptions::default()
    })?;
    Ok(setting(name, integer_type::CLASS).rule(range))
}

/// `createCoordinateRangeCallback($min, $max, $fieldName)`.
fn coordinate(name: &'static str, title: &'static str, limit: i32) -> Result<Setting, Error> {
    let format = Regex::new(RegexOptions {
        pattern: Some("/^-?\\d+(\\.\\d+)?$/".to_owned()),
        message: Some("Invalid coordinate format".to_owned()),
        ..RegexOptions::default()
    })?;
    let target = CallbackTarget::closure(move |value, context, _| {
        let is_empty = value.to_php_string().is_none_or(|text| text.is_empty());
        if !is_empty && to_float(value).abs() > f64::from(limit) {
            let message = format!("{title} must be between -{limit} and {limit}.");
            context.build_violation(message.as_str())?.add_violation()?;
        }
        Ok(())
    });
    Ok(setting(name, text_type::CLASS)
        .option("attr", php_array!["inputmode" => "decimal"])
        .rule(format)
        .rule(Callback::new(target, Common::default())))
}

/// The settings of the plugin.
pub(crate) fn section() -> Result<Section, Error> {
    let settings = vec![
        switch(TRACKING),
        switch(GEOFENCE),
        coordinate(LATITUDE, "Latitude", 90)?,
        coordinate(LONGITUDE, "Longitude", 180)?,
        number(RADIUS, 10, 1000)?,
        number(NOTIFY_AFTER, 0, 60)?.default(DEFAULT_NOTIFY_AFTER),
        switch(RESTRICT),
    ];
    Ok(Section::new("gps_tracking", settings).titled("gps.tracking"))
}
