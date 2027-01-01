//! `Planner/WeeklyPlannerService.php`, `Planner/PlannerUserProvider.php`,
//! `Planner/CommonProjectService.php` and `Planner/TentativeConfirmer.php`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::doctrine::mapping::{PROJECT, TIMESHEET, USER};
use kimai_rs::error::throwable;
use kimai_rs::project::is_visible_at;
use kimai_rs::reporting::statistic::Unit;
use kimai_rs::repository::query::{UserQuery, Viewer};
use kimai_rs::repository::statistic::{Row as Fields, StatisticQuery, by_user};
use kimai_rs::repository::{find_by_ids, user as users};
use kimai_rs::services::Services;
use kimai_rs::user::User;
use kimai_rs::working_time::mode::{WorkingTimeCalculator, calculator_for};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_http_kernel::exception::Throwable;

use crate::entity::{DAY, dates, days_count, midnight};
use crate::holidays::{Days, HolidayProvider};
use crate::query::{PlannerQuery, Planning};
use crate::repository::{find, in_range, tentative_of};
use crate::week::{Booking, Day, Planner, Row};

/// `CommonProjectService::AMOUNT`.
const COMMON_PROJECTS: usize = 10;
/// The number of projects that are read, because some cannot be seen.
const CANDIDATES: i64 = 30;
const HOUR: f64 = 3600.0;

/// The seconds as hours with two digits.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
fn hours(seconds: i64) -> f64 {
    round(seconds as f64 / HOUR, 2)
}

/// `getVisibleUsers($currentUser, $plannerQuery)`: the users whose plans the
/// user can see. No ported plugin has a listener for `PlannerUsersEvent`.
pub(crate) fn visible_users(
    services: &Services,
    user: &User,
    query: Option<&PlannerQuery>,
) -> Result<Vec<Object>, Throwable> {
    let database = &services.database;
    let only_own = || {
        let own = find(database, USER, user.id()).map_err(throwable)?;
        Ok(own.into_iter().collect())
    };
    let sees_everyone =
        services.is_granted("view_all_data")? || services.is_granted("view_all_planner")?;
    if !sees_everyone && !services.is_granted("view_other_planner")? {
        return only_own();
    }
    let viewer = services.viewer(user)?;
    let led = viewer.teams.iter().filter(|team| team.is_led);
    let led: Vec<_> = led.map(|team| team.id).collect();
    if !sees_everyone && led.is_empty() {
        return only_own();
    }
    let mut wanted = UserQuery::new(viewer);
    wanted.is_system_account = Some(false);
    if !sees_everyone {
        wanted.teams.clone_from(&led);
    }
    let teams = query.map_or(&[][..], |query| &query.teams);
    if !teams.is_empty() {
        let mut teams = teams.to_vec();
        teams.retain(|team| sees_everyone || led.contains(team));
        if teams.is_empty() {
            return Ok(Vec::new());
        }
        wanted.teams = teams;
    }
    let manager = database.manager().map_err(throwable)?;
    let mut found = users::find_all(manager, &wanted).map_err(throwable)?;
    let only = query.map_or(&[][..], |query| &query.users);
    if !only.is_empty() {
        found.retain(|user| id(user).is_ok_and(|id| only.contains(&id)));
    }
    Ok(found)
}

/// One user for whom the table is calculated.
struct Worker<'a> {
    user: &'a User,
    calculator: Box<dyn WorkingTimeCalculator + 'a>,
    /// The first and the last day of the table.
    range: [&'a DateTimeImmutable; 2],
}

impl Worker<'_> {
    /// `countDaysOutside(...)`: the days of an activity that the table does
    /// not show, and how many of them are working days.
    fn days_outside(
        &self,
        holidays: &mut HolidayProvider<'_>,
        booking: &Booking,
    ) -> Result<[i32; 2], Thrown> {
        let Some([begin, end]) = dates(&booking.entity)? else {
            return Ok([0, 0]);
        };
        let [start, last] = self.range;
        if begin >= *start && end <= *last {
            return Ok([0, 0]);
        }
        let off = holidays.holidays(self.user, [&begin, &end])?;
        let [mut outside, mut working] = [0, 0];
        let mut day = begin;
        while day <= end {
            if day < *start || day > *last {
                outside += 1;
                let is_off = off.contains_key(&day.format(DAY));
                working += i32::from(!is_off && self.calculator.work_hours(&day) > 0);
            }
            day = modify(&day, "+1 day")?;
        }
        Ok([outside, working])
    }
}

/// The table of the planner.
pub(crate) struct WeeklyPlanner<'a> {
    pub(crate) services: &'a Services,
    /// The language of the page.
    pub(crate) locale: &'a str,
    pub(crate) viewer: Viewer,
}

