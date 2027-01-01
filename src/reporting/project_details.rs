//! `src/Reporting/ProjectDetails/ProjectDetailsModel.php` and
//! `getProjectsDetails()` of `src/Project/ProjectStatisticService.php`: the
//! work in a project by years, months, activities and users.

use std::collections::BTreeMap;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{date_of, thrown};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};

use super::statistic::Amounts;
use crate::budget::Budget;
use crate::date_time_factory::{modify, start_of_day};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, read};
use crate::doctrine::getters::project_date;
use crate::doctrine::mapping::{ACTIVITY, USER};
use crate::repository::find_by_ids;
use crate::repository::project_report::{Period, Records, Sum, Time, sums};
use crate::repository::query::Viewer;
use crate::twig::object::{Finder, view_object, view_object_with};

const ACTIVITY_COLUMN: &str = "IDENTITY(t.activity)";
const YEAR_COLUMN: &str = "YEAR(t.date)";
const MONTH_COLUMN: &str = "MONTH(t.date)";
const USER_COLUMN: &str = "IDENTITY(t.user)";

/// The records of a month, an activity or a user.
#[derive(Debug, Clone, Copy, Default)]
struct Totals {
    all: Amounts,
    /// Only the records that customers pay for.
    billable: Amounts,
}

impl Totals {
    fn add<const N: usize>(&mut self, sum: &Sum<N>) {
        self.all.add(sum.amounts);
        if sum.is_billable {
            self.billable.add(sum.amounts);
        }
    }

    fn add_totals(&mut self, other: Self) {
        self.all.add(other.all);
        self.billable.add(other.billable);
    }
}

/// `Year`: the months, in the order in which they were added.
#[derive(Debug, Clone, Default)]
struct Year(Vec<(i64, Totals)>);

impl Year {
    fn with_all_months() -> Self {
        Self((1..=12).map(|month| (month, Totals::default())).collect())
    }

    fn month(&mut self, number: i64) -> &mut Totals {
        entry(&mut self.0, number)
    }

    fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for (_, month) in &self.0 {
            totals.add_totals(*month);
        }
        totals
    }

    fn value(&self, year: i64) -> Value {
        let months = self.0.iter();
        let months = months.map(|(number, totals)| (*number, month_value(*number, *totals)));
        let months: Vec<_> = months.collect();
        let values = months.iter().map(|(_, month)| month.clone());
        let totals = self.totals();
        view_object_with(
            "App\\Model\\Statistic\\Year",
            [
                ("getYear", Value::from(year.to_string())),
                ("getMonths", PhpArray::list(values).into()),
                ("getDuration", totals.all.duration.into()),
                ("getBillableDuration", totals.billable.duration.into()),
                ("getRate", totals.all.rate.into()),
                ("getBillableRate", totals.billable.rate.into()),
                ("getInternalRate", totals.all.internal_rate.into()),
            ],
            vec![Finder {
                method: "getMonth",
                found: months.into_iter().collect(),
                missing: Value::Null,
            }],
        )
    }
}

fn month_value(number: i64, totals: Totals) -> Value {
    let Totals { all, billable } = totals;
    view_object(
        "App\\Model\\Statistic\\Month",
        [
            ("getMonth", Value::from(format!("{number:02}"))),
            ("getMonthNumber", number.into()),
            ("getDuration", all.duration.into()),
            ("getTotalDuration", all.duration.into()),
            ("getRate", all.rate.into()),
            ("getTotalRate", all.rate.into()),
            ("getInternalRate", all.internal_rate.into()),
            ("getTotalInternalRate", all.internal_rate.into()),
            ("getBillableDuration", billable.duration.into()),
            ("getBillableRate", billable.rate.into()),
        ],
    )
}

