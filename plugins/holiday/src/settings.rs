//! `Service/HolidayConfiguration.php` and
//! `EventSubscriber/SystemConfigurationSubscriber.php`.

use std::collections::HashMap;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_form::extension::core::types::{checkbox_type, choice_type, integer_type};
use symfony_validator::constraints::abstract_comparison::ZeroComparisonOptions;
use symfony_validator::constraints::comparisons::PositiveOrZero;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::exception::Error as ValidatorError;

use crate::model::Kind;

const COMMENT_REQUIRED: &str = "holiday.absence_comment_required";
const HALF_DAY_VACATION: &str = "holiday.allow_half_day_vacation";
const ONLY_WORKDAYS: &str = "holiday.restrict_timesheets_to_workdays";
const PROJECT: &str = "holiday.absence_project_id";
const ACTIVITY: &str = "holiday.absence_activity_id";
const UPDATE_CHECK: &str = "holiday.update_check";
const PUBLIC_HOLIDAY_MODE: &str = "holiday.calculation_mode_public_holiday";
const CARRY_FROM: &str = "holiday.carry_over_from_year";
const CARRY_DAYS: &str = "holiday.carry_over_max_days";
const CARRY_UNTIL: &str = "holiday.carry_over_until_month";

/// The days of the last year are valid until the end of this month.
const CARRY_DEFAULT_MONTH: i64 = 3;
/// The days stay valid.
const CARRY_ALWAYS: i64 = 0;

/// `CalculationMode`: how a day off changes the working times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The day counts as work.
    Compensate,
    /// The user has to work less.
    Reduce,
}

impl Mode {
    const fn name(self) -> &'static str {
        match self {
            Self::Compensate => "compensate",
            Self::Reduce => "reduce",
        }
    }
}

/// The stored settings of the plugin.
#[derive(Debug)]
pub(crate) struct Settings(HashMap<String, Option<String>>);

impl Settings {
    pub(crate) fn load(database: &RequestDatabase) -> Result<Self, Thrown> {
        let sql = "SELECT name, value FROM kimai2_configuration WHERE name LIKE 'holiday.%'";
        let rows = database.rows(sql, &PhpArray::new())?;
        let rows = rows.iter().filter_map(|row| {
            let mut values = row.values();
            Some((text(values.next()?)?, text(values.next()?)))
        });
        Ok(Self(rows.collect()))
    }

    fn find(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(Option::as_deref)
    }

    fn is_on(&self, name: &str, default: bool) -> bool {
        self.find(name)
            .map_or(default, |value| !matches!(value, "" | "0"))
    }

    fn number(&self, name: &str) -> Option<i64> {
        let value = self.find(name).filter(|value| !value.is_empty())?;
        Some(to_int(&value.into()))
    }

    pub(crate) fn is_comment_required(&self) -> bool {
        self.is_on(COMMENT_REQUIRED, false)
    }

    pub(crate) fn allows_half_day_vacation(&self) -> bool {
        self.is_on(HALF_DAY_VACATION, true)
    }

    pub(crate) fn allows_only_workdays(&self) -> bool {
        self.is_on(ONLY_WORKDAYS, false)
    }

    pub(crate) fn checks_updates(&self) -> bool {
        self.is_on(UPDATE_CHECK, true)
    }

    /// The project and the activity of the generated time records.
    pub(crate) fn project_and_activity(&self) -> Option<(i64, i64)> {
        Some((self.number(PROJECT)?, self.number(ACTIVITY)?))
    }

    pub(crate) fn carry_over_from(&self) -> Option<i64> {
        self.number(CARRY_FROM)
    }

    pub(crate) fn carry_over_days(&self) -> Option<i64> {
        self.number(CARRY_DAYS)
    }

    /// The last month in which the days of the last year are valid.
    pub(crate) fn carry_over_month(&self) -> Option<i64> {
        let month = self.number(CARRY_UNTIL).unwrap_or(CARRY_DEFAULT_MONTH);
        Some(month).filter(|month| *month != CARRY_ALWAYS)
    }

    fn mode_of(&self, name: &str) -> Mode {
        if self.find(name) == Some(Mode::Reduce.name()) {
            Mode::Reduce
        } else {
            Mode::Compensate
        }
    }

    pub(crate) fn mode(&self, kind: Kind) -> Mode {
        self.mode_of(&mode_setting(kind.name()))
    }

    pub(crate) fn public_holiday_mode(&self) -> Mode {
        self.mode_of(PUBLIC_HOLIDAY_MODE)
    }
}

fn mode_setting(kind: &str) -> String {
    format!("holiday.calculation_mode_{kind}")
}

/// `onSystemConfiguration($event)`.
pub(crate) fn sections() -> Vec<Section> {
    let setting = |name, class| Setting::new(name, class).message(name).optional();
    let check = |name, default| {
        let setting = setting(name, checkbox_type::CLASS);
        if default {
            setting.default(true)
        } else {
            setting
        }
    };
    let usual = vec![
        check(COMMENT_REQUIRED, false),
        check(HALF_DAY_VACATION, true),
        check(ONLY_WORKDAYS, false),
        setting(PROJECT, integer_type::CLASS),
        setting(ACTIVITY, integer_type::CLASS),
        check(UPDATE_CHECK, true).option("help", "holiday.update_check.help"),
    ];
    let modes = [Mode::Compensate, Mode::Reduce].map(|mode| {
        let label = format!("holiday.calc_mode.{}", mode.name());
        (label, Value::from(mode.name()))
    });
    let modes = PhpArray::from_iter(modes);
    let mode = |name: &'static str| {
        setting(name, choice_type::CLASS)
            .option("choices", modes.clone())
            .option("choice_translation_domain", "messages")
    };
    let calculation = vec![
        mode("holiday.calculation_mode_vacation").option("help", "holiday.calculation_modes_help"),
        mode("holiday.calculation_mode_sickness"),
        mode("holiday.calculation_mode_sickness_relative"),
        mode("holiday.calculation_mode_other"),
        mode(PUBLIC_HOLIDAY_MODE),
    ];
    vec![
        Section::new("holiday", usual).titled("holiday.settings_section"),
        Section::new("holiday_calculation", calculation)
            .titled("holiday.calculation_modes_section"),
    ]
}

/// `onCarryOver($event)`.
pub(crate) fn carry_over() -> Result<Section, ValidatorError> {
    let never = ("holiday.carry_over.never".to_owned(), CARRY_ALWAYS.into());
    let months = (1..=12).map(|month| {
        let label = format!("holiday.carry_over.month_{month}");
        (label, Value::Int(month))
    });
    let months: PhpArray = std::iter::once(never).chain(months).collect();
    let years = Range::new(RangeOptions {
        min: 2000.into(),
        max: 2100.into(),
        ..RangeOptions::default()
    })?;
    let settings = vec![
        Setting::new(CARRY_FROM, integer_type::CLASS)
            .message(CARRY_FROM)
            .optional()
            .rule(years)
            .option("help", "holiday.carry_over_from_year_help"),
        Setting::new(CARRY_DAYS, integer_type::CLASS)
            .message(CARRY_DAYS)
            .optional()
            .rule(PositiveOrZero::new(ZeroComparisonOptions::default()))
            .option("help", "holiday.carry_over_max_days_help"),
        Setting::new(CARRY_UNTIL, choice_type::CLASS)
            .message(CARRY_UNTIL)
            .default(CARRY_DEFAULT_MONTH)
            .option("choices", months)
            .option("choice_translation_domain", "messages"),
    ];
    Ok(Section::new("holiday_carry_over", settings).titled("holiday.carry_over_section"))
}
