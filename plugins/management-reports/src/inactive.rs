//! `Service/InactiveCustomersService.php`: the customers without a new record.

use std::cmp::Reverse;

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::ops::{compare, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

const DAY: &str = "Y-m-d";

/// A customer, with the day of the last record and the days since then.
pub(crate) struct Inactive {
    id: i64,
    pub(crate) name: String,
    pub(crate) last: Option<(DateTimeImmutable, i64)>,
}

impl Inactive {
    fn read(row: &PhpArray, today: &DateTimeImmutable) -> Result<Self, Thrown> {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let last = text(&field("last_entry")).map(|day| {
            let last = DateTimeImmutable::new(&day, Some(&today.get_timezone()));
            let last = last.map_err(|error| thrown(&error))?;
            let days = last.diff(today).map_err(|error| thrown(&error))?.days;
            Ok::<_, Thrown>((last, days))
        });
        Ok(Self {
            id: to_int(&field("id")),
            name: text(&field("name")).unwrap_or_default(),
            last: last.transpose()?,
        })
    }

    /// The day of the last record, for a file.
    pub(crate) fn day(&self) -> Option<String> {
        self.last.as_ref().map(|(day, _)| day.format(DAY))
    }

    /// The row as the template reads it.
    pub(crate) fn value(&self) -> PhpArray {
        let (last, days) = match &self.last {
            Some((day, days)) => (DateTime::object(day.clone()), Value::Int(*days)),
            None => (Value::Null, Value::Null),
        };
        php_array!["id" => self.id, "name" => self.name.as_str(), "lastEntry" => last, "days" => days]
    }
}

/// `getRows($today, $inactiveDays)`: the longest time is first, and customers
/// without a record are last.
pub(crate) fn inactive(
    database: &RequestDatabase,
    today: &DateTimeImmutable,
    days: i64,
) -> Result<Vec<Inactive>, Thrown> {
    let last = modify(today, &format!("-{days} days"))?.format(DAY);
    let rows = database.rows(include_str!("inactive.sql"), &php_array![last])?;
    let customers: Result<Vec<_>, Thrown> =
        rows.iter().map(|row| Inactive::read(row, today)).collect();
    let mut customers = customers?;
    let time = |customer: &Inactive| {
        let days = customer.last.as_ref().map(|(_, days)| *days);
        (days.is_none(), Reverse(days))
    };
    customers.sort_by(|a, b| {
        let names = compare(&a.name.as_str().into(), &b.name.as_str().into());
        time(a).cmp(&time(b)).then(names)
    });
    Ok(customers)
}
