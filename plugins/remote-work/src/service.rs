//! `RemoteWorkService.php`, `Repository/RemoteWorkRepository.php` and
//! `Validator/OverlapValidator.php`: finds and changes the days.

use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, id_of, read, read_text, related};
use kimai_rs::services::Services;
use kimai_rs::twig::object::view_object;
use kimai_rs::user::User;
use kimai_rs::working_time::mode::calculator_for;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;

use crate::client::Client;
use crate::entity::{
    APPROVED, REJECTED, approve, copy_for, date, has_status, is_home_office, reject,
};
use crate::settings::Settings;

/// The format of a day in the database.
pub(crate) const DAY: &str = "Y-m-d";

/// The days of a user in a period, the last one first.
fn find(
    database: &RequestDatabase,
    user: i64,
    [begin, end]: [&str; 2],
) -> Result<Vec<Object>, Thrown> {
    let query = database.manager()?.create_query(include_str!("works.dql"));
    query.set_parameter("user", user, None);
    query.set_parameter("begin", begin, None);
    query.set_parameter("end", end, None);
    let works = run_now(query.get_result(HYDRATE_OBJECT))?;
    let works = works.as_array().into_iter().flat_map(PhpArray::values);
    Ok(works.filter_map(Value::as_object).cloned().collect())
}

/// `findByUserAndYear($user, $year)`.
pub(crate) fn of_year(
    database: &RequestDatabase,
    user: i64,
    year: &str,
) -> Result<Vec<Object>, Thrown> {
    let days = [format!("{year}-01-01"), format!("{year}-12-31")];
    find(database, user, [&days[0], &days[1]])
}

/// `findByUserAndMonth($user, $year, $month)`.
pub(crate) fn of_month(
    database: &RequestDatabase,
    user: i64,
    (year, month): (i64, i64),
) -> Result<Vec<Object>, Thrown> {
    let month = format!("{year:04}-{month:02}");
    let mut works = Vec::new();
    for work in of_year(database, user, &format!("{year:04}"))? {
        if date(&work)?.is_some_and(|date| date.format("Y-m") == month) {
            works.push(work);
        }
    }
    Ok(works)
}

/// Only the days with a status.
pub(crate) fn with_status(works: Vec<Object>, status: &str) -> Result<Vec<Object>, Thrown> {
    let mut found = Vec::new();
    for work in works {
        if has_status(&work, status)? {
            found.push(work);
        }
    }
    Ok(found)
}

/// `RemoteWorkStatistic`: the number of approved days of each kind.
pub(crate) fn statistic(works: Vec<Object>) -> Result<Value, Thrown> {
    let (mut home_office, mut business_trip) = (0.0, 0.0);
    for work in with_status(works, APPROVED)? {
        let is_half = read(&work, "halfDay")?.is_truthy();
        let days = if is_half { 0.5 } else { 1.0 };
        if is_home_office(&work)? {
            home_office += days;
        } else {
            business_trip += days;
        }
    }
    Ok(view_object(
        "KimaiPlugin\\RemoteWorkBundle\\Model\\RemoteWorkStatistic",
        [
            ("homeOfficeDays", Value::Float(home_office)),
            ("businessTripDays", Value::Float(business_trip)),
            ("totalDays", Value::Float(home_office + business_trip)),
        ],
    ))
}

/// Each day from the first to the last one.
fn days_until(
    first: DateTimeImmutable,
    last: Option<&DateTimeImmutable>,
) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let mut days = vec![first];
    while let (Some(day), Some(last)) = (days.last(), last) {
        if day >= last {
            break;
        }
        days.push(modify(day, "+1 day")?);
    }
    Ok(days)
}

/// `getWorkingDays($user, $start, $end)`.
pub(crate) fn working_days(
    user: &User,
    start: &DateTimeImmutable,
    end: Option<&DateTimeImmutable>,
) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let first = DateTimeFactory::for_user(user)?.date(&start.format("Y-m-d 00:00:00"))?;
    let mut days = days_until(first, end.filter(|end| *end > start))?;
    let calculator = calculator_for(user);
    days.retain(|day| calculator.is_work_day(day));
    Ok(days)
}

