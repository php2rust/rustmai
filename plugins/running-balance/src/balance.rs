//! The calculation of `Controller/RunningBalanceController.php`.

use std::collections::HashMap;

use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, text};
use kimai_rs::doctrine::getters::project_date;
use kimai_rs::reporting::project_details::{MonthlyWork, months};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

/// The values of the chart.
#[derive(Default)]
pub(crate) struct Balance {
    /// The numbers of the months, by years.
    pub years: Vec<(i64, Vec<i64>)>,
    pub days_in_month: Vec<i64>,
    /// The seconds after each month or day.
    pub values: Vec<f64>,
}

impl Balance {
    pub(crate) fn years(&self) -> Value {
        let years = self.years.iter().map(|(year, months)| {
            let months = months.iter().copied().map(Value::Int);
            (Key::Int(*year), PhpArray::list(months).into())
        });
        years.collect::<PhpArray>().into()
    }

    pub(crate) fn days_in_month(&self) -> Value {
        PhpArray::list(self.days_in_month.iter().copied().map(Value::Int)).into()
    }

    pub(crate) fn values(&self) -> Value {
        PhpArray::list(self.values.iter().copied().map(Value::Float)).into()
    }

    fn add_month(&mut self, work: &MonthlyWork) {
        match self.years.last_mut() {
            Some((year, months)) if *year == work.year => months.push(work.month),
            _ => self.years.push((work.year, vec![work.month])),
        }
    }
}

/// The project with the start and the budget that the report needs.
pub(crate) struct Budgeted<'a> {
    project: &'a Object,
    start: DateTimeImmutable,
    /// The seconds for each month.
    budget: f64,
}

impl<'a> Budgeted<'a> {
    /// Nothing if the project has no such budget.
    pub(crate) fn of(project: &'a Object) -> Result<Option<Self>, Thrown> {
        let budget = to_float(&read(project, "timeBudget")?);
        let is_monthly = text(&read(project, "budgetType")?).is_some_and(|kind| kind == "month");
        let start = date_of(&project_date(project, "start")?);
        Ok(start
            .filter(|_| budget > 0.0 && is_monthly)
            .map(|start| Self {
                project,
                start,
                budget,
            }))
    }

    /// The balance after each month.
    pub(crate) fn by_month(
        &self,
        database: &RequestDatabase,
        dates: &DateTimeFactory,
    ) -> Result<Balance, Thrown> {
        let mut balance = Balance::default();
        for work in months(database, self.project, &dates.date("now")?)? {
            balance.add_month(&work);
            let previous = balance.values.last().copied().unwrap_or_default();
            let billable = to_float(&Value::Int(work.billable_duration));
            balance.values.push(previous - self.budget + billable);
        }
        Ok(balance)
    }

    /// The balance after each day until today. The days before the start of the
    /// project have no value of their own, as in the PHP plugin.
    pub(crate) fn by_day(
        &self,
        database: &RequestDatabase,
        dates: &DateTimeFactory,
        has_records: bool,
    ) -> Result<Balance, Thrown> {
        let mut balance = Balance::default();
        let now = dates.date("now")?;
        let durations = if has_records {
            self.durations(database, &now)?
        } else {
            HashMap::new()
        };
        let mut index = 0;
        for work in months(database, self.project, &now)? {
            balance.add_month(&work);
            let month = format!("{}-{:02}", work.year, work.month);
            let days = to_int(&dates.date(&format!("{month}-01"))?.format("t").into());
            balance.days_in_month.push(days);
            for day in 1..=days {
                let name = format!("{month}-{day:02}");
                let day = dates.date(&name)?.get_timestamp();
                if self.start.get_timestamp() > day {
                    balance.values.push(0.0);
                    continue;
                }
                if day > now.get_timestamp() {
                    balance.values.push(0.0);
                    return Ok(balance);
                }
                let previous = usize::checked_sub(index, 1);
                let previous = previous.and_then(|index| balance.values.get(index).copied());
                let share = self.budget / to_float(&Value::Int(days));
                let today = durations.get(&name).copied().unwrap_or_default();
                let value = previous.unwrap_or_default() - share + today;
                match balance.values.get_mut(index) {
                    Some(known) => *known = value,
                    None => balance.values.push(value),
                }
                index += 1;
            }
        }
        Ok(balance)
    }

    /// The seconds of all records for each day.
    fn durations(
        &self,
        database: &RequestDatabase,
        now: &DateTimeImmutable,
    ) -> Result<HashMap<String, f64>, Thrown> {
        let end = date_of(&project_date(self.project, "end")?);
        let end = end.as_ref().unwrap_or(now);
        let rows = database.rows(
            "SELECT DATE(t.date_tz) AS day, COALESCE(SUM(t.duration), 0) AS duration \
             FROM kimai2_timesheet t WHERE t.project_id = ? AND t.date_tz BETWEEN ? AND ? \
             GROUP BY day",
            &php_array![
                id(self.project)?,
                self.start.format("Y-m-d"),
                end.format("Y-m-d")
            ],
        )?;
        let value = |row: &PhpArray, name: &str| row.get(&Key::from(name)).cloned();
        Ok(rows
            .iter()
            .filter_map(|row| {
                let day = text(&value(row, "day")?)?;
                Some((day, to_float(&value(row, "duration")?)))
            })
            .collect())
    }
}
