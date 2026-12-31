//! A port of [`WorkingTimeSpanBundle`](https://github.com/ralf1070/WorkingTimeSpanBundle).
//!
//! The working time of a day is the time from the first begin to the last end,
//! so records at the same time count only one time.

mod calculator;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::date_time_factory::{start_of_day, year_of};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::User;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_form::extension::core::types::integer_type;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error;

use crate::calculator::{Limits, times};

kimai_rs::plugin_translations!();

const ENABLED: &str = "working_time_calc.enabled";
const GAP: &str = "working_time_calc.gap_tolerance";
const DURATION: &str = "working_time_calc.max_duration";
const DEFAULT_MINUTES: i64 = 3;
const DEFAULT_HOURS: i64 = 16;
const SECONDS_OF_MINUTE: i64 = 60;
const SECONDS_OF_HOUR: i64 = 3600;

/// A number in the settings, or the default until somebody stores the settings.
fn number(configuration: &SystemConfiguration, name: &str, default: i64) -> i64 {
    let value = configuration.find(name);
    if value.is_null() {
        default
    } else {
        to_int(&value)
    }
}

fn range(min: i64, max: i64) -> Result<Range, Error> {
    Range::new(RangeOptions {
        min: Value::Int(min),
        max: Value::Int(max),
        ..RangeOptions::default()
    })
}

/// The plugin.
pub struct WorkingTimeSpan;

impl Plugin for WorkingTimeSpan {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WorkingTimeSpanBundle",
            name: "Working Time Span",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), Error> {
        let settings = vec![
            Setting::new(ENABLED, YES_NO_TYPE)
                .message(ENABLED)
                .default(true)
                .option("help", "working_time_calc.enabled.help"),
            Setting::new(GAP, integer_type::CLASS)
                .message(GAP)
                .default(DEFAULT_MINUTES)
                .rule(range(0, 60)?)
                .option("help", "working_time_calc.gap_tolerance.help"),
            Setting::new(DURATION, integer_type::CLASS)
                .message(DURATION)
                .default(DEFAULT_HOURS)
                .rule(range(1, 24)?)
                .option("help", "working_time_calc.max_duration.help"),
        ];
        let section = Section::new("working_time_calc", settings);
        sections.push(section.titled("working_time_calc"));
        Ok(())
    }

    /// `WorkingTimeYearSubscriber`.
    fn change_working_times(
        &self,
        database: &RequestDatabase,
        user: &User,
        year: &mut Year,
        until: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        let Some(services) = database.services() else {
            return Ok(());
        };
        let configuration = &services.configuration;
        if !configuration.find(ENABLED).is_truthy() {
            return Ok(());
        }
        let limits = Limits {
            gap: number(configuration, GAP, DEFAULT_MINUTES) * SECONDS_OF_MINUTE,
            duration: number(configuration, DURATION, DEFAULT_HOURS) * SECONDS_OF_HOUR,
        };
        let [first, last] = year_of(&year.date)?;
        let last = start_of_day(&last)?;
        let times = times(database, user.id(), [&first, &last], limits)?;
        for day in year.months.iter_mut().flat_map(|month| &mut month.days) {
            if day.date > *until || day.is_locked() {
                continue;
            }
            if let Some(time) = times.get(&day.date.format("Y-m-d")) {
                day.time.actual = *time;
            }
        }
        Ok(())
    }
}
