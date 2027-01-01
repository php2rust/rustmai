//! `Repository/PlannedActivityRepository.php` and
//! `Repository/ReservationRepository.php`.

use std::collections::HashMap;

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, id_of, read, related, text, write};
use kimai_rs::repository::choices::BOOLEAN;
use kimai_rs::repository::statistic::Row;
use kimai_rs::repository::{find_by_ids, objects};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::{
    DAY, PLANNED_ACTIVITY, RESERVATION, copy_planning, date, dates, days_between, is_joinable,
    is_recurring, is_tentative, midnight, new_activity, set_date, set_tentative,
};

/// The number of random bytes in the name of a series.
const GROUP_BYTES: i64 = 16;

/// A list of ids for `IN`.
fn list(ids: &[i64]) -> Value {
    Value::Array(PhpArray::list(ids.iter().copied().map(Value::Int)))
}

/// The entity with this id.
pub(crate) fn find(
    database: &RequestDatabase,
    class: &str,
    id: i64,
) -> Result<Option<Object>, Thrown> {
    let mut found = find_by_ids(database.manager()?, class, &[id], &[])?;
    Ok(found.pop())
}

/// `confirmPlannedActivities($activities)`.
pub(crate) fn confirm(database: &RequestDatabase, activities: &[Object]) -> Result<(), Thrown> {
    let manager = database.manager()?;
    for activity in activities {
        set_tentative(activity, false)?;
        manager.persist(activity)?;
    }
    run_now(manager.flush())
}

/// Deletes entities.
fn remove(database: &RequestDatabase, entities: &[Object]) -> Result<(), Thrown> {
    let manager = database.manager()?;
    for entity in entities {
        run_now(manager.remove(entity))?;
    }
    run_now(manager.flush())
}

/// `countOverlapping($activity) > 0`: if the user has another activity for the
/// same work on one of its days.
pub(crate) fn overlaps(database: &RequestDatabase, activity: &Object) -> Result<bool, Thrown> {
    let part = |name| -> Result<Option<i64>, Thrown> {
        let part = related(activity, name)?;
        Ok(part.as_ref().map(id_of).transpose()?.flatten())
    };
    let (user, customer, reservation) = (part("user")?, part("customer")?, part("reservation")?);
    let (Some([begin, end]), Some(user)) = (dates(activity)?, user) else {
        return Ok(false);
    };
    if customer.is_none() && reservation.is_none() {
        return Ok(false);
    }
    let mut builder = database.manager()?.create_query_builder();
    let is_tentative = is_tentative(activity)?;
    builder
        .select(vec!["p".into()])?
        .from(PLANNED_ACTIVITY, "p", None)?
        .and_where(vec!["p.user = :user".into()])?
        .and_where(vec!["p.begin <= :end".into()])?
        .and_where(vec!["p.end >= :begin".into()])?
        .and_where(vec!["p.tentative = :tentative".into()])?
        .set_parameter("user", user, None)
        .set_parameter("tentative", is_tentative, Some(BOOLEAN.into()))
        .set_parameter("begin", begin.format(DAY), None)
        .set_parameter("end", end.format(DAY), None);
    let mut is_same = |name: &str, id: Option<i64>| -> Result<(), Thrown> {
        if let Some(id) = id {
            builder
                .and_where(vec![format!("p.{name} = :{name}").into()])?
                .set_parameter(name, id, None);
        } else {
            builder.and_where(vec![format!("p.{name} IS NULL").into()])?;
        }
        Ok(())
    };
    if reservation.is_some() {
        is_same("reservation", reservation)?;
    } else {
        is_same("customer", customer)?;
        is_same("project", part("project")?)?;
    }
    if let Some(id) = id_of(activity)? {
        builder
            .and_where(vec!["p.id != :id".into()])?
            .set_parameter("id", id, None);
    }
    Ok(!objects(&builder)?.is_empty())
}

