//! `src/Form/Type/DateRangeType.php` and `src/Form/Model/DateRange.php`: two
//! dates in one text field.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::intl_format::{Calendar, IntlDateFormatter};
use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::data_transformer_interface::DataTransformerInterface as _;
use symfony_form::exception::Error;
use symfony_form::extension::core::data_transformer::DateTimeToLocalizedStringTransformer;
use symfony_form::extension::core::types::text_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;

use super::{FormContext, define, is_on, merge_attributes, set_defaults, text_option};
use crate::date_time_factory::{
    DateTimeFactory, end_of_day, end_of_month, modify, start_of_day, start_of_month,
};
use crate::{format, locales};

/// `DateRangeType::class`.
pub const DATE_RANGE_TYPE: &str = "App\\Form\\Type\\DateRangeType";

/// `DateRangeType::DATE_SPACER`.
const SEPARATOR: &str = " - ";

/// The format that a link can have, for each locale of the user.
const LINK_FORMAT: &str = "yyyy-MM-dd";

/// `DateRange`: from the start of a day to the end of a day.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DateRange {
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
}

impl PhpObject for DateRange {
    fn class(&self) -> &'static str {
        "App\\Form\\Model\\DateRange"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }
}

impl DateRange {
    /// The range in the data of a form.
    pub fn of(value: &Value) -> Option<Self> {
        let Value::Object(object) = value else {
            return None;
        };
        object.downcast_ref::<Self>().cloned()
    }
}

/// `formatQueryString($begin, $end)`: a range as a link has it.
pub fn link_text(begin: &DateTimeImmutable, end: &DateTimeImmutable) -> String {
    let (begin, end) = (begin.format("Y-m-d"), end.format("Y-m-d"));
    format!("{begin}{SEPARATOR}{end}")
}

/// The transformer for the dates in a format.
fn dates(timezone: &str, pattern: &str) -> Result<DateTimeToLocalizedStringTransformer, Error> {
    DateTimeToLocalizedStringTransformer::new(
        Some(timezone),
        Some(timezone),
        Some(IntlDateFormatter::MEDIUM),
        Some(IntlDateFormatter::MEDIUM),
        Some(Calendar::Type(IntlDateFormatter::GREGORIAN)),
        Some(pattern),
    )
}

/// The expression for two dates in a format.
fn expression(pattern: &str) -> Result<Pcre, Error> {
    let expression = format::regular_expression(&format!("{pattern}{SEPARATOR}{pattern}"));
    Pcre::new(expression.as_bytes())
        .map_err(|error| Thrown::new("LogicException", error.to_string(), 0).into())
}

/// Reads and writes the text of a range.
struct RangeText {
    locale: String,
    timezone: String,
    /// The format of the user.
    pattern: String,
    allows_empty: bool,
}

impl RangeText {
    /// The text of a range.
    fn write(&self, value: &Value) -> Result<Value, Error> {
        let Some(DateRange {
            begin: Some(begin),
            end,
        }) = DateRange::of(value)
        else {
            return Ok(Value::from(""));
        };
        let formatter = format::date_formatter(&self.locale, &self.timezone, &self.pattern)?;
        let text = |date| {
            let text = formatter.format_datetime(date);
            text.map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
        };
        let mut display = text(&begin)?;
        if let Some(end) = end {
            display.push_str(SEPARATOR);
            display.push_str(&text(&end)?);
        }
        Ok(Value::from(display))
    }

    /// A date in the format of the user or of a link.
    fn read_date(&self, text: &str) -> Result<DateTimeImmutable, Error> {
        let text = Value::from(text);
        let date = dates(&self.timezone, &self.pattern)?
            .reverse_transform(&text)
            .or_else(|_| dates(&self.timezone, LINK_FORMAT)?.reverse_transform(&text))?;
        date_of(&date).ok_or_else(|| Error::transformation_failed("Invalid date given"))
    }

    /// The range of a text.
    fn read(&self, value: &Value) -> Result<Value, Error> {
        if !value.is_truthy() && self.allows_empty {
            return Ok(Value::new_object(DateRange::default()));
        }
        let Value::String(text) = value else {
            return Err(Error::transformation_failed("Date range missing"));
        };
        let is_match = |pattern: &str| -> Result<bool, Error> {
            let result = expression(pattern)?.is_match(text);
            result.map_err(|error| Thrown::new("LogicException", error.to_string(), 0).into())
        };
        let invalid = || Error::transformation_failed("Invalid date range given");
        if !is_match(&self.pattern)? && !is_match(LINK_FORMAT)? {
            return Err(invalid());
        }
        let text = text.to_string_lossy();
        let [begin, end] = text.split(SEPARATOR).collect::<Vec<_>>()[..] else {
            return Err(invalid());
        };
        let range = DateRange {
            begin: Some(start_of_day(&self.read_date(begin)?)?),
            end: Some(end_of_day(&self.read_date(end)?)?),
        };
        if range.begin > range.end {
            let message = "Begin date must be before end date";
            return Err(Error::transformation_failed(message));
        }
        Ok(Value::new_object(range))
    }
}

