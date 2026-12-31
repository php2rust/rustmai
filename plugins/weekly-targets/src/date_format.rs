//! `Reporting/DateTimeFormat.php` and `EventSubscriber/SettingsSubscriber.php`:
//! the format of the dates in the report and in the summary.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_form::extension::core::types::choice_type;

/// `DateTimeFormat::SETTING`.
const SETTING: &str = "weekly_targets.datetime_format";

/// A line of `DateTimeFormat::FORMATS`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DateFormat {
    name: &'static str,
    date: &'static str,
    date_time: &'static str,
    /// The last evening of 2026, which cannot be read as another day.
    example: &'static str,
}

const FORMATS: [DateFormat; 4] = [
    DEFAULT,
    DateFormat {
        name: "dmy",
        date: "d/m/Y",
        date_time: "d/m/Y H:i",
        example: "31/12/2026 18:30",
    },
    DateFormat {
        name: "dmy_dot",
        date: "d.m.Y",
        date_time: "d.m.Y H:i",
        example: "31.12.2026 18:30",
    },
    DateFormat {
        name: "mdy",
        date: "m/d/Y",
        date_time: "m/d/Y g:i A",
        example: "12/31/2026 6:30 PM",
    },
];
/// `DateTimeFormat::DEFAULT`.
const DEFAULT: DateFormat = DateFormat {
    name: "iso8601",
    date: "Y-m-d",
    date_time: "Y-m-d H:i",
    example: "2026-12-31 18:30",
};

impl DateFormat {
    /// `formats()`.
    pub(crate) fn of(configuration: &SystemConfiguration) -> Self {
        let name = text(&configuration.find(SETTING)).unwrap_or_default();
        let format = FORMATS.into_iter().find(|format| format.name == name);
        format.unwrap_or(DEFAULT)
    }

    pub(crate) fn date(self, date: &DateTimeImmutable) -> String {
        date.format(self.date)
    }

    pub(crate) fn date_time(self, date: &DateTimeImmutable) -> String {
        date.format(self.date_time)
    }
}

/// `onSystemConfiguration($event)`.
pub(crate) fn section() -> Section {
    let choices = FORMATS.map(|format| (Key::from(format.example), Value::from(format.name)));
    let setting = Setting::new(SETTING, choice_type::CLASS)
        .message(SETTING)
        .default(DEFAULT.name)
        .option("required", true)
        .option("choices", PhpArray::from_iter(choices))
        .option("choice_translation_domain", false)
        .option("help", "weekly_targets.datetime_format_help");
    Section::new("weekly_targets", vec![setting]).titled("weekly_targets.title")
}