/// `splitActivity($activity, $secondBegin)`: the second part, or nothing if
/// the day is not one of the days after the first.
pub(crate) fn split(
    database: &RequestDatabase,
    activity: &Object,
    day: &str,
) -> Result<Option<Object>, Thrown> {
    let Some([begin, end]) = dates(activity)? else {
        return Ok(None);
    };
    if *day <= *begin.format(DAY) || *day > *end.format(DAY) {
        return Ok(None);
    }
    let second = new_activity()?;
    copy_planning(activity, &second)?;
    write(
        &second,
        "recurrenceGroup",
        read(activity, "recurrenceGroup")?,
    )?;
    let day = midnight(day)?;
    set_date(&second, "begin", &day)?;
    set_date(&second, "end", &midnight(&end.format(DAY))?)?;
    set_date(activity, "end", &modify(&day, "-1 day")?)?;
    let manager = database.manager()?;
    manager.persist(activity)?;
    manager.persist(&second)?;
    run_now(manager.flush())?;
    Ok(Some(second))
}

/// `joinActivities($first, $second)`.
pub(crate) fn join(
    database: &RequestDatabase,
    first: &Object,
    second: &Object,
) -> Result<bool, Thrown> {
    let Some(end) = date(second, "end")? else {
        return Ok(false);
    };
    if !is_joinable(first, second)? {
        return Ok(false);
    }
    set_date(first, "end", &midnight(&end.format(DAY))?)?;
    let manager = database.manager()?;
    manager.persist(first)?;
    run_now(manager.remove(second))?;
    run_now(manager.flush())?;
    Ok(true)
}

/// The activities of the same series from a day.
fn future(
    database: &RequestDatabase,
    activity: &Object,
    from: &DateTimeImmutable,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["p".into()])?
        .from(PLANNED_ACTIVITY, "p", None)?
        .and_where(vec!["p.recurrenceGroup = :group".into()])?
        .and_where(vec!["p.begin >= :begin".into()])?
        .set_parameter("group", read(activity, "recurrenceGroup")?, None)
        .set_parameter("begin", from.format(DAY), None);
    objects(&builder)
}

/// `deletePlannedActivity($activity)`, or
/// `deleteFutureRecurringActivities($activity)` with the later ones.
pub(crate) fn delete(
    database: &RequestDatabase,
    activity: &Object,
    with_future: bool,
) -> Result<(), Thrown> {
    let begin = date(activity, "begin")?;
    let begin = begin.filter(|_| with_future);
    match begin {
        Some(begin) if is_recurring(activity)? => {
            remove(database, &future(database, activity, &begin)?)
        }
        _ => remove(database, std::slice::from_ref(activity)),
    }
}

/// `shiftDates($activity, $beginShift, $endShift)`.
fn shift_dates(activity: &Object, [begin_by, end_by]: [i64; 2]) -> Result<(), Thrown> {
    let Some([begin, end]) = dates(activity)? else {
        return Ok(());
    };
    if begin_by == 0 && end_by == 0 {
        return Ok(());
    }
    let begin = modify(
        &midnight(&begin.format(DAY))?,
        &format!("{begin_by:+} days"),
    )?;
    let end = modify(&midnight(&end.format(DAY))?, &format!("{end_by:+} days"))?;
    set_date(activity, "begin", &begin)?;
    // An activity that was shorter must not end before it begins.
    set_date(activity, "end", if end < begin { &begin } else { &end })
}

/// `updateFutureRecurringActivities($activity, $previousBegin, $previousEnd)`:
/// the later ones of the series get the same planning, and move as far.
pub(crate) fn update_future(
    database: &RequestDatabase,
    activity: &Object,
    previous: Option<&[DateTimeImmutable; 2]>,
) -> Result<(), Thrown> {
    let Some([begin, end]) = dates(activity)? else {
        return Ok(());
    };
    if !is_recurring(activity)? {
        return Ok(());
    }
    let (from, shift) = match previous {
        Some([old_begin, old_end]) => {
            let shift = [
                days_between(old_begin, &begin)?,
                days_between(old_end, &end)?,
            ];
            (old_begin, shift)
        }
        None => (&begin, [0, 0]),
    };
    let own_id = id(activity)?;
    let manager = database.manager()?;
    for other in future(database, activity, from)? {
        if id(&other)? != own_id {
            shift_dates(&other, shift)?;
            copy_planning(activity, &other)?;
            manager.persist(&other)?;
        }
    }
    run_now(manager.flush())
}

