//! `src/Form/Type/WeekPickerType.php`, `src/Form/Type/MonthPickerType.php` and
//! `src/Form/Type/YearPickerType.php`: a period, with buttons for the one
//! before and after it.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::date_type;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;

use super::{FormContext, option, set_defaults};
use crate::date_time_factory::{DateTimeFactory, modify};

/// `WeekPickerType::class`.
pub const WEEK_PICKER_TYPE: &str = "App\\Form\\Type\\WeekPickerType";
/// `MonthPickerType::class`.
pub const MONTH_PICKER_TYPE: &str = "App\\Form\\Type\\MonthPickerType";
/// `YearPickerType::class`.
pub const YEAR_PICKER_TYPE: &str = "App\\Form\\Type\\YearPickerType";

/// The most periods in the menus.
const MOST_WEEKS: usize = 105;
const MOST_MONTHS: usize = 35;
const YEARS: i64 = 6;

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    let kinds = [Kind::Week, Kind::Month, Kind::Year];
    let types = kinds.map(|kind| -> FormTypeRef {
        Arc::new(PeriodPickerType {
            kind,
            context: Arc::clone(context),
        })
    });
    types.into()
}

/// The length of the period.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Week,
    Month,
    Year,
}

struct PeriodPickerType {
    kind: Kind,
    context: Arc<FormContext>,
}

/// `$date->setDate($year, $month, $day)`.
fn set_date(
    date: &DateTimeImmutable,
    (year, month, day): (i64, i64, i64),
) -> Result<DateTimeImmutable, Thrown> {
    let changed = date.set_date(year, month, day);
    changed.map_err(|error| thrown(&error))
}

/// A part of a date as a number.
fn part(date: &DateTimeImmutable, format: &str) -> i64 {
    date.format(format).parse().unwrap_or_default()
}

/// The day, or for a Sunday the next day: a week of ISO 8601 starts on a
/// Monday.
fn in_week(date: DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    if date.format("N") == "7" {
        modify(&date, "+1 day")
    } else {
        Ok(date)
    }
}

/// The dates of a menu: from `start` back to the first day of the year that
/// is `years` before.
fn dates_before(
    start: DateTimeImmutable,
    years: i64,
    step: &str,
    most: usize,
) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let first = modify(&start, &format!("-{years} year"))?;
    let first = set_date(&first, (part(&first, "Y"), 1, 1))?;
    let mut dates = Vec::new();
    let mut date = start;
    while dates.len() < most && first <= date {
        let before = modify(&date, step)?;
        dates.push(date);
        date = before;
    }
    Ok(dates)
}

impl Kind {
    /// The names of the variables of a view: the period, and the ones before
    /// and after it.
    const fn variables(self) -> [&'static str; 3] {
        match self {
            Self::Week => ["week", "previousWeek", "nextWeek"],
            Self::Month => ["month", "previousMonth", "nextMonth"],
            Self::Year => ["year", "previousYear", "nextYear"],
        }
    }

    /// The menu for a date and the first date of the page.
    fn range(
        self,
        dates: &DateTimeFactory,
        date: &DateTimeImmutable,
        start: DateTimeImmutable,
    ) -> Result<Vec<DateTimeImmutable>, Thrown> {
        match self {
            Self::Week => dates_before(in_week(start)?, 1, "- 1 week", MOST_WEEKS),
            Self::Month => {
                let first = set_date(&start, (part(&start, "Y"), part(&start, "n"), 1))?;
                dates_before(first, 2, "- 1 month", MOST_MONTHS)
            }
            Self::Year => {
                let now = dates.date("now")?;
                let day = (part(&now, "Y"), part(date, "n"), part(date, "j"));
                let now = set_date(&now, day)?;
                let years = (0..YEARS).map(|years| modify(&now, &format!("-{years} year")));
                years.collect()
            }
        }
    }
}

impl FormTypeInterface for PeriodPickerType {
    fn class(&self) -> &'static str {
        match self.kind {
            Kind::Week => WEEK_PICKER_TYPE,
            Kind::Month => MONTH_PICKER_TYPE,
            Kind::Year => YEAR_PICKER_TYPE,
        }
    }

    fn get_parent(&self) -> Option<String> {
        Some(date_type::CLASS.to_owned())
    }

    fn get_block_prefix(&self) -> String {
        let name = self.kind.variables()[0];
        format!("{name}picker")
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let now = DateTime::object(self.context.dates.date("now")?);
        set_defaults(
            resolver,
            [
                ("widget", "single_text".into()),
                ("html5", false.into()),
                ("format", date_type::HTML5_FORMAT.into()),
                ("start_date", now.into()),
            ],
        )
    }

    fn build_view(
        &self,
        view: &FormViewRef,
        form: &FormRef,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let start = option(options, "start_date");
        let start = date_of(&start);
        let start = start.ok_or_else(|| {
            let message = "Start date needs to be a DateTime object";
            Thrown::new("InvalidArgumentException", message, 0)
        })?;
        let mut date = date_of(&form.get_data()?).unwrap_or_else(|| start.clone());
        let range = self.kind.range(&self.context.dates, &date, start)?;
        if matches!(self.kind, Kind::Week) {
            date = in_week(date)?;
            view.set_var("weekNumber", date.format("W").into());
        }
        let [name, previous, next] = self.kind.variables();
        let other = |step: &str| Ok::<_, Thrown>(DateTime::object(modify(&date, step)?));
        view.set_var(previous, other(&format!("-1 {name}"))?);
        view.set_var(next, other(&format!("+1 {name}"))?);
        view.set_var(
            "range",
            PhpArray::list(range.into_iter().map(DateTime::object)).into(),
        );
        view.set_var(name, DateTime::object(date));
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
