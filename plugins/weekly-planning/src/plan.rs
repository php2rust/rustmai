//! `Service/PlanningService.php` with the three entities: the weeks with their
//! state, the plans of the users and the hours for each project.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::hours::{nullable, plain};
use crate::scope::{Person, column, column_number, column_text};
use crate::week::DAY;

pub(crate) const DRAFT: &str = "draft";
const PUBLISHED: &str = "published";
pub(crate) const CLOSED: &str = "closed";
/// `STATUS_LABELS`: the states of a week with their translation keys.
pub(crate) const STATES: [(&str, &str); 3] = [
    (DRAFT, "weekly_planning.period_status.draft"),
    (PUBLISHED, "weekly_planning.period_status.published"),
    (CLOSED, "weekly_planning.period_status.closed"),
];
/// How many earlier plans `findLatestEarlierPlan()` reads.
const EARLIER_PLANS: i64 = 12;

/// `PlanningPeriod`: a week.
pub(crate) struct Period {
    pub(crate) id: i64,
    pub(crate) status: String,
}

impl Period {
    pub(crate) fn is_closed(&self) -> bool {
        self.status == CLOSED
    }
}

/// `Allocation`: the hours for a project.
pub(crate) struct Allocation {
    pub(crate) project: i64,
    pub(crate) project_name: String,
    pub(crate) customer: String,
    pub(crate) hours: f64,
    pub(crate) notes: Option<String>,
}

/// `WeeklyPlan`: the plan of a user for a week.
pub(crate) struct Plan {
    pub(crate) user: i64,
    pub(crate) person: String,
    pub(crate) capacity: f64,
    /// The Monday, as `Y-m-d`.
    pub(crate) week: String,
    pub(crate) allocations: Vec<Allocation>,
}

/// The project, the hours and the notes of a row that is valid.
pub(crate) type Row = (i64, f64, String);

/// `findPeriod($monday)`.
pub(crate) fn period(
    database: &RequestDatabase,
    monday: &DateTimeImmutable,
) -> Result<Option<Period>, Thrown> {
    let statement = "SELECT id, status FROM kimai2_weekly_planning_periods WHERE week_start = ?";
    let rows = database.rows(statement, &php_array![monday.format(DAY)])?;
    Ok(rows.first().map(|row| Period {
        id: column_number(row, "id"),
        status: column_text(row, "status"),
    }))
}

/// The plans that fit a condition. The first hours of a plan decide its place
/// when the condition has no order.
fn plans(
    database: &RequestDatabase,
    condition: &str,
    values: &PhpArray,
) -> Result<Vec<Plan>, Thrown> {
    let statement = format!(
        "SELECT pl.id, pl.user_id, pl.capacity_hours, pe.week_start, \
         COALESCE(NULLIF(u.alias, ''), u.username) AS person, \
         a.id AS allocation, a.project_id, a.hours, a.notes, p.name AS project, c.name AS customer \
         FROM kimai2_weekly_planning_plans pl \
         INNER JOIN kimai2_weekly_planning_periods pe ON pe.id = pl.period_id \
         INNER JOIN kimai2_users u ON u.id = pl.user_id \
         LEFT JOIN kimai2_weekly_planning_allocations a ON a.plan_id = pl.id \
         LEFT JOIN kimai2_projects p ON p.id = a.project_id \
         LEFT JOIN kimai2_customers c ON c.id = p.customer_id \
         WHERE {condition}"
    );
    let mut plans = Vec::<(i64, Plan)>::new();
    for row in database.rows(&statement, values)? {
        let id = column_number(&row, "id");
        let known = plans.iter().position(|(known, _)| *known == id);
        let index = known.unwrap_or_else(|| {
            let plan = Plan {
                user: column_number(&row, "user_id"),
                person: column_text(&row, "person"),
                capacity: to_float(&column(&row, "capacity_hours")),
                week: column_text(&row, "week_start"),
                allocations: Vec::new(),
            };
            plans.push((id, plan));
            plans.len() - 1
        });
        if column(&row, "allocation").is_null() {
            continue;
        }
        plans[index].1.allocations.push(Allocation {
            project: column_number(&row, "project_id"),
            project_name: column_text(&row, "project"),
            customer: column_text(&row, "customer"),
            hours: to_float(&column(&row, "hours")),
            notes: text(&column(&row, "notes")),
        });
    }
    Ok(plans.into_iter().map(|(_, plan)| plan).collect())
}

/// `findPlansForPeriod($period)`.
pub(crate) fn of_period(
    database: &RequestDatabase,
    period: Option<&Period>,
) -> Result<Vec<Plan>, Thrown> {
    let Some(period) = period else {
        return Ok(Vec::new());
    };
    plans(
        database,
        "pl.period_id = ? ORDER BY a.id",
        &php_array![period.id],
    )
}

/// `findPlan($period, $user)`.
pub(crate) fn find(
    database: &RequestDatabase,
    period: Option<&Period>,
    user: i64,
) -> Result<Option<Plan>, Thrown> {
    let Some(period) = period else {
        return Ok(None);
    };
    let condition = "pl.period_id = ? AND pl.user_id = ? ORDER BY a.id";
    let plans = plans(database, condition, &php_array![period.id, user])?;
    Ok(plans.into_iter().next())
}

