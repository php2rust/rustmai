//! `Entity/SimpleEntry.php` and `Repository/SimpleEntryRepository.php`: an
//! amount that a customer paid for a project.

use kimai_rs::date_time_factory::{in_utc, utc_date};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

const SUM_OF_RECORDS: &str = "SELECT COALESCE(SUM(rate), 0) AS total FROM kimai2_timesheet \
                              WHERE project_id = ? AND billable = 1 AND exported >= ?";
const SUM: &str = "SELECT COALESCE(SUM(amount), 0) AS total FROM kimai2_partial_billing_entry \
                   WHERE project_id = ?";
const ALL: &str = "SELECT id, amount, created_at, comment FROM kimai2_partial_billing_entry \
                   WHERE project_id = ? ORDER BY created_at DESC";
const PROJECT: &str = "SELECT project_id AS total FROM kimai2_partial_billing_entry WHERE id = ?";

fn total(
    database: &RequestDatabase,
    sql: &str,
    parameters: &PhpArray,
) -> Result<Option<Value>, Thrown> {
    let rows = database.rows(sql, parameters)?;
    let row = rows.first();
    Ok(row.and_then(|row| row.get(&Key::from("total")).cloned()))
}

fn amount(database: &RequestDatabase, sql: &str, parameters: &PhpArray) -> Result<f64, Thrown> {
    let total = total(database, sql, parameters)?;
    Ok(total.as_ref().map_or(0.0, to_float))
}

/// The sums of a project.
pub(crate) struct Sums {
    /// The rates of all records that the customer pays for.
    accumulated: f64,
    /// The rates of the exported ones.
    invoiced: f64,
    paid: f64,
}

impl Sums {
    pub(crate) fn load(database: &RequestDatabase, project: i64) -> Result<Self, Thrown> {
        let of_records = |exported: i64| {
            let parameters = php_array![project, exported];
            amount(database, SUM_OF_RECORDS, &parameters)
        };
        Ok(Self {
            accumulated: of_records(0)?,
            invoiced: of_records(1)?,
            paid: amount(database, SUM, &php_array![project])?,
        })
    }

    pub(crate) fn value(&self) -> Value {
        let remaining = self.accumulated - self.invoiced;
        php_array![
            "accumulated" => self.accumulated,
            "invoiced" => self.invoiced,
            "remaining_base" => remaining,
            "simple_entries" => self.paid,
            "final_remaining" => remaining - self.paid,
        ]
        .into()
    }
}

/// `findBy(['project' => $project], ['createdAt' => 'DESC'])`.
pub(crate) fn entries(database: &RequestDatabase, project: i64) -> Result<Value, Thrown> {
    let rows = database.rows(ALL, &php_array![project])?.into_iter();
    let entries = rows.map(|row| {
        let value = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let date = utc_date(&text(&value("created_at")).unwrap_or_default())?;
        Ok(Value::from(php_array![
            "id" => value("id"),
            "amount" => to_float(&value("amount")),
            "createdAt" => DateTime::object(date),
            "comment" => value("comment"),
        ]))
    });
    let entries = entries.collect::<Result<Vec<_>, Thrown>>()?;
    Ok(PhpArray::list(entries).into())
}

/// The project of an entry, if the entry exists.
pub(crate) fn project_of(database: &RequestDatabase, id: i64) -> Result<Option<i64>, Thrown> {
    let project = total(database, PROJECT, &php_array![id])?;
    Ok(project.as_ref().map(to_int))
}

pub(crate) fn delete(database: &RequestDatabase, id: i64) -> Result<(), Thrown> {
    let sql = "DELETE FROM kimai2_partial_billing_entry WHERE id = ?";
    database.execute(sql, &php_array![id]).map(drop)
}

/// What a form sends.
pub(crate) struct Sent {
    pub amount: f64,
    pub comment: Value,
    pub date: Option<DateTimeImmutable>,
}

impl Sent {
    /// Changes an entry, which keeps its date if the form has none.
    pub(crate) fn update(&self, database: &RequestDatabase, id: i64) -> Result<(), Thrown> {
        let date = self.date.as_ref().map(in_utc).transpose()?;
        let sql = "UPDATE kimai2_partial_billing_entry \
                   SET amount = ?, comment = ?, created_at = COALESCE(?, created_at) WHERE id = ?";
        let parameters = php_array![
            self.amount,
            self.comment.clone(),
            date.unwrap_or_default(),
            id
        ];
        database.execute(sql, &parameters).map(drop)
    }

    pub(crate) fn insert(&self, database: &RequestDatabase, project: i64) -> Result<(), Thrown> {
        let now = DateTimeImmutable::now();
        let date = in_utc(self.date.as_ref().unwrap_or(&now))?;
        let sql = "INSERT INTO kimai2_partial_billing_entry \
                   (project_id, amount, comment, created_at) VALUES (?, ?, ?, ?)";
        let parameters = php_array![project, self.amount, self.comment.clone(), date];
        database.execute(sql, &parameters).map(drop)
    }
}
