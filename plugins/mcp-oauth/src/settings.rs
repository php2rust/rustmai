//! `EventSubscriber/SystemConfigurationSubscriber.php`: how long the log of
//! the calls stays.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::ops::to_int;
use symfony_form::extension::core::types::integer_type;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::{GreaterThanOrEqual, LessThanOrEqual};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;

const KEY: &str = "mcp.audit.retention_days";
const DEFAULT: i64 = 90;
pub(crate) const MIN: i64 = 1;
pub(crate) const MAX: i64 = 3650;

/// The days of the setting, which can be a wrong number.
pub(crate) fn stored_days(configuration: &SystemConfiguration) -> i64 {
    match configuration.find(KEY) {
        Value::Null => DEFAULT,
        days => to_int(&days),
    }
}

/// `getRetentionDays()`.
pub(crate) fn days(configuration: &SystemConfiguration) -> i64 {
    Some(stored_days(configuration))
        .filter(|days| (MIN..=MAX).contains(days))
        .unwrap_or(DEFAULT)
}

pub(crate) fn section() -> Result<Section, Error> {
    let limit = |limit: i64| ComparisonOptions {
        value: limit.into(),
        ..ComparisonOptions::default()
    };
    let days = Setting::new(KEY, integer_type::CLASS)
        .message("Audit log retention (days)")
        .default(DEFAULT)
        .rule(NotNull::default_constraint())
        .rule(GreaterThanOrEqual::new(limit(MIN))?)
        .rule(LessThanOrEqual::new(limit(MAX))?);
    Ok(Section::new("mcp", vec![days]).titled("MCP"))
}
