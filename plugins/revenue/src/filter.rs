//! `Model/RevenueFilter.php` and `Model/RevenueQuery.php`.

use kimai_rs::date_time_factory::{end_of_day, start_of_day};
use kimai_rs::doctrine::entity::text;
use kimai_rs::form::date_range::DateRange;
use kimai_rs::form::option;
use kimai_rs::invoice::entity::PAID;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::regex::{Pcre, preg_quote};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use unicode_normalization::UnicodeNormalization as _;

use crate::invoice::{Cents, DAY, cents};
use crate::ledger::PARTIAL;

/// How a filter selects.
pub(crate) const ONLY: &str = "only";
pub(crate) const EXCLUDE: &str = "exclude";

/// `RevenueFilter`: a row of the form.
#[derive(Clone)]
pub(crate) struct Filter {
    /// The term for the description and for the name of the customer.
    pub(crate) term: String,
    pub(crate) term_mode: String,
    /// Who made the invoice.
    pub(crate) user: Option<i64>,
    pub(crate) user_mode: String,
    /// The costs in the currency of the settings.
    pub(crate) costs: Option<Cents>,
}

pub(crate) fn regex_error(error: impl std::error::Error) -> Thrown {
    Thrown::new("LogicException", error.to_string(), 0)
}

impl Filter {
    /// The row in the data of the form.
    pub(crate) fn of(data: &PhpArray) -> Self {
        let value = |name| text(&option(data, name));
        let mode = |name| value(name).unwrap_or_else(|| ONLY.to_owned());
        let term = value("comment").unwrap_or_default();
        let costs = Some(option(data, "costs")).filter(|costs| !costs.is_null());
        Self {
            term: term
                .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
                .to_owned(),
            term_mode: mode("commentMode"),
            user: value("user").and_then(|id| id.parse().ok()),
            user_mode: mode("userMode"),
            costs: costs.map(|costs| cents(to_float(&costs))),
        }
    }

    /// `hasCondition()`: a row can have only costs.
    pub(crate) fn has_condition(&self) -> bool {
        !self.term.is_empty() || self.user.is_some()
    }

    /// `isEmpty()`.
    pub(crate) fn is_empty(&self) -> bool {
        !self.has_condition() && self.costs.is_none()
    }

    /// The expression of `matches($text)`: whole words, and `*` is for any
    /// characters.
    pub(crate) fn pattern(&self) -> Result<Pcre, Thrown> {
        let term: String = self.term.nfc().collect();
        let quoted = String::from_utf8_lossy(&preg_quote(term.as_bytes(), Some(b'/'))).into_owned();
        let replace = |pattern: &str, subject: &str, with: &str| {
            let pattern = Pcre::new(pattern.as_bytes()).map_err(regex_error)?;
            let replaced = pattern.replace(subject.as_bytes(), with.as_bytes());
            let replaced = replaced.map_err(regex_error)?;
            Ok::<_, Thrown>(String::from_utf8_lossy(&replaced).into_owned())
        };
        let any = replace(r"/(\\\*)+/", &quoted, ".*")?;
        let words = replace(r"/\s+/u", &any, r"\s+")?;
        let pattern = format!(r"/(?<![\p{{L}}\p{{N}}]){words}(?![\p{{L}}\p{{N}}])/isu");
        Pcre::new(pattern.as_bytes()).map_err(regex_error)
    }
}

/// `matches($text)`.
pub(crate) fn is_match(pattern: &Pcre, text: &str) -> Result<bool, Thrown> {
    let text: String = text.nfc().collect();
    pattern.is_match(text.as_bytes()).map_err(regex_error)
}

/// `RevenueQuery`.
#[derive(Clone)]
pub(crate) struct Query {
    pub(crate) range: DateRange,
    pub(crate) statuses: Vec<String>,
    /// The rows with their indexes in the form.
    pub(crate) filters: Vec<(Key, Filter)>,
    /// Each month is a period, for the table with the months.
    pub(crate) is_monthly: bool,
}

/// `new DateRange()` with the two days.
fn range(begin: &DateTimeImmutable, end: &DateTimeImmutable) -> Result<DateRange, Thrown> {
    Ok(DateRange {
        begin: Some(start_of_day(begin)?),
        end: Some(end_of_day(end)?),
    })
}

impl Query {
    pub(crate) fn new(begin: &DateTimeImmutable, end: &DateTimeImmutable) -> Result<Self, Thrown> {
        Ok(Self {
            range: range(begin, end)?,
            statuses: [PAID, PARTIAL].map(str::to_owned).into(),
            filters: Vec::new(),
            is_monthly: false,
        })
    }

    /// Takes the data of the form.
    pub(crate) fn apply(&mut self, data: &PhpArray) {
        self.range = DateRange::of(&option(data, "daterange")).unwrap_or_default();
        let statuses = option(data, "status");
        if let Some(statuses) = statuses.as_array() {
            self.statuses = statuses.values().filter_map(text).collect();
        }
        let rows = option(data, "filters");
        let rows = rows.as_array().into_iter().flat_map(PhpArray::iter);
        let rows = rows.filter_map(|(key, row)| Some((key.clone(), Filter::of(row.as_array()?))));
        self.filters = rows.collect();
    }

    /// If one of the statuses is selected.
    pub(crate) fn has(&self, statuses: &[&str]) -> bool {
        let mut selected = self.statuses.iter();
        selected.any(|status| statuses.contains(&status.as_str()))
    }

    /// `getCosts()`.
    pub(crate) fn costs(&self) -> Cents {
        self.filters.iter().filter_map(|(_, row)| row.costs).sum()
    }

    /// `forYear($year, $timezone)`.
    pub(crate) fn of_year(&self, year: i64, zone: &DateTimeZone) -> Result<Self, Thrown> {
        let day = |day: &str| {
            let date = DateTimeImmutable::new(&format!("{year}-{day}"), Some(zone));
            date.map_err(|error| thrown(&error))
        };
        Ok(Self {
            range: range(&day("01-01")?, &day("12-31")?)?,
            is_monthly: true,
            ..self.clone()
        })
    }

    /// `isInRange($date, $query)`: only the days count.
    pub(crate) fn has_day(&self, day: &str) -> bool {
        let bound = |date: &Option<DateTimeImmutable>| date.as_ref().map(|date| date.format(DAY));
        bound(&self.range.begin).is_none_or(|begin| day >= begin.as_str())
            && bound(&self.range.end).is_none_or(|end| day <= end.as_str())
    }

    /// If the range has an instant.
    pub(crate) fn has_instant(&self, date: &DateTimeImmutable) -> bool {
        self.range.begin.as_ref().is_none_or(|begin| date >= begin)
            && self.range.end.as_ref().is_none_or(|end| date <= end)
    }
}

/// The query for the template.
pub(crate) fn value(query: &Query) -> Value {
    let statuses = query
        .statuses
        .iter()
        .map(|status| Value::from(status.as_str()));
    php2rs_compatibility_tools::value::php_array![
        "status" => PhpArray::list(statuses),
        "costs" => crate::invoice::amount(query.costs()),
    ]
    .into()
}
