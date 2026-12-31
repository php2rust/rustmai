//! A port of [`UserPreferenceBundle`](https://github.com/backoffice-plus/kimai-user-preference-bundle).
//!
//! The preferences of a user show the hours of work and the holidays.

use std::sync::Arc;

use kimai_rs::error::throwable;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use symfony_form::extension::core::types::number_type;
use symfony_http_kernel::exception::Throwable;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::range::{Range, RangeOptions};

/// The preferences and their parts of the page.
const FIELDS: [(&str, &str); 8] = [
    ("work_monday", "workhours"),
    ("work_tuesday", "workhours"),
    ("work_wednesday", "workhours"),
    ("work_thursday", "workhours"),
    ("work_friday", "workhours"),
    ("work_saturday", "workhours"),
    ("work_sunday", "workhours"),
    ("holidays", "holidays"),
];
/// The default of `UserPreference::$order`.
const ORDER: i64 = 1000;

/// The plugin.
pub struct UserPreference;

impl Plugin for UserPreference {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "UserPreferenceBundle",
            name: "UserPreferenceBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        let range = Range::new(RangeOptions {
            min: Value::Int(0),
            ..RangeOptions::default()
        });
        let range: Arc<dyn Constraint> = Arc::new(range.map_err(throwable)?);
        let fields = FIELDS.map(|(name, section)| Field {
            name,
            section,
            order: ORDER,
            class: number_type::CLASS,
            options: php_array!["html5" => true],
            constraints: vec![Arc::clone(&range)],
            is_enabled: true,
        });
        Ok(fields.into())
    }
}