/// The getters of `ActivityStatistic` and `UserStatistic`.
fn getters(totals: Totals) -> [(&'static str, Value); 6] {
    let Totals { all, billable } = totals;
    [
        ("getDuration", all.duration.into()),
        ("getDurationBillable", billable.duration.into()),
        ("getRate", all.rate.into()),
        ("getRateBillable", billable.rate.into()),
        ("getInternalRate", all.internal_rate.into()),
        ("getInternalRateBillable", billable.internal_rate.into()),
    ]
}

/// The totals of an entity, in the order in which the entities were added.
fn entry<T: Default>(entries: &mut Vec<(i64, T)>, id: i64) -> &mut T {
    let index = entries.iter().position(|(known, _)| *known == id);
    let index = index.unwrap_or_else(|| {
        entries.push((id, T::default()));
        entries.len() - 1
    });
    &mut entries[index].1
}

/// The entities by their ids.
type Entities = BTreeMap<i64, Object>;

fn entities(database: &RequestDatabase, class: &str, ids: &[i64]) -> Result<Entities, Thrown> {
    let found = find_by_ids(database.manager()?, class, ids, &[])?;
    let found = found.into_iter().map(|entity| Ok((id(&entity)?, entity)));
    found.collect()
}

/// The work by activities: a list of `ActivityStatistic`.
fn activity_values(sums: &[Sum<1>], activities: &Entities) -> Result<Value, Thrown> {
    let mut totals: Vec<(i64, Totals)> = Vec::new();
    for sum in sums {
        entry(&mut totals, sum.key[0]).add(sum);
    }
    let mut values = Vec::new();
    for (id, totals) in totals {
        let Some(activity) = activities.get(&id) else {
            continue;
        };
        let own = [
            ("getActivity", Value::Object(activity.clone())),
            ("getName", read(activity, "name")?),
            ("getColor", read(activity, "color")?),
        ];
        let results = getters(totals).into_iter().chain(own);
        values.push(view_object("App\\Model\\ActivityStatistic", results));
    }
    Ok(PhpArray::list(values).into())
}

/// The work in a project by activities, without the records that run: a list of
/// `ActivityStatistic`.
///
/// # Errors
///
/// What the database reports.
pub fn work_by_activity(
    database: &RequestDatabase,
    project: i64,
    time: Time<'_>,
) -> Result<Value, Thrown> {
    let all = Period::default();
    let columns = [ACTIVITY_COLUMN];
    let work = sums(database, (project, &all), Records::Ended, columns, time)?;
    let ids: Vec<_> = work.iter().map(|sum| sum.key[0]).collect();
    activity_values(&work, &entities(database, ACTIVITY, &ids)?)
}

/// The seconds that a user worked in an activity.
#[derive(Debug, Clone, Copy)]
pub struct UserWork {
    pub user: i64,
    pub activity: i64,
    pub duration: i64,
}

/// The work in a project by users and activities, without the records that run.
///
/// # Errors
///
/// What the database reports.
pub fn work_by_user(
    database: &RequestDatabase,
    project: i64,
    time: Time<'_>,
) -> Result<Vec<UserWork>, Thrown> {
    let columns = [USER_COLUMN, ACTIVITY_COLUMN];
    let all = Period::default();
    let work = sums(database, (project, &all), Records::Ended, columns, time)?;
    let work = work.iter().map(|sum| UserWork {
        user: sum.key[0],
        activity: sum.key[1],
        duration: sum.amounts.duration,
    });
    Ok(work.collect())
}

/// The years of the users whose records can be shown one by one.
struct UserYears {
    users: Entities,
    /// The years with the users, in the order of the records.
    years: Vec<(i64, Vec<(i64, Year)>)>,
}

impl UserYears {
    /// `can_see` tells if a user can be named.
    fn load(
        database: &RequestDatabase,
        sums: &[Sum<3>],
        can_see: impl Fn(&Object) -> Result<bool, Thrown>,
    ) -> Result<Self, Thrown> {
        let ids: Vec<_> = sums.iter().map(|sum| sum.key[2]).collect();
        let mut users = Entities::new();
        for (id, user) in entities(database, USER, &ids)? {
            if can_see(&user)? {
                users.insert(id, user);
            }
        }
        let mut years: Vec<(i64, Vec<(i64, Year)>)> = Vec::new();
        for sum in sums {
            let [year, month, user] = sum.key;
            if !users.contains_key(&user) {
                continue;
            }
            let of_year = entry(&mut years, year);
            if !of_year.iter().any(|(known, _)| *known == user) {
                of_year.push((user, Year::with_all_months()));
            }
            entry(of_year, user).month(month).add(sum);
        }
        Ok(Self { users, years })
    }

    fn user(&self, id: i64) -> Value {
        let user = self.users.get(&id).cloned();
        user.map_or(Value::Null, Value::Object)
    }

    /// `getUserYears($year)` for each year.
    fn by_year(&self) -> BTreeMap<i64, Value> {
        let years = self.years.iter().map(|(year, users)| {
            let users = users.iter().map(|(user, months)| {
                let totals = months.totals();
                let value = view_object(
                    "App\\Model\\Statistic\\UserYear",
                    [
                        ("getUser", self.user(*user)),
                        ("getYear", months.value(*year)),
                        ("getDuration", totals.all.duration.into()),
                        ("getBillableDuration", totals.billable.duration.into()),
                        ("getRate", totals.all.rate.into()),
                        ("getBillableRate", totals.billable.rate.into()),
                        ("getInternalRate", totals.all.internal_rate.into()),
                    ],
                );
                (Key::Int(*user), value)
            });
            (*year, Value::from(PhpArray::from_iter(users)))
        });
        years.collect()
    }

    /// `getUserStats()`.
    fn totals(&self) -> Value {
        let mut totals: Vec<(i64, Totals)> = Vec::new();
        for (user, year) in self.years.iter().flat_map(|(_, users)| users) {
            entry(&mut totals, *user).add_totals(year.totals());
        }
        let values = totals.into_iter().map(|(user, totals)| {
            let results = getters(totals).into_iter();
            let results = results.chain([("getUser", self.user(user))]);
            let value = view_object("App\\Model\\UserStatistic", results);
            (Key::Int(user), value)
        });
        PhpArray::from_iter(values).into()
    }
}

/// The years from the start to the end of the project, without any time.
fn planned_years(
    project: &Object,
    today: &DateTimeImmutable,
) -> Result<BTreeMap<i64, Year>, Thrown> {
    let mut years = BTreeMap::new();
    let Some(start) = date_of(&project_date(project, "start")?) else {
        return Ok(years);
    };
    let part = |date: &DateTimeImmutable, format| to_int(&date.format(format).into());
    let end = if let Some(end) = date_of(&project_date(project, "end")?) {
        end
    } else {
        let last = today.set_date(part(today, "Y"), 12, 31);
        last.map_err(|error| thrown(&error))?
    };
    let first = start.set_date(part(&start, "Y"), part(&start, "n"), 1);
    let mut month = start_of_day(&first.map_err(|error| thrown(&error))?)?;
    while month < end {
        let year: &mut Year = years.entry(part(&month, "Y")).or_default();
        year.month(part(&month, "n"));
        month = modify(&month, "+1 month")?;
    }
    Ok(years)
}

/// The records of a project in a month.
#[derive(Debug, Clone, Copy)]
pub struct MonthlyWork {
    pub year: i64,
    pub month: i64,
    /// The seconds that the customer pays for.
    pub billable_duration: i64,
}

/// Adds the records of all users to the months of the project.
fn add_months(
    database: &RequestDatabase,
    project: (i64, &Period),
    years: &mut BTreeMap<i64, Year>,
) -> Result<(), Thrown> {
    let columns = [YEAR_COLUMN, MONTH_COLUMN];
    for sum in &sums(database, project, Records::All, columns, Time::Always)? {
        let year = years.entry(sum.key[0]);
        let year = year.or_insert_with(Year::with_all_months);
        year.month(sum.key[1]).add(sum);
    }
    Ok(())
}

/// `getYears()` of the details of a project: its planned months and those with
/// records.
///
/// # Errors
///
/// What the database reports.
pub fn months(
    database: &RequestDatabase,
    project: &Object,
    today: &DateTimeImmutable,
) -> Result<Vec<MonthlyWork>, Thrown> {
    let mut years = planned_years(project, today)?;
    add_months(database, (id(project)?, &Period::default()), &mut years)?;
    let months = years.iter().flat_map(|(year, months)| {
        months.0.iter().map(|(month, totals)| MonthlyWork {
            year: *year,
            month: *month,
            billable_duration: totals.billable.duration,
        })
    });
    Ok(months.collect())
}

/// `ProjectDetailsQuery`.
#[derive(Debug, Clone, Copy)]
pub struct Query<'a> {
    pub project: &'a Object,
    pub viewer: &'a Viewer,
    pub today: &'a DateTimeImmutable,
    pub budget: &'a Budget,
    /// The records that count, except for the budget.
    pub period: &'a Period,
}

