//! `src/WorkingTime/Model/YearPerUserSummary.php` and `YearSummary.php`: the
//! table above the working times of a year. Only plugins add rows to it.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value, php_array};

use crate::date_time_factory::{modify, year_of};
use crate::twig::object::view_object;

/// `MonthSummary`: seconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonthSummary {
    pub expected: i64,
    pub actual: i64,
}

/// `YearSummary`: a row of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YearSummary {
    /// A translation key.
    pub title: String,
    /// From January to December.
    pub months: [MonthSummary; 12],
}

impl YearSummary {
    fn total(&self) -> MonthSummary {
        MonthSummary {
            expected: self.months.iter().map(|month| month.expected).sum(),
            actual: self.months.iter().map(|month| month.actual).sum(),
        }
    }

    fn value(&self, year: &DateTimeImmutable) -> Result<Value, Thrown> {
        let mut date = year_of(year)?[0].clone();
        let mut months = Vec::new();
        for month in &self.months {
            let next = modify(&date, "+1 month")?;
            months.push(view_object(
                "App\\WorkingTime\\Model\\MonthSummary",
                [
                    ("getMonth", DateTime::object(date)),
                    ("getExpectedTime", month.expected.into()),
                    ("getActualTime", month.actual.into()),
                ],
            ));
            date = next;
        }
        let total = self.total();
        Ok(view_object(
            "App\\WorkingTime\\Model\\YearSummary",
            [
                ("getTitle", self.title.as_str().into()),
                ("getMonths", PhpArray::list(months).into()),
                ("getExpectedTime", total.expected.into()),
                ("getActualTime", total.actual.into()),
            ],
        ))
    }
}

/// `YearPerUserSummary`.
#[derive(Debug)]
struct Summaries {
    rows: Vec<Value>,
    getters: PhpArray,
}

impl PhpObject for Summaries {
    fn class(&self) -> &'static str {
        "App\\WorkingTime\\Model\\YearPerUserSummary"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        ["Countable", "IteratorAggregate", "Traversable"].contains(&class)
    }

    fn traverse(&self) -> Option<Result<Vec<(Value, Value)>, Thrown>> {
        let rows = self.rows.iter().cloned();
        Some(Ok((0..).map(Value::Int).zip(rows).collect()))
    }

    fn php_count(&self) -> Option<Result<i64, Thrown>> {
        Some(Ok(i64::try_from(self.rows.len()).unwrap_or(i64::MAX)))
    }

    fn methods(&self) -> Vec<String> {
        ["getExpectedTime", "getActualTime"]
            .map(str::to_owned)
            .into()
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        self.getters.get(&Key::from(name)).cloned().map(Ok)
    }
}

/// The object for the template.
///
/// # Errors
///
/// The year has no months.
pub fn value(rows: &[YearSummary], year: &DateTimeImmutable) -> Result<Value, Thrown> {
    let totals: Vec<_> = rows.iter().map(YearSummary::total).collect();
    let expected = totals.iter().map(|total| total.expected).sum::<i64>();
    let actual = totals.iter().map(|total| total.actual).sum::<i64>();
    let rows = rows.iter().map(|row| row.value(year));
    Ok(Value::new_object(Summaries {
        rows: rows.collect::<Result<_, _>>()?,
        getters: php_array!["getExpectedTime" => expected, "getActualTime" => actual],
    }))
}