/// `findLatestEarlierPlan($user, $monday)`: the last plan with hours.
pub(crate) fn latest_before(
    database: &RequestDatabase,
    user: i64,
    monday: &DateTimeImmutable,
) -> Result<Option<Plan>, Thrown> {
    let condition = "pl.user_id = ? AND pe.week_start < ? AND (SELECT COUNT(*) \
         FROM kimai2_weekly_planning_plans l \
         INNER JOIN kimai2_weekly_planning_periods lp ON lp.id = l.period_id \
         WHERE l.user_id = pl.user_id AND lp.week_start > pe.week_start AND lp.week_start < ?) < ? \
         ORDER BY pe.week_start DESC, a.id";
    let monday = monday.format(DAY);
    let values = php_array![user, monday.as_str(), monday.as_str(), EARLIER_PLANS];
    let plans = plans(database, condition, &values)?;
    Ok(plans.into_iter().find(|plan| !plan.allocations.is_empty()))
}

/// `getOrCreatePeriod($monday)`.
fn stored_period(database: &RequestDatabase, monday: &DateTimeImmutable) -> Result<Period, Thrown> {
    if let Some(period) = period(database, monday)? {
        return Ok(period);
    }
    let statement = "INSERT INTO kimai2_weekly_planning_periods (week_start, status, created_at) \
                     VALUES (?, ?, UTC_TIMESTAMP())";
    database.execute(statement, &php_array![monday.format(DAY), DRAFT])?;
    let missing = || Thrown::new("LogicException", "The week was not stored.", 0);
    period(database, monday)?.ok_or_else(missing)
}

/// `setStatus($monday, $status)`.
pub(crate) fn set_status(
    database: &RequestDatabase,
    monday: &DateTimeImmutable,
    status: &str,
) -> Result<(), Thrown> {
    let period = stored_period(database, monday)?;
    let statement = "UPDATE kimai2_weekly_planning_periods SET status = ? WHERE id = ?";
    database
        .execute(statement, &php_array![status, period.id])
        .map(drop)
}

/// Who gets a plan for which week, and who makes it.
pub(crate) struct Target<'a> {
    pub(crate) monday: &'a DateTimeImmutable,
    pub(crate) person: &'a Person,
    pub(crate) actor: i64,
}

impl Target<'_> {
    /// `savePlan(…)`: the rows replace those of an earlier plan.
    pub(crate) fn save(
        &self,
        database: &RequestDatabase,
        capacity: f64,
        rows: &[Row],
    ) -> Result<(), Thrown> {
        let manager = database.manager()?;
        run_now(manager.begin_transaction())?;
        match self.store(database, capacity, rows) {
            Ok(()) => run_now(manager.commit()),
            Err(error) => {
                run_now(manager.rollback())?;
                Err(error)
            }
        }
    }

    fn store(&self, database: &RequestDatabase, capacity: f64, rows: &[Row]) -> Result<(), Thrown> {
        let period = stored_period(database, self.monday)?;
        let key = php_array![period.id, self.person.id];
        let plan = || {
            let statement = "SELECT id FROM kimai2_weekly_planning_plans \
                             WHERE period_id = ? AND user_id = ?";
            let rows = database.rows(statement, &key)?;
            Ok::<_, Thrown>(rows.first().map(|row| column_number(row, "id")))
        };
        let capacity = plain(capacity);
        if let Some(plan) = plan()? {
            let statement = "DELETE FROM kimai2_weekly_planning_allocations WHERE plan_id = ?";
            database.execute(statement, &php_array![plan])?;
            let statement = "UPDATE kimai2_weekly_planning_plans \
                             SET capacity_hours = ?, updated_at = UTC_TIMESTAMP() WHERE id = ?";
            database.execute(statement, &php_array![capacity, plan])?;
        } else {
            let statement = "INSERT INTO kimai2_weekly_planning_plans \
                             (period_id, user_id, capacity_hours, created_at, updated_at) \
                             VALUES (?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP())";
            database.execute(statement, &php_array![period.id, self.person.id, capacity])?;
        }
        let missing = || Thrown::new("LogicException", "The plan was not stored.", 0);
        let plan = plan()?.ok_or_else(missing)?;
        for (project, hours, notes) in rows {
            let notes = Some(notes.as_str()).filter(|notes| !notes.is_empty());
            let values = php_array![
                plan,
                *project,
                plain(*hours),
                nullable(notes),
                self.actor,
                self.actor,
            ];
            let statement = "INSERT INTO kimai2_weekly_planning_allocations \
                (plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, \
                updated_at) VALUES (?, ?, ?, ?, ?, ?, UTC_TIMESTAMP(), UTC_TIMESTAMP())";
            database.execute(statement, &values)?;
        }
        Ok(())
    }
}

/// The states for the select box.
pub(crate) fn states() -> PhpArray {
    let states = STATES.iter();
    states
        .map(|(name, label)| (*name, Value::from(*label)))
        .collect()
}

/// The translation key of the state of a week.
pub(crate) fn state_label(period: Option<&Period>) -> &'static str {
    let status = period.map_or(DRAFT, |period| &period.status);
    let state = STATES.iter().find(|(name, _)| *name == status);
    state.map_or("", |(_, label)| *label)
}