/// What the page with the details of a project shows. `can_see` tells if a
/// user can be named.
///
/// # Errors
///
/// What the database reports.
pub fn load(
    database: &RequestDatabase,
    query: &Query<'_>,
    can_see: impl Fn(&Object) -> Result<bool, Thrown>,
) -> Result<Value, Thrown> {
    let Query {
        project, viewer, ..
    } = *query;
    let project_id = (id(project)?, query.period);
    let visible = Records::VisibleTo(viewer);
    let by_activity = |time| sums(database, project_id, visible, [ACTIVITY_COLUMN], time);
    let work = by_activity(Time::Always)?;
    let ids: Vec<_> = work.iter().map(|sum| sum.key[0]).collect();
    let activities = entities(database, ACTIVITY, &ids)?;
    let columns = [YEAR_COLUMN, MONTH_COLUMN, USER_COLUMN];
    let of_users = sums(database, project_id, visible, columns, Time::Always)?;
    let users = UserYears::load(database, &of_users, can_see)?;

    let mut years = planned_years(project, query.today)?;
    add_months(database, project_id, &mut years)?;
    let mut activities_of_years = BTreeMap::new();
    for year in years.keys() {
        let values = activity_values(&by_activity(Time::Year(*year))?, &activities)?;
        activities_of_years.insert(*year, values);
    }
    let years = years.iter();
    let years = years.filter(|(number, _)| query.period.overlaps(**number));
    let years = years.map(|(number, year)| year.value(*number));
    let none = Value::from(PhpArray::new());
    Ok(view_object_with(
        "App\\Reporting\\ProjectDetails\\ProjectDetailsModel",
        [
            ("getProject", Value::Object(project.clone())),
            ("getActivities", activity_values(&work, &activities)?),
            ("getYears", PhpArray::list(years).into()),
            ("getUserStats", users.totals()),
            ("getBudgetStatisticModel", query.budget.value()?),
        ],
        vec![
            Finder {
                method: "getYearActivities",
                found: activities_of_years,
                missing: none.clone(),
            },
            Finder {
                method: "getUserYears",
                found: users.by_year(),
                missing: none,
            },
        ],
    ))
}
