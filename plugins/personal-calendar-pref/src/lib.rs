//! A port of [`PersonalCalendarPrefBundle`](https://github.com/district09/kimai_plugin_personal-calendar-pref).
//!
//! Each user can select the hours that the calendar shows.

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::form::setting::DAY_TIME_TYPE;
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::User;
use kimai_rs::user::preference::Field;
use kimai_rs::validator::setting::{SettingFormat, SettingRule};
use php2rs_compatibility_tools::value::{Object, PhpArray};
use symfony_http_kernel::exception::Throwable;
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};

kimai_rs::plugin_translations!();

/// The preference, the setting that is its default, and its name for the
/// script of the calendar.
const HOURS: [(&str, &str, &str); 2] = [
    (
        "calendar_visibleHours_begin",
        "calendar.visibleHours.begin",
        "timeframeBegin",
    ),
    (
        "calendar_visibleHours_end",
        "calendar.visibleHours.end",
        "timeframeEnd",
    ),
];
/// The default of `UserPreference::$section`.
const SECTION: &str = "default";
/// The default of `UserPreference::$order`.
const ORDER: i64 = 1000;

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20230616095926",
    include_str!("../migrations/Version20230616095926.sql"),
)];

/// The plugin.
pub struct PersonalCalendarPref;

impl Plugin for PersonalCalendarPref {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "PersonalCalendarPrefBundle",
            name: "PersonalCalendarPreference",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_personalcalendarpref",
            namespace: "KimaiPlugin\\PersonalCalendarPrefBundle",
            all: &MIGRATIONS,
        })
    }

    fn preference_values(
        &self,
        configuration: &SystemConfiguration,
    ) -> Vec<(&'static str, Option<String>)> {
        let value = |setting| configuration.find(setting).to_php_string();
        let hours = HOURS.map(|(name, setting, _)| {
            let value = value(setting);
            (
                name,
                value.map(|value| value.to_string_lossy().into_owned()),
            )
        });
        hours.into()
    }

    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        let mut fields = Vec::new();
        for (name, _, _) in HOURS {
            let not_blank = NotBlank::new(NotBlankOptions::default());
            fields.push(Field {
                name,
                section: SECTION,
                order: ORDER,
                class: DAY_TIME_TYPE,
                options: PhpArray::new(),
                constraints: vec![
                    Arc::new(not_blank),
                    Arc::new(SettingRule::new(SettingFormat::Time)),
                ],
                is_enabled: true,
            });
        }
        Ok(fields)
    }

    fn change_calendar_configuration(&self, user: &User, configuration: &mut PhpArray) {
        for (name, _, option) in HOURS {
            if let Some(value) = user.preference(name) {
                configuration.insert(option, value.into());
            }
        }
    }
}
