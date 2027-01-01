//! `Service/BudgetForecast.php`: what is left of the time budgets of projects,
//! and when they will be used.

use std::collections::BTreeMap;

use kimai_rs::budget::{Budget, Owner};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::read;
use kimai_rs::doctrine::getters::is_monthly_budget;
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::repository::find_by_ids;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, numeric, php_array};

use crate::hours::{from_seconds, nullable, round, share, sum};
use crate::page::Texts;
use crate::scope::{column, column_number, marks};
use crate::week::{DAY, Dates, monday};

/// The complete weeks before this one that give the usual time of a week.
const RATE_WEEKS: i64 = 4;
const HOUR: f64 = 3600.0;
/// A budget that lasts longer has no last day.
const MOST_WEEKS: f64 = 520.0;
const RED_WEEKS: f64 = 4.0;
const YELLOW_WEEKS: f64 = 8.0;

/// The hours of a project with a time budget.
pub(crate) struct Forecast {
    pub(crate) id: i64,
    is_monthly: bool,
    budget: f64,
    spent: f64,
    pub(crate) open: f64,
    /// The hours in a week.
    pub(crate) rate: f64,
    weeks: Option<f64>,
    /// The last day.
    pub(crate) exhaustion: Option<String>,
    pub(crate) risk: &'static str,
    pub(crate) risk_label: String,
    /// The plans of all users.
    pub(crate) planned: f64,
    planned_by_user: BTreeMap<i64, f64>,
}

impl Forecast {
    /// The budget for the script of the page. `user` is the one whose plan the
    /// page changes.
    pub(crate) fn value(&self, user: i64) -> Value {
        let own = self.planned_by_user.get(&user).copied();
        php_array![
            "id" => self.id,
            "monthly" => self.is_monthly,
            "budget" => self.budget,
            "spent" => self.spent,
            "open" => self.open,
            "usage" => nullable(share(self.spent, self.budget)),
            "rate" => self.rate,
            "weeks" => nullable(self.weeks),
            "exhaustion" => nullable(self.exhaustion.as_deref()),
            "risk" => self.risk,
            "risk_label" => self.risk_label.as_str(),
            "planned" => self.planned,
            "planned_others" => round(self.planned - own.unwrap_or_default()),
        ]
        .into()
    }
}

/// `weeklyRunRates($ids, $currentMonday)`.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
fn rates(
    database: &RequestDatabase,
    ids: &[i64],
    current: &DateTimeImmutable,
) -> Result<BTreeMap<i64, f64>, Thrown> {
    let statement = format!(
        "SELECT t.project_id, SUM(t.duration) AS seconds FROM kimai2_timesheet t \
         WHERE t.billable = 1 AND t.end_time IS NOT NULL AND t.date_tz BETWEEN ? AND ? \
         AND t.project_id IN ({}) GROUP BY t.project_id",
        marks(ids.len())
    );
    let first = modify(current, &format!("-{} days", RATE_WEEKS * 7))?;
    let days = [first, modify(current, "-1 day")?];
    let values = days.iter().map(|day| Value::from(day.format(DAY)));
    let values = PhpArray::list(values.chain(ids.iter().map(|id| Value::Int(*id))));
    let rows = database.rows(&statement, &values)?;
    let rates = rows.iter().map(|row| {
        let seconds = column_number(row, "seconds") as f64;
        let rate = round(seconds / HOUR / RATE_WEEKS as f64);
        (column_number(row, "project_id"), rate)
    });
    Ok(rates.collect())
}

