//! `Configuration/RetainerConfiguration.php` and
//! `EventSubscriber/SystemConfigurationSubscriber.php`: the settings of the
//! hours that the plugin books each month.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use symfony_form::extension::core::types::{integer_type, number_type, text_type};
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThan;
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error;

use crate::DOMAIN;

const ENABLED: &str = "happiness.retainer.enabled";
const DAY_OF_MONTH: &str = "happiness.retainer.day_of_month";
const HOURS: &str = "happiness.retainer.hours";
const DESCRIPTION: &str = "happiness.retainer.description";
const USER: &str = "happiness.retainer.user";
const ACTIVITY: &str = "happiness.retainer.activity_id";

/// Each month has this day.
const MAX_DAY: i64 = 28;
const MAX_HOURS: f64 = 24.0;
const MIN_HOURS: f64 = 0.01;

/// `DEFAULTS`.
pub(crate) fn defaults() -> Vec<(&'static str, Value)> {
    vec![
        (ENABLED, true.into()),
        (DAY_OF_MONTH, 1.into()),
        (HOURS, 1.0.into()),
        (
            DESCRIPTION,
            include_str!("description.txt").trim_end().into(),
        ),
        (USER, DOMAIN.into()),
        (ACTIVITY, 10.into()),
    ]
}

/// `RetainerConfiguration`.
#[derive(Clone, Copy)]
pub(crate) struct Settings<'a>(pub(crate) &'a SystemConfiguration);

impl Settings<'_> {
    pub(crate) fn is_enabled(self) -> bool {
        self.0.find(ENABLED).is_truthy()
    }

    pub(crate) fn day_of_month(self) -> i64 {
        to_int(&self.0.find(DAY_OF_MONTH)).clamp(1, MAX_DAY)
    }

    pub(crate) fn hours(self) -> f64 {
        to_float(&self.0.find(HOURS))
    }

    pub(crate) fn description(self) -> String {
        text(&self.0.find(DESCRIPTION)).unwrap_or_default()
    }

    pub(crate) fn user_name(self) -> String {
        let name = text(&self.0.find(USER)).unwrap_or_default();
        name.trim_matches(crate::SPACES).to_owned()
    }

    /// `getActivityId()`: 0 if there is none.
    pub(crate) fn activity(self) -> i64 {
        to_int(&self.0.find(ACTIVITY)).max(0)
    }
}

fn setting(name: &'static str, class: &'static str) -> Setting {
    let filled = NotBlank::new(NotBlankOptions::default());
    Setting::new(name, class).domain(DOMAIN).rule(filled)
}

fn between(min: impl Into<Value>, max: impl Into<Value>) -> Result<Range, Error> {
    Range::new(RangeOptions {
        min: min.into(),
        max: max.into(),
        ..RangeOptions::default()
    })
}

/// `onSystemConfiguration($event)`.
pub(crate) fn section() -> Result<Section, Error> {
    let positive = GreaterThan::new(ComparisonOptions {
        value: 0.into(),
        ..ComparisonOptions::default()
    })?;
    let settings = vec![
        setting(ENABLED, YES_NO_TYPE),
        setting(DAY_OF_MONTH, integer_type::CLASS).rule(between(1, MAX_DAY)?),
        setting(HOURS, number_type::CLASS).rule(between(MIN_HOURS, MAX_HOURS)?),
        setting(DESCRIPTION, text_type::CLASS),
        setting(USER, text_type::CLASS),
        setting(ACTIVITY, integer_type::CLASS).rule(positive),
    ];
    let section = Section::new("happiness_retainer", settings);
    Ok(section.titled_in("happiness.retainer.title", DOMAIN))
}