/// `createRecurringActivities($activity, $weeks)`.
pub(crate) fn repeat(
    database: &RequestDatabase,
    activity: &Object,
    weeks: i64,
) -> Result<(), Thrown> {
    let Some([begin, end]) = dates(activity)? else {
        return Ok(());
    };
    if weeks <= 0 {
        return Ok(());
    }
    if !is_recurring(activity)? {
        write(
            activity,
            "recurrenceGroup",
            random_text(GROUP_BYTES)?.into(),
        )?;
        database.store(activity)?;
    }
    for week in 1..=weeks {
        let copy = new_activity()?;
        copy_planning(activity, &copy)?;
        let group = read(activity, "recurrenceGroup")?;
        write(&copy, "recurrenceGroup", group)?;
        let by = format!("+{week} week");
        set_date(&copy, "begin", &modify(&begin, &by)?)?;
        set_date(&copy, "end", &modify(&end, &by)?)?;
        database.store(&copy)?;
    }
    Ok(())
}

/// The activities with the user, the customer and the project.
fn activities(database: &RequestDatabase) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["p".into(), "u".into(), "c".into(), "pr".into()])?
        .from(PLANNED_ACTIVITY, "p", None)?
        .left_join("p.user", "u", None, None, None)?
        .left_join("p.customer", "c", None, None, None)?
        .left_join("p.project", "pr", None, None, None)?;
    Ok(builder)
}

/// `findPlannedActivitiesForUsersAndRange($users, $start, $end)`.
pub(crate) fn in_range(
    database: &RequestDatabase,
    users: &[i64],
    [start, end]: [&DateTimeImmutable; 2],
) -> Result<Vec<Object>, Thrown> {
    if users.is_empty() {
        return Ok(Vec::new());
    }
    let mut builder = activities(database)?;
    builder
        .and_where(vec!["p.user IN (:users)".into()])?
        .and_where(vec!["p.begin <= :end".into()])?
        .and_where(vec!["p.end >= :start".into()])?
        .set_parameter("users", list(users), None)
        .set_parameter("start", start.format(DAY), None)
        .set_parameter("end", end.format(DAY), None);
    for column in ["p.begin", "c.name", "pr.name", "p.title"] {
        builder.add_order_by(column, Some("ASC".into()))?;
    }
    objects(&builder)
}

/// What the API can look for.
#[derive(Default)]
pub(crate) struct Filter {
    pub(crate) users: Vec<i64>,
    pub(crate) begin: Option<String>,
    pub(crate) end: Option<String>,
    pub(crate) customers: Vec<i64>,
    pub(crate) projects: Vec<i64>,
    pub(crate) tentative: Option<bool>,
    pub(crate) reservations: Vec<i64>,
}

/// `findByFilter(...)`.
pub(crate) fn by_filter(
    database: &RequestDatabase,
    filter: &Filter,
) -> Result<Vec<Object>, Thrown> {
    if filter.users.is_empty() {
        return Ok(Vec::new());
    }
    let mut builder = activities(database)?;
    builder
        .and_where(vec!["p.user IN (:users)".into()])?
        .set_parameter("users", list(&filter.users), None)
        .add_order_by("p.begin", Some("ASC".into()))?
        .add_order_by("p.id", Some("ASC".into()))?;
    for (condition, name, day) in [
        ("p.end >= :begin", "begin", &filter.begin),
        ("p.begin <= :end", "end", &filter.end),
    ] {
        if let Some(day) = day {
            builder
                .and_where(vec![condition.into()])?
                .set_parameter(name, day.as_str(), None);
        }
    }
    for (condition, name, ids) in [
        ("p.customer IN (:customers)", "customers", &filter.customers),
        ("p.project IN (:projects)", "projects", &filter.projects),
        (
            "p.reservation IN (:reservations)",
            "reservations",
            &filter.reservations,
        ),
    ] {
        if !ids.is_empty() {
            builder
                .and_where(vec![condition.into()])?
                .set_parameter(name, list(ids), None);
        }
    }
    if let Some(tentative) = filter.tentative {
        builder
            .and_where(vec!["p.tentative = :tentative".into()])?
            .set_parameter("tentative", tentative, Some(BOOLEAN.into()));
    }
    objects(&builder)
}