/// The date at the start of the quarter.
fn start_of_quarter(month: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    let number: i64 = month.format("n").parse().unwrap_or(1);
    modify(month, &format!("-{} months", (number - 1) % 3))
}

/// The menu next to the field: ranges by the names of their texts.
#[derive(Default)]
struct Presets(PhpArray);

impl Presets {
    fn add(&mut self, name: &str, begin: DateTimeImmutable, end: DateTimeImmutable) {
        let range = PhpArray::list([DateTime::object(begin), DateTime::object(end)]);
        self.0.insert(name, Value::Array(range));
    }

    /// An empty range is a line between two groups.
    fn add_divider(&mut self, name: &str) {
        self.0.insert(name, Value::Array(PhpArray::new()));
    }
}

/// The ranges of the menu for the user.
fn presets(factory: &DateTimeFactory, locale: &str) -> Result<PhpArray, Thrown> {
    let mut ranges = Presets::default();
    let all_time = PhpArray::list([Value::Null, Value::Null]);
    ranges
        .0
        .insert("daterangepicker.allTime", Value::Array(all_time));

    let (today, last_week) = (factory.date("00:00:00")?, factory.date("-1 week")?);
    let end_of_today = factory.date("23:59:59")?;
    ranges.add("daterangepicker.today", today.clone(), end_of_today.clone());
    ranges.add(
        "daterangepicker.yesterday",
        factory.date("-1 day 00:00:00")?,
        factory.date("-1 day 23:59:59")?,
    );
    for (name, day) in [
        ("daterangepicker.thisWeek", &today),
        ("daterangepicker.lastWeek", &last_week),
    ] {
        ranges.add(name, factory.start_of_week(day)?, factory.end_of_week(day)?);
    }
    ranges.add(
        "daterangepicker.thisYearUntilNow",
        factory.start_of_year()?,
        end_of_today,
    );
    ranges.add_divider("divider1");

    let this_month = start_of_month(&today)?;
    let mut month = this_month.clone();
    for _ in 0..4 {
        let name = format::month_and_year(locale, &month)?;
        ranges.add(&name, month.clone(), end_of_month(&month)?);
        month = modify(&month, "-1 month")?;
    }
    ranges.add_divider("divider2");

    let mut quarter = start_of_quarter(&this_month)?;
    for _ in 0..4 {
        let name = format::quarter_and_year(locale, &quarter)?;
        let last_month = modify(&quarter, "+2 months")?;
        ranges.add(&name, quarter.clone(), end_of_month(&last_month)?);
        quarter = modify(&quarter, "-3 months")?;
    }
    ranges.add_divider("divider3");

    let this_year: i64 = this_month.format("Y").parse().unwrap_or_default();
    for year in (this_year - 2..=this_year).rev() {
        let range = [format!("{year}-01-01"), format!("{year}-12-31")];
        let range = PhpArray::list(range.map(Value::from));
        ranges.0.insert(Key::Int(year), Value::Array(range));
    }
    Ok(ranges.0)
}

/// `DateRangeType`.
pub struct DateRangeType {
    context: Arc<FormContext>,
    /// The format of the user for forms.
    pattern: String,
}

impl DateRangeType {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self {
            context: Arc::clone(context),
            pattern: format::for_form(locales::date_format(&context.locale)),
        }
    }
}

impl FormTypeInterface for DateRangeType {
    fn class(&self) -> &'static str {
        DATE_RANGE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(text_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let pattern = format::html_pattern(&self.pattern);
        let attributes = php_array!["pattern" => format!("{pattern}{SEPARATOR}{pattern}")];
        set_defaults(
            resolver,
            [("label", "daterange".into()), ("attr", attributes.into())],
        )?;
        let timezone = self.context.timezone.as_str();
        define(resolver, "timezone", &["string"], timezone)?;
        define(resolver, "allow_empty", &["bool"], true)?;
        define(resolver, "with_presets", &["bool"], true)
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let text = Arc::new(RangeText {
            locale: self.context.locale.clone(),
            timezone: text_option(options, "timezone"),
            pattern: self.pattern.clone(),
            allows_empty: is_on(options, "allow_empty"),
        });
        let writer = Arc::clone(&text);
        let transformer = CallbackTransformer::new(
            move |range| writer.write(range),
            move |value| text.read(value),
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        if is_on(options, "with_presets") {
            let ranges = presets(&self.context.dates, &self.context.locale)?;
            view.set_var("ranges", Value::Array(ranges));
            view.set_var("rangeFormat", Value::from(self.pattern.as_str()));
        }
        merge_attributes(view, [("data-separator", Value::from(SEPARATOR))]);
        Ok(())
    }

    fn get_block_prefix(&self) -> String {
        "daterange".to_owned()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
