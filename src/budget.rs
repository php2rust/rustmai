//! `src/Model/BudgetStatistic.php`, `src/Model/BudgetStatisticModel.php` and
//! the queries of `src/Customer/CustomerStatisticService.php` and its
//! counterparts: what the records of an entity use of its budget.

use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

use crate::date_time_factory::{end_of_month, start_of_month};
use crate::doctrine::RequestDatabase;
use crate::twig::object::view_object;

/// An entity that can have a budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Activity,
    Project,
    Customer,
}

impl Owner {
    /// The field of the form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Activity => "activity",
            Self::Project => "project",
            Self::Customer => "customer",
        }
    }

    /// The records of an entity.
    const fn condition(self) -> &'static str {
        match self {
            Self::Activity => "t.activity_id = ?",
            Self::Project => "t.project_id = ?",
            Self::Customer => "p.customer_id = ?",
        }
    }
}

/// `BudgetStatistic`: what records add up to.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Statistic {
    /// The number of the records.
    pub counter: i64,
    /// The seconds of the records.
    pub duration: i64,
    pub duration_billable: i64,
    pub rate: f64,
    pub rate_billable: f64,
    pub internal_rate: f64,
}

/// A date as the database has it.
fn in_utc(date: &DateTimeImmutable) -> Result<Value, Thrown> {
    let utc = DateTimeZone::new("UTC");
    let utc = utc.map_err(|error| php2rs_compatibility_tools::date::object::thrown(&error))?;
    Ok(Value::from(date.set_timezone(&utc).format("Y-m-d H:i:s")))
}

impl Statistic {
    /// The records of an entity, in all time or in the month of a date. A
    /// record that runs does not count.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load(
        database: &RequestDatabase,
        owner: Owner,
        id: i64,
        month: Option<&DateTimeImmutable>,
    ) -> Result<Self, Thrown> {
        let mut sql = format!(
            "SELECT t.billable, COUNT(t.id) AS counter, COALESCE(SUM(t.duration), 0) AS duration, \
             COALESCE(SUM(t.rate), 0) AS rate, COALESCE(SUM(t.internal_rate), 0) AS internal_rate \
             FROM kimai2_timesheet t INNER JOIN kimai2_projects p ON p.id = t.project_id \
             WHERE {} AND t.end_time IS NOT NULL",
            owner.condition()
        );
        let mut parameters = vec![Value::Int(id)];
        if let Some(date) = month {
            sql.push_str(" AND t.start_time >= ? AND t.start_time <= ?");
            parameters.push(in_utc(&start_of_month(date)?)?);
            parameters.push(in_utc(&end_of_month(date)?)?);
        }
        sql.push_str(" GROUP BY t.billable, t.exported");
        let mut statistic = Self::default();
        for row in database.rows(&sql, &PhpArray::list(parameters))? {
            statistic.add(&row);
        }
        Ok(statistic)
    }

    /// Adds the sums of some records.
    fn add(&mut self, row: &PhpArray) {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let (duration, rate) = (to_int(&field("duration")), to_float(&field("rate")));
        self.counter += to_int(&field("counter"));
        self.duration += duration;
        self.rate += rate;
        self.internal_rate += to_float(&field("internal_rate"));
        if field("billable").is_truthy() {
            self.duration_billable += duration;
            self.rate_billable += rate;
        }
    }

    /// `BudgetStatisticModel` for the templates. The statistic must be that
    /// of the current month for an entity with a budget for each month.
    pub fn value(&self) -> Value {
        view_object(
            "App\\Model\\CustomerBudgetStatisticModel",
            [
                ("getDuration", self.duration.into()),
                ("getDurationBillable", self.duration_billable.into()),
                ("getRate", self.rate.into()),
                ("getRateBillable", self.rate_billable.into()),
                ("getInternalRate", self.internal_rate.into()),
            ],
        )
    }
}