/// `findTentativeForProject($project, $from)`.
pub(crate) fn tentative_of(
    database: &RequestDatabase,
    project: i64,
    from: &DateTimeImmutable,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = activities(database)?;
    builder
        .and_where(vec!["p.project = :project".into()])?
        .and_where(vec!["p.tentative = :tentative".into()])?
        .and_where(vec!["p.end >= :from".into()])?
        .add_order_by("p.begin", Some("ASC".into()))?
        .add_order_by("p.id", Some("ASC".into()))?
        .set_parameter("project", project, None)
        .set_parameter("tentative", true, Some(BOOLEAN.into()))
        .set_parameter("from", from.format(DAY), None);
    objects(&builder)
}

/// `findAllOrdered()`, or `findSelectable()` without those in the archive.
pub(crate) fn reservations(
    database: &RequestDatabase,
    with_archived: bool,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = reservation_query(database)?;
    if !with_archived {
        builder
            .and_where(vec!["r.archived = :archived".into()])?
            .set_parameter("archived", false, Some(BOOLEAN.into()));
    }
    objects(&builder)
}

/// The reservations in their order.
pub(crate) fn reservation_query(database: &RequestDatabase) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["r".into()])?
        .from(RESERVATION, "r", None)?
        .add_order_by("r.position", Some("ASC".into()))?
        .add_order_by("r.id", Some("ASC".into()))?;
    Ok(builder)
}

/// `create($reservation)`: a new reservation is the last one.
pub(crate) fn create_reservation(
    database: &RequestDatabase,
    reservation: &Object,
) -> Result<(), Thrown> {
    let mut last = None;
    for other in reservations(database, true)? {
        last = last.max(Some(to_int(&read(&other, "position")?)));
    }
    let position = last.map_or(0, |last| last + 1);
    write(reservation, "position", position.into())?;
    database.store(reservation)
}

/// `delete($reservation)`.
pub(crate) fn delete_reservation(
    database: &RequestDatabase,
    reservation: &Object,
) -> Result<(), Thrown> {
    remove(database, std::slice::from_ref(reservation))
}

/// `move($reservation, $direction)`: one place up or down.
pub(crate) fn move_reservation(
    database: &RequestDatabase,
    reservation: &Object,
    goes_up: bool,
) -> Result<(), Thrown> {
    let mut all = reservations(database, true)?;
    let own_id = id(reservation)?;
    let mut place = None;
    for (index, other) in all.iter().enumerate() {
        if id(other)? == own_id {
            place = Some(index);
        }
    }
    let target = place.and_then(|place| {
        if goes_up {
            place.checked_sub(1)
        } else {
            Some(place + 1).filter(|target| *target < all.len())
        }
    });
    let (Some(place), Some(target)) = (place, target) else {
        return Ok(());
    };
    all.swap(place, target);
    let manager = database.manager()?;
    for (position, other) in (0_i64..).zip(&all) {
        write(other, "position", position.into())?;
        manager.persist(other)?;
    }
    run_now(manager.flush())
}

/// `countPlannings()`: the number of activities of each reservation.
pub(crate) fn count_plannings(database: &RequestDatabase) -> Result<HashMap<i64, i64>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec![
            "IDENTITY(p.reservation) AS reservation".into(),
            "COUNT(p.id) AS plannings".into(),
        ])?
        .from(PLANNED_ACTIVITY, "p", None)?
        .and_where(vec!["p.reservation IS NOT NULL".into()])?
        .group_by(&["p.reservation"])?;
    let rows = Row::all(&builder)?;
    let counts = rows.iter();
    Ok(counts
        .map(|row| (row.number("reservation"), row.number("plannings")))
        .collect())
}

/// `bin2hex(random_bytes($length))`.
pub(crate) fn random_text(length: i64) -> Result<String, Thrown> {
    let text = bin2hex(&random_bytes(length)?);
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// The text of a property, if it is not empty.
pub(crate) fn filled(entity: &Object, property: &str) -> Result<Option<String>, Thrown> {
    Ok(text(&read(entity, property)?).filter(|text| !text.is_empty()))
}
