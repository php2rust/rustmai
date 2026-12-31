//! `Model/SupportReport.php`, `Model/SupportEntry.php` and
//! `Service/SupportHoursRepository.php`: the records that count as support.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::TIMESHEET;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::period::Period;
use crate::settings::{Settings, list, trim};

const HOUR: i64 = 3600;
const MINUTE: i64 = 60;

/// `SupportReport::formatDuration($seconds)`.
fn duration(seconds: i64) -> String {
    format!("{}:{:02}", seconds / HOUR, seconds % HOUR / MINUTE)
}

/// `SupportReport::toHours($seconds)`.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
pub(crate) fn hours(seconds: i64) -> f64 {
    round(seconds as f64 / HOUR as f64, 2)
}

pub(crate) fn count(number: usize) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

/// `SupportEntry`: a record that has ended.
pub(crate) struct Entry {
    pub(crate) date: DateTimeImmutable,
    customer: i64,
    customer_name: String,
    project: String,
    pub(crate) user: String,
    pub(crate) email: Option<String>,
    pub(crate) duration: i64,
    pub(crate) description: String,
}

impl Entry {
    fn read(row: &PhpArray) -> Option<Self> {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let words = |name: &str| text(&field(name)).unwrap_or_default();
        let alias = words("alias");
        let user = Some(trim(&alias)).filter(|alias| !alias.is_empty());
        Some(Self {
            date: date_of(&field("day"))?,
            customer: to_int(&field("customerId")),
            customer_name: words("customerName"),
            project: words("projectName"),
            user: user.map_or_else(|| words("username"), str::to_owned),
            email: text(&field("email")),
            duration: to_int(&field("duration")),
            description: trim(&words("description")).to_owned(),
        })
    }

    fn value(&self) -> Value {
        let value = php_array![
            "date" => DateTime::object(self.date.clone()),
            "projectLabel" => format!("{} [{}]", self.project, self.customer_name),
            "userName" => self.user.as_str(),
            "durationFormatted" => duration(self.duration),
            "description" => self.description.as_str(),
        ];
        value.into()
    }
}

/// The records of a customer.
pub(crate) struct Customer<'a> {
    pub(crate) id: i64,
    pub(crate) name: &'a str,
    pub(crate) entries: Vec<&'a Entry>,
    pub(crate) duration: i64,
}

/// `SupportReport`: the records, by the names of the customers and then by
/// their start.
pub(crate) struct Report {
    entries: Vec<Entry>,
}

impl Report {
    /// `getReport($period)`.
    pub(crate) fn new(
        database: &RequestDatabase,
        settings: &Settings,
        period: &Period,
    ) -> Result<Self, Thrown> {
        if !settings.has_criterion() {
            return Ok(Self {
                entries: Vec::new(),
            });
        }
        let mut builder = database.manager()?.create_query_builder();
        let expr = builder.expr();
        let names = settings.names.iter().map(|name| name.as_str().into());
        let names = PhpArray::list(names);
        let rules = [
            ("projectNames", "p.name", names),
            ("projectIds", "p.id", list(&settings.projects)),
            ("customerIds", "c.id", list(&settings.customers)),
        ];
        let mut support = Vec::new();
        for (name, field, values) in rules {
            if !values.is_empty() {
                support.push(expr.r#in(field, format!(":{name}"))?.into());
                builder.set_parameter(name, values, None);
            }
        }
        let [from, to] = period.days();
        builder
            .select(vec![
                "t.date AS day, t.duration AS duration, t.description AS description".into(),
                "c.id AS customerId, c.name AS customerName, p.name AS projectName".into(),
                "u.alias AS alias, u.username AS username, u.email AS email".into(),
            ])?
            .from(TIMESHEET, "t", None)?
            .join("t.project", "p", None, None, None)?
            .join("p.customer", "c", None, None, None)?
            .join("t.user", "u", None, None, None)?
            .and_where(vec![expr.or_x(support)?.into()])?
            .and_where(vec![expr.eq("u.enabled", ":enabled").into()])?
            .and_where(vec![expr.is_not_null("t.end").into()])?
            .and_where(vec![expr.between("t.date", ":from", ":to")?.into()])?
            .set_parameter("enabled", true, None)
            .set_parameter("from", from, None)
            .set_parameter("to", to, None)
            .order_by("c.name", Some("ASC".into()))?
            .add_order_by("t.begin", Some("ASC".into()))?;
        let rows = run_now(builder.get_query()?.get_array_result())?;
        let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
        let entries = rows.filter_map(Value::as_array).filter_map(Entry::read);
        Ok(Self {
            entries: entries.collect(),
        })
    }

    /// `filter($report, $customers)`: all records if no customer is selected.
    pub(crate) fn only(mut self, customers: &[i64]) -> Self {
        if !customers.is_empty() {
            self.entries
                .retain(|entry| customers.contains(&entry.customer));
        }
        self
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn duration(&self) -> i64 {
        self.entries.iter().map(|entry| entry.duration).sum()
    }

    /// `getCustomers()`.
    pub(crate) fn customers(&self) -> Vec<Customer<'_>> {
        let mut customers: Vec<Customer<'_>> = Vec::new();
        for entry in &self.entries {
            let known = customers
                .iter_mut()
                .find(|customer| customer.id == entry.customer);
            if let Some(customer) = known {
                customer.entries.push(entry);
                customer.duration += entry.duration;
            } else {
                customers.push(Customer {
                    id: entry.customer,
                    name: &entry.customer_name,
                    entries: vec![entry],
                    duration: entry.duration,
                });
            }
        }
        customers
    }

    /// `getCustomersByDuration()`: the largest number first.
    pub(crate) fn largest_customers(&self) -> Vec<Customer<'_>> {
        let mut customers = self.customers();
        customers.sort_by_key(|customer| std::cmp::Reverse(customer.duration));
        customers
    }

    /// The names of the users.
    fn users(&self) -> usize {
        let mut names: Vec<_> = self.entries.iter().map(|entry| &entry.user).collect();
        names.sort_unstable();
        names.dedup();
        names.len()
    }

    /// Some of the records as the template reads them.
    pub(crate) fn page(&self, first: usize, size: usize) -> PhpArray {
        let entries = self.entries.iter().skip(first).take(size);
        PhpArray::list(entries.map(Entry::value))
    }

    /// The report as the template reads it.
    pub(crate) fn value(&self) -> PhpArray {
        let customers = self.largest_customers();
        let rows = customers.iter().map(|customer| {
            // The template only counts the records.
            let entries = PhpArray::list(customer.entries.iter().map(|_| Value::Null));
            let row = php_array![
                "name" => customer.name,
                "entries" => entries,
                "durationFormatted" => duration(customer.duration),
            ];
            row.into()
        });
        php_array![
            "empty" => self.entries.is_empty(),
            "durationFormatted" => duration(self.duration()),
            "entryCount" => count(self.entries.len()),
            "customerCount" => count(customers.len()),
            "userCount" => count(self.users()),
            "customersByDuration" => PhpArray::list(rows),
        ]
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{duration, hours};

    /// Answers of PHP.
    #[rstest]
    #[case::nothing(0, "0:00", 0.0)]
    #[case::seconds(59, "0:00", 0.02)]
    #[case::minutes(5_430, "1:30", 1.51)]
    #[case::more_than_a_day(360_060, "100:01", 100.02)]
    fn shows_a_duration(#[case] seconds: i64, #[case] text: &str, #[case] number: f64) {
        assert_eq!((duration(seconds).as_str(), hours(seconds)), (text, number));
    }
}
