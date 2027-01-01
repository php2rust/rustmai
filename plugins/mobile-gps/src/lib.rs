//! A port of [`KimaiMobileGPSInfoBundle`](https://github.com/cloudrizon/kimai-mobile-gps-info-bundle).
//!
//! A mobile client stores where the user started and stopped a time record.
//! The form of the record shows the two places on a map.

mod config;
mod settings;

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::own_field::{FieldContext, OwnField, Owner};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::text_type;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error;

kimai_rs::plugin_translations!();

/// `PermissionsSubscriber::PERMISSION_EDIT_USER_TRACKING`.
const EDIT_PREFERENCE: &str = "gps_edit_user_preference";
/// `PermissionsSubscriber::PERMISSION_VIEW_DATA`.
const VIEW_DATA: &str = "gps_view_data";
/// `PermissionsSubscriber::PERMISSION_EDIT_DATA`.
const EDIT_DATA: &str = "gps_edit_data";

/// `getCoordinateConstraints()`: a latitude and a longitude.
fn coordinate_rules() -> Result<Vec<Arc<dyn Constraint>>, Error> {
    let length = Length::new(LengthOptions {
        max: Some(50),
        ..LengthOptions::default()
    })?;
    let format = Regex::new(RegexOptions {
        pattern: Some("/^-?\\d+\\.?\\d*\\s*,\\s*-?\\d+\\.?\\d*$/".to_owned()),
        message: Some("gps.coordinate_format_invalid".to_owned()),
        ..RegexOptions::default()
    })?;
    Ok(vec![Arc::new(length), Arc::new(format)])
}

/// The plugin.
pub struct KimaiMobileGPSInfo;

impl Plugin for KimaiMobileGPSInfo {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "KimaiMobileGPSInfoBundle",
            name: "Kimai Mobile GPS Info Plugin",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![config::controller(services)]
    }

    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("Kimai Mobile GPS Info", "gps_")]
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), Error> {
        sections.push(settings::section()?);
        Ok(())
    }

    fn preference_values(&self, _: &SystemConfiguration) -> Vec<(&'static str, Option<String>)> {
        vec![(config::PREFERENCE, Some("1".to_owned()))]
    }

    /// `UserPreferenceSubscriber`: the help tells if the tracking is active.
    fn preferences(&self, services: &Services, user: &Object) -> Result<Vec<Field>, Throwable> {
        let is_global = config::is_on(&services.configuration, config::TRACKING);
        Ok(vec![Field {
            name: config::PREFERENCE,
            section: "gps",
            order: 1000,
            class: YES_NO_TYPE,
            options: php_array![
                "label" => "gps.user_tracking_enabled",
                "help" => config::help(services, user, is_global)?,
            ],
            constraints: Vec::new(),
            is_enabled: is_global && services.is_granted(EDIT_PREFERENCE)?,
        }])
    }

    /// `TimesheetMetaDefinitionSubscriber`.
    fn own_fields(
        &self,
        context: &FieldContext<'_>,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        let is_granted = context.is_granted;
        if owner != Owner::Timesheet || !is_granted(VIEW_DATA, &Value::Null)? {
            return Ok(Vec::new());
        }
        let options = if is_granted(EDIT_DATA, &Value::Null)? {
            PhpArray::new()
        } else {
            php_array!["disabled" => true]
        };
        let field = |name, label: &str| {
            Ok::<_, Thrown>(OwnField {
                label: Some(label.to_owned()),
                options: options.clone(),
                constraints: coordinate_rules().map_err(|error| error.to_thrown())?,
                ..OwnField::new(name, text_type::CLASS)
            })
        };
        Ok(vec![
            field("gps_start_location", "gps.start_location")?,
            field("gps_stop_location", "gps.stop_location")?,
        ])
    }

    fn content_priority(&self) -> i32 {
        100
    }

    /// `GeofenceAdminThemeSubscriber` and `GpsMapThemeSubscriber`.
    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, twig::Error> {
        let parts = match place {
            Place::Stylesheet => [
                include_str!("geofence_style.html"),
                include_str!("map_style.html"),
            ],
            Place::Javascript => [
                include_str!("geofence_script.html"),
                include_str!("map_script.html"),
            ],
            _ => return Ok(String::new()),
        };
        if !(page.is_granted)(VIEW_DATA, &Value::Null)? {
            return Ok(String::new());
        }
        Ok(parts.map(str::trim_end).concat())
    }
}
