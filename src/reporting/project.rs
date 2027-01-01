//! `src/Reporting/ProjectView/ProjectViewModel.php` and the methods of
//! `src/Project/ProjectStatisticService.php` that make it: the work and the
//! budget of a project.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

use crate::budget::{Budget, Owner, Statistic};
use crate::date_time_factory::{DateTimeFactory, modify, start_of_day};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, related, text};
use crate::repository::project_report::{Dates, Period, work};
use crate::twig::object::view_object;

/// `getBudgetStatisticModelForProjectsByDateRange($projects, $begin, $end, $end)`.
///
/// # Errors
///
/// What the database reports.
pub fn budgets_between(
    database: &RequestDatabase,
    projects: Vec<Object>,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<Vec<Budget>, Thrown> {
    let ids: Vec<_> = projects.iter().map(id).collect::<Result<_, _>>()?;
    let load = |dates| Statistic::load_all(database, Owner::Project, &ids, &dates);
    let totals = load((None, Some(end.clone())))?;
    let periods = load((Some(begin.clone()), Some(end.clone())))?;
    let budgets = projects.into_iter().zip(&ids).map(|(entity, id)| Budget {
        entity,
        period: periods.get(id).copied(),
        total: totals.get(id).copied(),
    });
    Ok(budgets.collect())
}

/// `ProjectViewModel`.
pub struct ProjectView {
    pub budget: Budget,
    duration_day: i64,
    duration_week: i64,
    duration_month: i64,
    /// The day of the newest record.
    last_record: Value,
}

impl ProjectView {
    /// `getProjectView($user, $projects, $today)`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load(
        database: &RequestDatabase,
        dates: &DateTimeFactory,
        projects: &[Object],
    ) -> Result<Vec<Self>, Thrown> {
        Self::load_days(database, dates, projects, &Period::default())
    }

    /// The same for the records of some days.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load_days(
        database: &RequestDatabase,
        dates: &DateTimeFactory,
        projects: &[Object],
        days: &Period,
    ) -> Result<Vec<Self>, Thrown> {
        let today = dates.date("now")?;
        let week = [dates.start_of_week(&today)?, dates.end_of_week(&today)?];
        let month = [
            modify(&week[0], "first day of this month")?,
            modify(&week[0], "last day of this month")?,
        ];
        let views = Budget::load_days(database, Owner::Project, projects, &today, days)?;
        let views = views.into_iter();
        let mut views: Vec<_> = views
            .map(|(id, budget)| {
                let view = Self {
                    budget,
                    duration_day: 0,
                    duration_week: 0,
                    duration_month: 0,
                    last_record: Value::Null,
                };
                (id, view)
            })
            .collect();
        let ids: Vec<_> = views.iter().map(|(id, _)| *id).collect();
        let mut add = |period, add: fn(&mut Self) -> &mut i64| {
            for work in work(database.manager()?, &ids, period, days)? {
                if let Some((_, view)) = views.iter_mut().find(|(id, _)| *id == work.project) {
                    *add(view) = work.duration;
                }
            }
            Ok::<_, Thrown>(())
        };
        add(Dates::Day(&today), |view| &mut view.duration_day)?;
        add(Dates::Between(&week[0], &week[1]), |view| {
            &mut view.duration_week
        })?;
        add(Dates::Between(&month[0], &month[1]), |view| {
            &mut view.duration_month
        })?;
        for work in work(database.manager()?, &ids, Dates::All, days)? {
            let view = views.iter_mut().find(|(id, _)| *id == work.project);
            if let (Some((_, view)), Some(day)) = (view, text(&work.last_day)) {
                view.last_record = DateTime::object(start_of_day(&dates.date(&day)?)?);
            }
        }
        Ok(views.into_iter().map(|(_, view)| view).collect())
    }

    /// The object for the templates.
    ///
    /// # Errors
    ///
    /// The entity is no project.
    pub fn value(&self) -> Result<Value, Thrown> {
        let total = self.budget.total.unwrap_or_default();
        let open_duration = total.duration_billable - total.duration_exported;
        let open_rate = total.rate_billable - total.rate_exported;
        Ok(view_object(
            "App\\Reporting\\ProjectView\\ProjectViewModel",
            [
                ("getProject", Value::Object(self.budget.entity.clone())),
                ("getBudgetStatisticModel", self.budget.value()?),
                ("getDurationDay", self.duration_day.into()),
                ("getDurationWeek", self.duration_week.into()),
                ("getDurationMonth", self.duration_month.into()),
                ("getDurationTotal", total.duration.into()),
                ("getBillableDuration", total.duration_billable.into()),
                ("getBillableRate", total.rate_billable.into()),
                ("getRateTotal", total.rate.into()),
                ("getNotExportedDuration", open_duration.into()),
                ("getNotExportedRate", open_rate.into()),
                ("getLastRecord", self.last_record.clone()),
            ],
        ))
    }
}

/// The projects of one customer.
pub struct CustomerProjects<T> {
    pub customer: Object,
    pub projects: Vec<T>,
}

/// The projects by their customers, in the order of the first projects.
///
/// # Errors
///
/// An entity is no project.
pub fn by_customer<T>(
    entries: Vec<T>,
    project: impl Fn(&T) -> &Object,
) -> Result<Vec<CustomerProjects<T>>, Thrown> {
    let mut customers: Vec<(i64, CustomerProjects<T>)> = Vec::new();
    for entry in entries {
        let Some(customer) = related(project(&entry), "customer")? else {
            continue;
        };
        let id = id(&customer)?;
        match customers.iter_mut().find(|(known, _)| *known == id) {
            Some((_, known)) => known.projects.push(entry),
            None => customers.push((
                id,
                CustomerProjects {
                    customer,
                    projects: vec![entry],
                },
            )),
        }
    }
    Ok(customers.into_iter().map(|(_, entry)| entry).collect())
}

/// The customers for the templates, by their ids.
///
/// # Errors
///
/// An object for a template cannot be made.
pub fn entries<T>(
    customers: &[CustomerProjects<T>],
    value: impl Fn(&T) -> Result<Value, Thrown>,
) -> Result<PhpArray, Thrown> {
    let entries = customers.iter().map(|entry| {
        let projects: Vec<_> = entry
            .projects
            .iter()
            .map(&value)
            .collect::<Result<_, _>>()?;
        let values = php_array![
            "customer" => Value::Object(entry.customer.clone()),
            "projects" => PhpArray::list(projects),
        ];
        Ok((Key::Int(id(&entry.customer)?), Value::from(values)))
    });
    entries.collect()
}