/// `checkOverlaps($remoteWork, $endDate)`: the user can store the days in spite
/// of these warnings.
///
/// The original also reads the absences and the holidays of the plugin
/// `WorkContractBundle`, which is not public.
pub(crate) fn overlaps(
    database: &RequestDatabase,
    work: &Object,
    end: Option<&DateTimeImmutable>,
) -> Result<PhpArray, Thrown> {
    let (Some(user), Some(start)) = (related(work, "user")?, date(work)?) else {
        return Ok(PhpArray::new());
    };
    let last = end.unwrap_or(&start);
    if last < &start {
        return Ok(PhpArray::new());
    }
    let mut days = days_until(start.clone(), end)?;
    days.retain(|day| day <= last);
    let period = [start.format(DAY), last.format(DAY)];
    let stored = find(database, id(&user)?, [&period[0], &period[1]])?;
    let mut warnings = Vec::new();
    for day in days {
        let day = day.format(DAY);
        for other in &stored {
            let is_same_day = date(other)?.is_some_and(|date| date.format(DAY) == day);
            if !is_same_day || has_status(other, REJECTED)? || id_of(other)? == id_of(work)? {
                continue;
            }
            warnings.push(view_object(
                "KimaiPlugin\\RemoteWorkBundle\\Model\\OverlapWarning",
                [
                    ("type", read_text(other, "type")?.into()),
                    ("dateFormatted", day.clone().into()),
                ],
            ));
        }
    }
    Ok(PhpArray::list(warnings))
}

/// Changes the days for a user of the program.
pub(crate) struct Service<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) settings: Settings<'a>,
    client: Option<Client<'a>>,
}

impl<'a> Service<'a> {
    pub(crate) fn new(services: &'a Services, locale: String) -> Self {
        Self {
            database: &services.database,
            settings: Settings(&services.configuration),
            client: Client::new(services, locale),
        }
    }

    /// `syncToCalendar($remoteWork)`: true for a day that is now in the
    /// calendar.
    fn store_event(&self, work: &Object) -> Result<bool, Thrown> {
        match &self.client {
            Some(client) if has_status(work, APPROVED)? => client.store(work),
            _ => Ok(false),
        }
    }

    fn delete_event(&self, work: &Object) -> Result<(), Thrown> {
        self.client
            .as_ref()
            .map_or(Ok(()), |client| client.delete(work))
    }

    /// `syncToCalendarBatch($entries)`: the number of stored events.
    pub(crate) fn store_events(&self, works: &[Object]) -> Result<usize, Thrown> {
        let mut stored = 0;
        for work in works {
            stored += usize::from(self.store_event(work)?);
        }
        Ok(stored)
    }

    /// `save($remoteWork)`.
    pub(crate) fn save(&self, work: &Object) -> Result<(), Thrown> {
        self.database.store(work)?;
        self.store_event(work).map(drop)
    }

    /// `createNewEntries($currentUser, $remoteWork, $endDate)`: an entry for
    /// each day that the user has to work.
    pub(crate) fn create(
        &self,
        (author, now): (&Object, &DateTimeImmutable),
        work: &Object,
        end: Option<&DateTimeImmutable>,
    ) -> Result<(), Thrown> {
        let refuse = |message| Err(Thrown::new("InvalidArgumentException", message, 0));
        let Some(user) = related(work, "user")? else {
            return refuse("RemoteWork must have a user");
        };
        let Some(start) = date(work)? else {
            return refuse("RemoteWork must have a date");
        };
        let days = working_days(&User::from_entity(&user)?, &start, end)?;
        if days.is_empty() {
            return refuse("No working days found in the selected date range");
        }
        for day in days {
            let entry = copy_for(work, day)?;
            if !self.settings.needs_approval() {
                approve(&entry, author, now.clone())?;
            }
            self.save(&entry)?;
        }
        Ok(())
    }

    /// `batchSave($entries)`.
    fn save_all(&self, works: &[Object]) -> Result<(), Thrown> {
        let manager = self.database.manager()?;
        for work in works {
            manager.persist(work)?;
        }
        run_now(manager.flush())
    }

    /// `approve($entries, $approver)`.
    pub(crate) fn approve(
        &self,
        works: &[Object],
        user: &Object,
        now: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        for work in works {
            approve(work, user, now.clone())?;
        }
        self.save_all(works)?;
        self.store_events(works).map(drop)
    }

    /// `reject($entries)`.
    pub(crate) fn reject(&self, works: &[Object]) -> Result<(), Thrown> {
        for work in works {
            if has_status(work, APPROVED)? {
                self.delete_event(work)?;
            }
            reject(work)?;
        }
        self.save_all(works)
    }

    /// `delete($remoteWork)` and `batchDelete($entries)`.
    pub(crate) fn delete(&self, works: &[Object]) -> Result<(), Thrown> {
        for work in works {
            self.delete_event(work)?;
        }
        let manager = self.database.manager()?;
        for work in works {
            run_now(manager.remove(work))?;
        }
        run_now(manager.flush())
    }
}

/// `getEnd()`.
pub(crate) fn end(work: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    Ok(date_of(&read(work, "end")?))
}