/// `plannedHours($ids, $monday)`: for each project, the hours of each user.
fn planned(
    database: &RequestDatabase,
    ids: &[i64],
    monday: &DateTimeImmutable,
) -> Result<BTreeMap<i64, BTreeMap<i64, f64>>, Thrown> {
    let statement = format!(
        "SELECT a.project_id, pl.user_id, SUM(a.hours) AS hours \
         FROM kimai2_weekly_planning_allocations a \
         INNER JOIN kimai2_weekly_planning_plans pl ON pl.id = a.plan_id \
         INNER JOIN kimai2_weekly_planning_periods pe ON pe.id = pl.period_id \
         WHERE pe.week_start = ? AND a.project_id IN ({}) GROUP BY a.project_id, pl.user_id",
        marks(ids.len())
    );
    let week = std::iter::once(Value::from(monday.format(DAY)));
    let values = PhpArray::list(week.chain(ids.iter().map(|id| Value::Int(*id))));
    let mut planned = BTreeMap::<_, BTreeMap<_, _>>::new();
    for row in database.rows(&statement, &values)? {
        let of_project = planned
            .entry(column_number(&row, "project_id"))
            .or_default();
        let hours = round(to_float(&column(&row, "hours")));
        of_project.insert(column_number(&row, "user_id"), hours);
    }
    Ok(planned)
}

/// The days and the texts of a forecast.
pub(crate) struct Forecaster<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) texts: &'a Texts,
    pub(crate) dates: &'a Dates,
    pub(crate) today: &'a DateTimeImmutable,
    /// The Monday of the week with the plans.
    pub(crate) monday: &'a DateTimeImmutable,
}

impl Forecaster<'_> {
    /// `forProjects($projectIds, $today, $planningMonday)`: only the projects
    /// with a time budget.
    pub(crate) fn projects(&self, ids: &[i64]) -> Result<Vec<Forecast>, Thrown> {
        let mut projects = Vec::new();
        for project in find_by_ids(self.database.manager()?, PROJECT, ids, &[])? {
            if to_int(&read(&project, "timeBudget")?) > 0 {
                projects.push(project);
            }
        }
        if projects.is_empty() {
            return Ok(Vec::new());
        }
        let budgets = Budget::load_all(self.database, Owner::Project, &projects, self.today)?;
        let ids: Vec<_> = budgets.iter().map(|(id, _)| *id).collect();
        let current = monday(self.today)?;
        let rates = rates(self.database, &ids, &current)?;
        let mut planned = planned(self.database, &ids, self.monday)?;
        let forecasts = budgets.iter().map(|(id, budget)| {
            let rate = rates.get(id).copied().unwrap_or_default();
            let planned = planned.remove(id).unwrap_or_default();
            self.forecast(*id, budget, rate, planned)
        });
        forecasts.collect()
    }

    fn forecast(
        &self,
        id: i64,
        model: &Budget,
        rate: f64,
        planned: BTreeMap<i64, f64>,
    ) -> Result<Forecast, Thrown> {
        let project: &Object = &model.entity;
        let is_monthly = is_monthly_budget(project)?;
        let budget = from_seconds(to_int(&read(project, "timeBudget")?));
        let spent = from_seconds(model.used()?.unwrap_or_default().duration_billable);
        let open = round(budget - spent);
        let weeks = if open <= 0.0 {
            Some(0.0)
        } else {
            (rate > 0.0).then(|| numeric::round(open / rate, 1))
        };
        let risk = match weeks {
            None => "idle",
            Some(weeks) if open <= 0.0 || weeks < RED_WEEKS => "red",
            Some(weeks) if weeks <= YELLOW_WEEKS => "yellow",
            Some(_) => "green",
        };
        let label = if open <= 0.0 { "exhausted" } else { risk };
        Ok(Forecast {
            id,
            is_monthly,
            budget,
            spent,
            open: open.max(0.0),
            rate,
            weeks,
            exhaustion: self.exhaustion(weeks, is_monthly)?,
            risk,
            risk_label: self.texts.text(&format!("weekly_planning.risk.{label}"))?,
            planned: round(sum(planned.values().copied())),
            planned_by_user: planned,
        })
    }

    /// The day when nothing is left. A monthly budget begins again in the next
    /// month.
    fn exhaustion(&self, weeks: Option<f64>, is_monthly: bool) -> Result<Option<String>, Thrown> {
        let Some(weeks) = weeks.filter(|weeks| *weeks <= MOST_WEEKS) else {
            return Ok(None);
        };
        let days = (weeks * 7.0).round();
        let day = modify(&monday(self.today)?, &format!("+{days} days"))?;
        if is_monthly && day.format("Y-m") != self.today.format("Y-m") {
            return Ok(None);
        }
        self.dates.date(&day).map(Some)
    }
}
