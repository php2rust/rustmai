//! `src/Model/DailyStatistic.php`, `src/Model/MonthlyStatistic.php` and
//! `src/Model/Statistic/StatisticDate.php`: the time and the amounts of a user
//! for each day or month.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value, php_array};

use crate::date_time_factory::{modify, start_of_day};
use crate::doctrine::entity::text;

/// What one date stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Day,
    Month,
}

impl Unit {
    /// The format of the key of a date.
    const fn format(self) -> &'static str {
        match self {
            Self::Day => "Y-m-d",
            Self::Month => "Y-m",
        }
    }
}

/// The time and the amounts of some records.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Amounts {
    pub duration: i64,
    pub rate: f64,
    pub internal_rate: f64,
}

impl Amounts {
    pub fn add(&mut self, other: Self) {
        self.duration += other.duration;
        self.rate += other.rate;
        self.internal_rate += other.internal_rate;
    }
}

/// `StatisticDate`: a day or a month.
#[derive(Debug, Clone)]
pub struct StatisticDate {
    pub date: DateTimeImmutable,
    pub total: Amounts,
    /// Only the records that customers pay for.
    pub billable: Amounts,
}

impl StatisticDate {
    fn value(&self) -> Value {
        let (total, billable) = (self.total, self.billable);
        php_array![
            "date" => DateTime::object(self.date.clone()),
            "value" => total.duration,
            "duration" => total.duration,
            "totalDuration" => total.duration,
            "rate" => total.rate,
            "totalRate" => total.rate,
            "internalRate" => total.internal_rate,
            "totalInternalRate" => total.internal_rate,
            "billableDuration" => billable.duration,
            "billableRate" => billable.rate,
        ]
        .into()
    }
}

/// `DailyStatistic` or `MonthlyStatistic`.
#[derive(Debug, Clone)]
pub struct Statistic {
    unit: Unit,
    /// The user for the template.
    user: Value,
    pub dates: Vec<StatisticDate>,
}

impl Statistic {
    /// The dates of a period, without any time.
    ///
    /// # Errors
    ///
    /// A date is out of range.
    pub fn new(
        unit: Unit,
        begin: &DateTimeImmutable,
        end: &DateTimeImmutable,
        user: Value,
    ) -> Result<Self, Thrown> {
        let first_of_month = |date: &DateTimeImmutable| {
            let part = |format| date.format(format).parse().unwrap_or_default();
            let first = date.set_date(part("Y"), part("n"), 1);
            start_of_day(&first.map_err(|error| thrown(&error))?)
        };
        // The two dates of a period can have different time zones.
        let (mut date, end, step) = match unit {
            Unit::Day => (start_of_day(begin)?, end.clone(), "+1 day"),
            Unit::Month => (first_of_month(begin)?, first_of_month(end)?, "+1 month"),
        };
        let mut dates = Vec::new();
        while date < end || (unit == Unit::Month && date == end) {
            let next = modify(&date, step)?;
            dates.push(StatisticDate {
                date,
                total: Amounts::default(),
                billable: Amounts::default(),
            });
            date = next;
        }
        Ok(Self { unit, user, dates })
    }

    /// `getDayByReportDate($key)` or `getMonth($year, $month)`. A record can
    /// have a date that is not in the period, because of its time zone.
    pub fn at(&mut self, key: &str) -> Option<&mut StatisticDate> {
        let format = self.unit.format();
        let mut dates = self.dates.iter_mut();
        dates.find(|entry| entry.date.format(format) == key)
    }

    /// Adds the dates of another statistic of the same period, and returns what
    /// it added. Days can be added to months.
    pub fn add(&mut self, other: &Self) -> Vec<Amounts> {
        let mut added = Vec::new();
        if self.unit == other.unit {
            for (date, other) in self.dates.iter_mut().zip(&other.dates) {
                date.total.add(other.total);
                added.push(other.total);
            }
            return added;
        }
        let format = self.unit.format();
        for other in &other.dates {
            if let Some(date) = self.at(&other.date.format(format)) {
                date.total.add(other.total);
                added.push(other.total);
            }
        }
        added
    }

    /// `getYears()`.
    fn years(&self) -> Vec<String> {
        let mut years: Vec<_> = self
            .dates
            .iter()
            .map(|entry| entry.date.format("Y"))
            .collect();
        years.dedup();
        years
    }

    /// `getYear($year)`: its months by their numbers, or `null`.
    fn year(&self, year: &str) -> Value {
        let dates = self.dates.iter();
        let months = dates.filter(|entry| entry.date.format("Y") == year);
        let months = months.map(|entry| {
            let number = entry.date.format("n").parse().unwrap_or_default();
            (Key::Int(number), entry.value())
        });
        let months: PhpArray = months.collect();
        if months.is_empty() {
            Value::Null
        } else {
            months.into()
        }
    }

    /// The sum of all dates.
    pub fn sum(&self) -> Amounts {
        let mut sum = Amounts::default();
        for date in &self.dates {
            sum.add(date.total);
        }
        sum
    }
}

impl From<Statistic> for Value {
    fn from(statistic: Statistic) -> Self {
        Self::new_object(statistic)
    }
}

/// The methods that the templates call.
const METHODS: [&str; 5] = ["getUser", "getData", "getDateTimes", "getYears", "getYear"];

impl PhpObject for Statistic {
    fn class(&self) -> &'static str {
        match self.unit {
            Unit::Day => "App\\Model\\DailyStatistic",
            Unit::Month => "App\\Model\\MonthlyStatistic",
        }
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        METHODS.map(ToOwned::to_owned).into()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let dates = self.dates.iter();
        Some(Ok(match name {
            "getUser" => self.user.clone(),
            "getData" => PhpArray::list(dates.map(StatisticDate::value)).into(),
            "getDateTimes" => {
                PhpArray::list(dates.map(|entry| DateTime::object(entry.date.clone()))).into()
            }
            "getYears" => PhpArray::list(self.years().into_iter().map(Value::from)).into(),
            "getYear" => {
                let year = arguments.first().and_then(text).unwrap_or_default();
                self.year(&year)
            }
            _ => return None,
        }))
    }
}
