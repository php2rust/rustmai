//! `src/Validator/Constraints/DateTimeFormat*.php`, `TimeFormat*.php` and
//! `ColorChoices*.php`: the format of a system setting.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_validator::constraint::{Constraint, ConstraintBase};
use symfony_validator::constraint_validator::{ConstraintValidatorInterface, Format, format_value};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use super::DOMAIN;
use crate::doctrine::entity::text;

/// The most characters of the name of a color (`ColorChoices::$maxLength`).
const LONGEST_COLOR_NAME: usize = 20;

/// What a setting must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingFormat {
    /// `DateTimeFormat`: a date that PHP reads.
    Date,
    /// `DateTimeFormat` with a separator: dates with commas.
    Dates,
    /// `TimeFormat`: hours and minutes.
    Time,
    /// `ColorChoices`: colors with commas, each with a name if necessary.
    Colors,
}

/// The constraint for a [`SettingFormat`].
#[derive(Debug, Clone, PartialEq)]
pub struct SettingRule {
    base: ConstraintBase,
    format: SettingFormat,
}

impl SettingRule {
    pub(super) const CLASS: &str = "App\\Validator\\Constraints\\SettingRule";

    pub fn new(format: SettingFormat) -> Self {
        Self {
            base: ConstraintBase::new(None, Value::Null),
            format,
        }
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties.insert("format", format!("{:?}", self.format).into());
        properties
    }
}

symfony_validator::constraint!(SettingRule {});

/// The validators of the constraints.
pub(super) struct SettingValidator;

fn add_violation(context: &mut ExecutionContext, message: &str) -> Result<(), Error> {
    context
        .build_violation(message)?
        .set_translation_domain(DOMAIN)
        .add_violation()
}

/// `validateDateTime($value)`.
fn check_date(context: &mut ExecutionContext, date: &str) -> Result<(), Error> {
    match DateTimeImmutable::new(date, None) {
        Ok(_) => Ok(()),
        Err(_) => add_violation(context, "This value is not a valid datetime."),
    }
}

/// The hours from `00` to `23` and the minutes from `00` to `59`. PHP's `$`
/// also permits a line feed at the end.
fn is_time(time: &str) -> bool {
    let time = time.strip_suffix('\n').unwrap_or(time);
    let Some((hours, minutes)) = time.split_once(':') else {
        return false;
    };
    let is_below = |number: &str, limit: u8| {
        number.len() == 2
            && number.bytes().all(|digit| digit.is_ascii_digit())
            && number.parse::<u8>().is_ok_and(|number| number < limit)
    };
    is_below(hours, 24) && is_below(minutes, 60)
}

/// Six digits after a `#`.
fn is_color(color: &str) -> bool {
    let color = color.strip_suffix('\n').unwrap_or(color);
    color
        .strip_prefix('#')
        .is_some_and(|code| code.len() == 6 && code.bytes().all(|digit| digit.is_ascii_hexdigit()))
}

/// `ColorChoicesValidator`: it stops at the first wrong color.
fn check_colors(context: &mut ExecutionContext, colors: &str) -> Result<(), Error> {
    let quoted = |text: &str| format_value(&text.into(), Format::NONE);
    for color in colors.split(',').filter(|color| !color.trim().is_empty()) {
        let mut parts = color.split('|');
        let name = parts.next().unwrap_or_default();
        let code = parts.next().unwrap_or(name);
        if !is_color(code) {
            let message = "The given value {{ value }} is not a valid hexadecimal color.";
            return context
                .build_violation(message)?
                .set_parameter("{{ value }}", quoted(code))
                .add_violation();
        }
        if matches!(name, "" | "0") || name == code {
            continue;
        }
        let name = name.replace(['-', ' '], "");
        let length = name.chars().count();
        let letters = name.strip_suffix('\n').unwrap_or(&name);
        let is_word =
            !letters.is_empty() && letters.bytes().all(|byte| byte.is_ascii_alphanumeric());
        if length > LONGEST_COLOR_NAME || !is_word {
            let message = "The given value {{ name }} is not a valid color name for {{ color }}. \
                Allowed are {{ max }} alpha-numerical characters, including minus and space.";
            context
                .build_violation(message)?
                .set_parameter("{{ name }}", quoted(&name))
                .set_parameter("{{ color }}", quoted(code))
                .set_parameter("{{ max }}", LONGEST_COLOR_NAME.to_string())
                .set_parameter("{{ count }}", length.to_string())
                .add_violation()?;
        }
    }
    Ok(())
}

impl ConstraintValidatorInterface for SettingValidator {
    fn validate(
        &self,
        value: &Value,
        constraint: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let rule = constraint.downcast_ref::<SettingRule>();
        let (Some(rule), Some(value)) = (rule, text(value)) else {
            return Ok(());
        };
        match rule.format {
            SettingFormat::Date => {
                if value.contains(',') {
                    add_violation(context, "The given value should not contain a comma.")?;
                }
                check_date(context, &value)
            }
            SettingFormat::Dates => value
                .split(',')
                .try_for_each(|date| check_date(context, date)),
            SettingFormat::Time if value.is_empty() || is_time(&value) => Ok(()),
            SettingFormat::Time => add_violation(context, "The given value is not a valid time."),
            SettingFormat::Colors => check_colors(context, &value),
        }
    }
}