/// The worked hours by the user and the day.
type Worked = HashMap<(i64, String), f64>;

impl WeeklyPlanner<'_> {
    /// `getDailyStatistics($query)`.
    fn worked(
        &self,
        users: &[(i64, Value)],
        [begin, end]: [&DateTimeImmutable; 2],
    ) -> Result<Worked, Thrown> {
        let query = StatisticQuery {
            unit: Unit::Day,
            begin,
            end,
            users,
            project: None,
            viewer: &Viewer {
                sees_all_data: true,
                ..self.viewer.clone()
            },
        };
        let found = by_user(&self.services.database, &query)?;
        let mut worked = Worked::new();
        for ((id, _), statistic) in users.iter().zip(found) {
            for date in statistic.dates {
                let day = date.date.format(DAY);
                worked.insert((*id, day), hours(date.total.duration));
            }
        }
        Ok(worked)
    }

    /// `getPlannerData($users, $selectedDate, $weeks, $planning)`.
    pub(crate) fn data(
        &self,
        users: &[Object],
        start: &DateTimeImmutable,
        weeks: i64,
        planning: Planning,
    ) -> Result<Planner, Thrown> {
        let last = modify(start, &format!("+{} days", weeks * 7 - 1))?;
        let last = last.set_time(23, 59, 59, 0);
        let last = last.map_err(|error| thrown(&error))?;
        let range = [start, &last];
        let mut planner = Planner {
            dates: Vec::new(),
            rows: Vec::new(),
        };
        let mut date = start.clone();
        while date <= last {
            let next = modify(&date, "+1 day")?;
            planner.dates.push(date);
            date = next;
        }
        if users.is_empty() {
            return Ok(planner);
        }

        let mut ids = Vec::new();
        for user in users {
            ids.push((id(user)?, Value::Object(user.clone())));
        }
        let only_ids: Vec<_> = ids.iter().map(|(id, _)| *id).collect();
        let mut bookings: HashMap<i64, Vec<Arc<Booking>>> = HashMap::new();
        for activity in in_range(&self.services.database, &only_ids, range)? {
            if let Some(user) = related(&activity, "user")? {
                let booking = Arc::new(Booking::new(activity)?);
                bookings.entry(id(&user)?).or_default().push(booking);
            }
        }
        let actual = self.worked(&ids, range)?;
        let mut holidays = HolidayProvider::new(&self.services.configuration, self.locale);
        let today = midnight("today")?.format(DAY);
        for (&user_id, entity) in only_ids.iter().zip(users) {
            let user = User::from_entity(entity)?;
            let worker = Worker {
                user: &user,
                calculator: calculator_for(&user),
                range,
            };
            let own = bookings.remove(&user_id).unwrap_or_default();
            let off = holidays.holidays(&user, range)?;
            let mut days = Self::days(&worker, &planner.dates, &own, &off);
            for day in &mut days {
                let key = (user_id, day.name.clone());
                day.actual = actual.get(&key).copied().unwrap_or_default();
            }
            let booking_hours = count_hours(&worker, &mut holidays, &own, &mut days)?;
            let row = Row {
                user_id,
                user: entity.clone(),
                bookings: shown(&days, planning),
                days: days.into_iter().map(Arc::new).collect(),
                booking_hours,
                today: today.clone(),
            };
            if planning != Planning::Tentative || !row.bookings.is_empty() {
                planner.rows.push(Arc::new(row));
            }
        }
        Ok(planner)
    }

    /// The days of a user with the activities on them.
    fn days(
        worker: &Worker<'_>,
        dates: &[DateTimeImmutable],
        bookings: &[Arc<Booking>],
        off: &Days,
    ) -> Vec<Day> {
        let day = |date: &DateTimeImmutable| {
            let name = date.format(DAY);
            let holiday = off.get(&name).cloned();
            // A public holiday is a day without hours of the contract.
            let expected = match holiday {
                Some(_) => 0.0,
                None => hours(worker.calculator.work_hours(date)),
            };
            let bookings = bookings.iter().filter(|booking| booking.covers(&name));
            Day {
                date: date.clone(),
                expected,
                actual: 0.0,
                holiday,
                bookings: bookings.cloned().collect(),
                on_day_off: HashSet::new(),
                name,
            }
        };
        dates.iter().map(day).collect()
    }
}

