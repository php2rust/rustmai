//! `src/Model/BudgetStatistic.php`, `src/Model/BudgetStatisticModel.php` and
//! the queries of `src/Customer/CustomerStatisticService.php` and its
//! counterparts: what the records of an entity use of its budget.

use std::collections::BTreeMap;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};

use crate::date_time_factory::{end_of_month, in_utc, start_of_month};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, read};
use crate::doctrine::getters::is_monthly_budget;
use crate::plugin::plugins;
use crate::repository::project_report::Period;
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

    /// The column with the owner of a record.
    const fn column(self) -> &'static str {
        match self {
            Self::Activity => "t.activity_id",
            Self::Project => "t.project_id",
            Self::Customer => "p.customer_id",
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
    /// Of the billable records, those that are exported.
    pub duration_exported: i64,
    pub rate_exported: f64,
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
        let dates = match month {
            Some(date) => (Some(start_of_month(date)?), Some(end_of_month(date)?)),
            None => (None, None),
        };
        let mut found = Self::load_all(database, owner, &[id], &dates)?;
        Ok(found.remove(&id).unwrap_or_default())
    }

    /// `getBudgetStatistic($projects, $begin, $end)`: the records of each
    /// entity that begin between two dates.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load_all(
        database: &RequestDatabase,
        owner: Owner,
        ids: &[i64],
        dates: &(Option<DateTimeImmutable>, Option<DateTimeImmutable>),
    ) -> Result<BTreeMap<i64, Self>, Thrown> {
        Self::load_days(database, owner, ids, dates, &Period::default())
    }

    /// The same for the records of some days.
    fn load_days(
        database: &RequestDatabase,
        owner: Owner,
        ids: &[i64],
        (begin, end): &(Option<DateTimeImmutable>, Option<DateTimeImmutable>),
        days: &Period,
    ) -> Result<BTreeMap<i64, Self>, Thrown> {
        let mut statistics: BTreeMap<_, _> = ids.iter().map(|id| (*id, Self::default())).collect();
        if ids.is_empty() {
            return Ok(statistics);
        }
        let column = owner.column();
        let mut sql = format!(
            "SELECT {column} AS id, t.billable, t.exported, COUNT(t.id) AS counter, \
             COALESCE(SUM(t.duration), 0) AS duration, COALESCE(SUM(t.rate), 0) AS rate, \
             COALESCE(SUM(t.internal_rate), 0) AS internal_rate \
             FROM kimai2_timesheet t INNER JOIN kimai2_projects p ON p.id = t.project_id \
             WHERE {column} IN (?{}) AND t.end_time IS NOT NULL",
            ", ?".repeat(ids.len() - 1)
        );
        let mut parameters: Vec<_> = ids.iter().copied().map(Value::Int).collect();
        for (date, condition) in [
            (begin, " AND t.start_time >= ?"),
            (end, " AND t.start_time <= ?"),
        ] {
            if let Some(date) = date {
                sql.push_str(condition);
                parameters.push(in_utc(date)?);
            }
        }
        for (day, condition) in [
            (&days.first, " AND t.date_tz >= ?"),
            (&days.last, " AND t.date_tz <= ?"),
        ] {
            if let Some(day) = day {
                sql.push_str(condition);
                parameters.push(day.as_str().into());
            }
        }
        sql.push_str(" GROUP BY id, t.billable, t.exported");
        for row in database.rows(&sql, &PhpArray::list(parameters))? {
            let id = row.get(&Key::from("id")).map_or(0, to_int);
            if let Some(statistic) = statistics.get_mut(&id) {
                statistic.add(&row);
            }
        }
        for plugin in plugins() {
            let dates = (begin.as_ref(), end.as_ref());
            plugin.change_statistics(database, owner, dates, &mut statistics)?;
        }
        Ok(statistics)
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
            if field("exported").is_truthy() {
                self.duration_exported += duration;
                self.rate_exported += rate;
            }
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

/// `BudgetStatisticModel`: an entity with what its records use of its budget.
#[derive(Debug, Clone)]
pub struct Budget {
    pub entity: Object,
    /// The records of a period.
    pub period: Option<Statistic>,
    /// All records.
    pub total: Option<Statistic>,
}

impl Budget {
    /// `getBudgetStatisticModelForProjects($projects, $today)` and the same for
    /// activities: the budget of this month, or that of the time until now.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load_all(
        database: &RequestDatabase,
        owner: Owner,
        entities: &[Object],
        today: &DateTimeImmutable,
    ) -> Result<Vec<(i64, Self)>, Thrown> {
        Self::load_days(database, owner, entities, today, &Period::default())
    }

    /// The same for the records of some days.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load_days(
        database: &RequestDatabase,
        owner: Owner,
        entities: &[Object],
        today: &DateTimeImmutable,
        days: &Period,
    ) -> Result<Vec<(i64, Self)>, Thrown> {
        let mut budgets = Vec::new();
        let (mut all, mut monthly, mut unlimited) = (Vec::new(), Vec::new(), Vec::new());
        for entity in entities {
            let id = id(entity)?;
            all.push(id);
            if is_monthly_budget(entity)? {
                monthly.push(id);
            } else {
                unlimited.push(id);
            }
            budgets.push((
                id,
                Self {
                    entity: entity.clone(),
                    period: None,
                    total: None,
                },
            ));
        }
        let load = |ids: &[i64], dates| Statistic::load_days(database, owner, ids, &dates, days);
        let totals = load(&all, (None, None))?;
        let month = (Some(start_of_month(today)?), Some(end_of_month(today)?));
        let mut periods = load(&monthly, month)?;
        periods.extend(load(&unlimited, (None, Some(today.clone())))?);
        for (id, budget) in &mut budgets {
            budget.total = totals.get(id).copied();
            budget.period = periods.get(id).copied();
        }
        Ok(budgets)
    }

    /// The time and the money that is still open after some records, for an
    /// entity with such a budget.
    ///
    /// # Errors
    ///
    /// The entity has no budget.
    pub fn open(&self, used: Option<Statistic>) -> Result<(Option<i64>, Option<f64>), Thrown> {
        let used = used.unwrap_or_default();
        let time = to_int(&read(&self.entity, "timeBudget")?);
        let amount = to_float(&read(&self.entity, "budget")?);
        let time = (time > 0).then(|| (time - used.duration_billable).max(0));
        let amount = (amount > 0.0).then(|| (amount - used.rate_billable).max(0.0));
        Ok((time, amount))
    }

    /// The records that count for the budget: those of the period for a budget
    /// for each month, or else all.
    ///
    /// # Errors
    ///
    /// The entity has no budget.
    pub fn used(&self) -> Result<Option<Statistic>, Thrown> {
        let is_monthly = is_monthly_budget(&self.entity)?;
        Ok(if is_monthly { self.period } else { self.total })
    }

    /// The object for the templates, with the class of the model of a project.
    ///
    /// # Errors
    ///
    /// The entity has no budget.
    pub fn value(&self) -> Result<Value, Thrown> {
        let amount = to_float(&read(&self.entity, "budget")?);
        let time = to_int(&read(&self.entity, "timeBudget")?);
        let is_monthly = is_monthly_budget(&self.entity)?;
        let used = self.used()?.unwrap_or_default();
        let entity = Value::Object(self.entity.clone());
        let statistic = |statistic: Option<Statistic>| statistic.as_ref().map(Statistic::value);
        Ok(view_object(
            "App\\Model\\ProjectBudgetStatisticModel",
            [
                ("getEntity", entity.clone()),
                ("getProject", entity),
                ("getStatistic", statistic(self.period).unwrap_or_default()),
                (
                    "getStatisticTotal",
                    statistic(self.total).unwrap_or_default(),
                ),
                ("isMonthlyBudget", is_monthly.into()),
                ("hasBudget", (amount > 0.0).into()),
                ("getBudget", amount.into()),
                ("getBudgetSpent", used.rate_billable.into()),
                (
                    "getBudgetOpen",
                    (amount - used.rate_billable).max(0.0).into(),
                ),
                ("hasTimeBudget", (time > 0).into()),
                ("getTimeBudget", time.into()),
                ("getTimeBudgetSpent", used.duration_billable.into()),
                (
                    "getTimeBudgetOpen",
                    (time - used.duration_billable).max(0).into(),
                ),
                ("getDuration", used.duration.into()),
                ("getDurationBillable", used.duration_billable.into()),
                ("getRate", used.rate.into()),
                ("getRateBillable", used.rate_billable.into()),
                ("getInternalRate", used.internal_rate.into()),
            ],
        ))
    }
}