/// The activities that the page shows, in the order of their first day.
fn shown(days: &[Day], planning: Planning) -> Vec<Arc<Booking>> {
    let mut shown: Vec<Arc<Booking>> = Vec::new();
    for booking in days.iter().flat_map(|day| &day.bookings) {
        if planning.shows(booking.is_tentative()) && !shown.iter().any(|one| one.id == booking.id) {
            shown.push(Arc::clone(booking));
        }
    }
    shown
}

/// `countWorkPlannedOnDaysOff(...)` and `addBookingTotals(...)`. An activity
/// takes no hours on a day off, but it does if it has no working day at all.
fn count_hours(
    worker: &Worker<'_>,
    holidays: &mut HolidayProvider<'_>,
    bookings: &[Arc<Booking>],
    days: &mut [Day],
) -> Result<HashMap<i64, f64>, Thrown> {
    let mut totals = HashMap::new();
    for booking in bookings.iter().filter(|booking| !booking.is_time_off()) {
        let covered = || days.iter().filter(|day| booking.covers(&day.name));
        if covered().next().is_none() {
            continue;
        }
        let works_here = covered().any(|day| day.expected > 0.0);
        let [outside, working] = worker.days_outside(holidays, booking)?;
        let is_planned_off = !works_here && working == 0;
        if is_planned_off {
            for day in &mut *days {
                if booking.covers(&day.name) {
                    day.on_day_off.insert(booking.id);
                }
            }
        }
        let Some(hours) = booking.hours else {
            continue;
        };
        if days_count(&booking.entity)? < 2 {
            continue;
        }
        let here = days.iter().filter(|day| booking.covers(&day.name));
        let here = here.fold(0.0, |sum, day| sum + day.hours_of(booking));
        let counted = if is_planned_off { outside } else { working };
        let total = here + f64::from(counted) * hours;
        totals.insert(booking.id, round(total, 2));
    }
    Ok(totals)
}

/// `CommonProjectService::getProjects($user)`: the projects with the most
/// records of the last weeks.
pub(crate) fn common_projects(services: &Services, user: &User) -> Result<Vec<Object>, Throwable> {
    let database = &services.database;
    let weeks = to_int(
        &services
            .configuration
            .find("quick_entry.recent_activity_weeks"),
    );
    most_used(database, user, weeks).map_err(throwable)
}

fn most_used(database: &RequestDatabase, user: &User, weeks: i64) -> Result<Vec<Object>, Thrown> {
    let manager = database.manager()?;
    let now = DateTimeImmutable::now();
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![
            "IDENTITY(t.project) AS projectId".into(),
            "COUNT(t.id) AS cnt".into(),
            "MAX(t.begin) AS lastBegin".into(),
        ])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec!["t.user = :user".into()])?
        .group_by(&["t.project"])?
        .add_order_by("cnt", Some("DESC".into()))?
        .add_order_by("lastBegin", Some("DESC".into()))?
        .set_max_results(Some(CANDIDATES))?
        .set_parameter("user", user.id(), None);
    if weeks > 0 {
        let oldest = modify(&now, &format!("-{weeks} weeks"))?;
        builder
            .and_where(vec!["t.begin >= :begin".into()])?
            .set_parameter("begin", DateTime::object(oldest), None);
    }
    let rows = Fields::all(&builder)?;
    let ids: Vec<_> = rows.iter().map(|row| row.number("projectId")).collect();
    let projects = find_by_ids(manager, PROJECT, &ids, &[("entity.customer", "customer")])?;
    let mut result = Vec::new();
    for wanted in ids {
        for project in &projects {
            let has_customer = related(project, "customer")?.is_some();
            if id(project)? == wanted && has_customer && is_visible_at(project, &now)? {
                result.push(project.clone());
            }
        }
    }
    result.truncate(COMMON_PROJECTS);
    Ok(result)
}

/// `TentativeConfirmation`.
pub(crate) struct Confirmation {
    /// What the user can change.
    pub(crate) activities: Vec<Object>,
    /// What the user can only see.
    pub(crate) skipped: Vec<Object>,
}

/// `TentativeConfirmer::prepare($project)`: the tentative activities of a
/// project that do not end before today.
pub(crate) fn prepare_confirmation(
    services: &Services,
    project: i64,
) -> Result<Confirmation, Throwable> {
    let today = midnight("today").map_err(throwable)?;
    let found = tentative_of(&services.database, project, &today).map_err(throwable)?;
    let mut confirmation = Confirmation {
        activities: Vec::new(),
        skipped: Vec::new(),
    };
    for activity in found {
        let subject = Value::Object(activity.clone());
        if services.is_granted_on("edit", &subject)? {
            confirmation.activities.push(activity);
        } else if services.is_granted_on("view", &subject)? {
            confirmation.skipped.push(activity);
        }
    }
    Ok(confirmation)
}
