//! `Planner/WeeklyPlannerDay.php`, `WeeklyPlannerWeek.php`,
//! `WeeklyPlannerGroup.php`, `WeeklyPlannerUserRow.php` and
//! `WeeklyPlannerData.php`: the table of the planner.

use std::collections::{HashMap, HashSet};
use std::iter;
use std::sync::Arc;

use kimai_rs::doctrine::entity::{id, id_of, read, related, text};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::{compare, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, Thrown, Value, php_array};

use crate::entity::{DAY, dates, hours_per_day, is_joinable, is_on, is_tentative};
use crate::holidays::PublicHoliday;

const DAYS_PER_WEEK: usize = 7;
/// Two sums of hours with a smaller difference are equal.
const TOLERANCE: f64 = 0.001;
/// `WeeklyPlannerGroup::TIME_OFF_KEY`.
const TIME_OFF_KEY: &str = "off";

/// What a user does in the time of an activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Work,
    Tentative,
    TimeOff,
}

/// A planned activity with the values that the sums need.
#[derive(Debug)]
pub(crate) struct Booking {
    pub(crate) entity: Object,
    pub(crate) id: i64,
    /// The first and the last day as `Y-m-d`.
    days: [String; 2],
    kind: Kind,
    /// `getHoursPerDay()`.
    pub(crate) hours: Option<f64>,
}

impl Booking {
    /// `isTimeOff()`.
    pub(crate) fn is_time_off(&self) -> bool {
        self.kind == Kind::TimeOff
    }

    /// `isTentative()`.
    pub(crate) fn is_tentative(&self) -> bool {
        self.kind == Kind::Tentative
    }

    pub(crate) fn new(entity: Object) -> Result<Self, Thrown> {
        let days = dates(&entity)?;
        // No day is before the first or after the last one of these.
        let days = days.map_or_else(
            || ["~".to_owned(), String::new()],
            |days| days.map(|day| day.format(DAY)),
        );
        Ok(Self {
            id: id(&entity)?,
            days,
            kind: if is_on(&entity, "timeOff")? {
                Kind::TimeOff
            } else if is_tentative(&entity)? {
                Kind::Tentative
            } else {
                Kind::Work
            },
            hours: hours_per_day(&entity)?,
            entity,
        })
    }

    /// `coversDate($date)`.
    pub(crate) fn covers(&self, day: &str) -> bool {
        let [begin, end] = &self.days;
        begin.as_str() <= day && day <= end.as_str()
    }
}

/// `WeeklyPlannerDay`.
#[derive(Debug)]
pub(crate) struct Day {
    pub(crate) date: DateTimeImmutable,
    /// The date as `Y-m-d`.
    pub(crate) name: String,
    /// The hours of the contract.
    pub(crate) expected: f64,
    pub(crate) actual: f64,
    pub(crate) holiday: Option<Arc<PublicHoliday>>,
    pub(crate) bookings: Vec<Arc<Booking>>,
    /// The activities that count here although the day is a day off, because
    /// the user has no working day in them.
    pub(crate) on_day_off: HashSet<i64>,
}

/// `(int) round($hours / $capacity * 100)`, or 0 without a capacity.
fn percentage(hours: f64, capacity: f64) -> Value {
    if capacity <= 0.0 {
        return 0.into();
    }
    to_int(&round(hours / capacity * 100.0, 0).into()).into()
}

impl Day {
    /// `counts($activity)`: if the activity takes hours on this day.
    fn counts(&self, booking: &Booking) -> bool {
        self.expected > 0.0 || booking.is_time_off() || self.on_day_off.contains(&booking.id)
    }

    /// `getHoursOf($activity)`.
    pub(crate) fn hours_of(&self, booking: &Booking) -> f64 {
        if !self.counts(booking) {
            return 0.0;
        }
        let usual = if booking.is_time_off() {
            self.expected
        } else {
            0.0
        };
        booking.hours.unwrap_or(usual)
    }

    /// The hours of the activities for which `is_wanted` is true.
    fn sum(&self, is_wanted: impl Fn(&Booking) -> bool) -> f64 {
        let bookings = self.bookings.iter().filter(|booking| is_wanted(booking));
        bookings.fold(0.0, |sum, booking| sum + self.hours_of(booking))
    }

    /// `getPlannedHours()`.
    fn planned(&self) -> f64 {
        self.sum(|booking| !booking.is_time_off() && !booking.is_tentative())
    }

    /// `getTentativeHours()`.
    fn tentative(&self) -> f64 {
        self.sum(|booking| !booking.is_time_off() && booking.is_tentative())
    }

    /// `getTimeOffHours()`.
    fn time_off(&self) -> f64 {
        self.sum(Booking::is_time_off).min(self.expected)
    }

    /// `getCapacityHours()`.
    fn capacity(&self) -> f64 {
        round(self.expected - self.time_off(), 2)
    }

    /// `isBalanced()`.
    fn is_balanced(&self) -> bool {
        let (planned, capacity) = (self.planned(), self.capacity());
        if capacity <= 0.0 {
            planned <= 0.0
        } else {
            (planned - capacity).abs() < TOLERANCE
        }
    }
}

/// The names of the methods that a template can call.
fn names(methods: &[&str]) -> Vec<String> {
    methods.iter().map(|&name| name.to_owned()).collect()
}

/// A day for a template.
#[derive(Debug)]
struct DayView(Arc<Day>);

impl PhpObject for DayView {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\PlannerBundle\\Planner\\WeeklyPlannerDay"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        names(&[
            "getDate",
            "getActualHours",
            "getHoliday",
            "getPlannedHours",
            "getTentativeHours",
            "getTimeOffHours",
            "getCapacityHours",
            "getPlannedPercentage",
            "isWorkingDay",
            "isDayOff",
            "isOverAllocated",
            "isBalanced",
        ])
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        let day = &*self.0;
        let answer = match name.to_ascii_lowercase().as_str() {
            "getdate" => Value::new_object(day.date.clone()),
            "getactualhours" => day.actual.into(),
            "getholiday" => {
                let holiday = day.holiday.as_deref().cloned();
                holiday.map_or(Value::Null, Value::new_object)
            }
            "getplannedhours" => day.planned().into(),
            "gettentativehours" => day.tentative().into(),
            "gettimeoffhours" => day.time_off().into(),
            "getcapacityhours" => day.capacity().into(),
            "getplannedpercentage" => percentage(day.planned(), day.capacity()),
            "isworkingday" => Value::Bool(day.expected > 0.0),
            "isdayoff" => Value::Bool(day.expected > 0.0 && day.capacity() <= 0.0),
            "isoverallocated" => Value::Bool(day.planned() > day.capacity().max(0.0)),
            "isbalanced" => Value::Bool(day.is_balanced()),
            _ => return None,
        };
        Some(Ok(answer))
    }
}

/// The sum of a value of some days.
fn total(days: &[Arc<Day>], value: impl Fn(&Day) -> f64) -> f64 {
    days.iter().fold(0.0, |sum, day| sum + value(day))
}

/// The days for a template.
fn day_values(days: &[Arc<Day>]) -> Value {
    let days = days.iter().map(|day| {
        let view = Value::new_object(DayView(Arc::clone(day)));
        (day.name.as_str(), view)
    });
    Value::Array(days.collect())
}

/// `WeeklyPlannerWeek`.
#[derive(Debug)]
struct Week(Vec<Arc<Day>>);

impl PhpObject for Week {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\PlannerBundle\\Planner\\WeeklyPlannerWeek"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        names(&[
            "getDays",
            "getTotalCapacityHours",
            "getTotalPlannedHours",
            "getTotalTentativeHours",
            "getTotalActualHours",
            "getTentativePercentage",
            "getPlannedPercentage",
            "isOverAllocated",
            "isBalanced",
        ])
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        let days = &self.0;
        let (planned, capacity) = (total(days, Day::planned), total(days, Day::capacity));
        let tentative = total(days, Day::tentative);
        let answer = match name.to_ascii_lowercase().as_str() {
            "getdays" => day_values(days),
            "gettotalcapacityhours" => capacity.into(),
            "gettotalplannedhours" => planned.into(),
            "gettotaltentativehours" => tentative.into(),
            "gettotalactualhours" => total(days, |day| day.actual).into(),
            "gettentativepercentage" => percentage(tentative, capacity),
            "getplannedpercentage" => percentage(planned, capacity),
            "isoverallocated" => Value::Bool(planned > capacity),
            "isbalanced" => Value::Bool((planned - capacity).abs() < TOLERANCE),
            _ => return None,
        };
        Some(Ok(answer))
    }
}

/// The name of an entity.
fn name_of(entity: Option<&Object>) -> Result<Option<String>, Thrown> {
    let name = entity.map(|entity| read(entity, "name")).transpose()?;
    Ok(name.as_ref().and_then(text))
}

/// An entity, or `null`.
fn entity_value(entity: Option<&Object>) -> Value {
    entity.cloned().map_or(Value::Null, Value::Object)
}

/// `WeeklyPlannerGroup`: the activities of a user for one project, one
/// customer or one reservation, or the time off.
#[derive(Debug)]
struct Group {
    key: String,
    customer: Option<Object>,
    project: Option<Object>,
    reservation: Option<Object>,
    customer_name: String,
    project_name: Option<String>,
    /// The position of the reservation.
    position: i64,
    bookings: Vec<Arc<Booking>>,
    /// The days of the row. PHP gets them as an argument.
    days: Vec<Arc<Day>>,
}

impl Group {
    /// `keyFor($activity)`.
    fn key_for(booking: &Booking) -> Result<String, Thrown> {
        let part = |name| -> Result<Option<i64>, Thrown> {
            let part = related(&booking.entity, name)?;
            Ok(part.as_ref().map(id_of).transpose()?.flatten())
        };
        if booking.is_time_off() {
            return Ok(TIME_OFF_KEY.to_owned());
        }
        if let Some(reservation) = part("reservation")? {
            return Ok(format!("r{reservation}"));
        }
        let Some(customer) = part("customer")? else {
            let title = text(&read(&booking.entity, "title")?);
            return Ok(format!("legacy:{}", title.unwrap_or_default()));
        };
        let project = part("project")?.unwrap_or(0);
        Ok(format!("c{customer}:p{project}"))
    }

    /// `createFor($activity)`.
    fn new(key: String, booking: &Booking, days: &[Arc<Day>]) -> Result<Self, Thrown> {
        let [customer, project, reservation] =
            ["customer", "project", "reservation"].map(|name| related(&booking.entity, name));
        let (customer, project, reservation) = (customer?, project?, reservation?);
        let mut name = name_of(customer.as_ref())?;
        if name.is_none() {
            name = name_of(reservation.as_ref())?;
        }
        if name.is_none() {
            name = text(&read(&booking.entity, "title")?);
        }
        let position = reservation.as_ref().map(|found| read(found, "position"));
        Ok(Self {
            key,
            customer_name: name.unwrap_or_default(),
            project_name: name_of(project.as_ref())?,
            position: position.transpose()?.as_ref().map_or(0, to_int),
            customer,
            project,
            reservation,
            bookings: Vec::new(),
            days: days.to_vec(),
        })
    }

    fn is_time_off(&self) -> bool {
        self.key == TIME_OFF_KEY
    }

    /// `sortKey($group)`: the time off, the projects, the reservations.
    fn order(&self) -> Value {
        let kind = match (self.is_time_off(), &self.reservation) {
            (true, _) => 0,
            (_, None) => 1,
            (_, Some(_)) => 2,
        };
        let project = self.project_name.as_deref().unwrap_or_default();
        php_array![kind, self.position, self.customer_name.as_str(), project].into()
    }

    /// `sumHours($days, $tentative)`.
    fn hours(&self, is_tentative: bool) -> f64 {
        let mut sum = 0.0;
        for day in &self.days {
            for booking in &self.bookings {
                if booking.is_tentative() == is_tentative && booking.covers(&day.name) {
                    let hours = day.hours_of(booking);
                    sum += if booking.is_time_off() {
                        hours.min(day.expected)
                    } else {
                        hours
                    };
                }
            }
        }
        sum
    }

    /// `isPlannedTwiceOn($date)`.
    fn is_twice_on(&self, day: &str) -> bool {
        [false, true].into_iter().any(|is_tentative| {
            let bookings = self.bookings.iter().filter(|booking| {
                !booking.is_time_off()
                    && booking.is_tentative() == is_tentative
                    && booking.covers(day)
            });
            bookings.count() > 1
        })
    }

    /// `getJoinableAfter($activity)`.
    fn joinable_after(&self, activity: &Object) -> Result<Value, Thrown> {
        for next in &self.bookings {
            if is_joinable(activity, &next.entity)? {
                return Ok(Value::Object(next.entity.clone()));
            }
        }
        Ok(Value::Null)
    }

    /// `getSegments($days)`: the days, where those with only the same activity
    /// are one segment.
    fn segments(&self) -> Value {
        let mut segments: Vec<(&Day, i64, Vec<&Booking>)> = Vec::new();
        for day in &self.days {
            let bookings = self.bookings.iter().map(|booking| &**booking);
            let covering: Vec<_> = bookings.filter(|found| found.covers(&day.name)).collect();
            if let (Some((_, span, last)), [only]) = (segments.last_mut(), &*covering)
                && matches!(&**last, [before] if before.id == only.id)
            {
                *span += 1;
            } else {
                segments.push((day, 1, covering));
            }
        }
        let segments = segments.into_iter().map(|(day, span, bookings)| {
            let activities = bookings.iter().map(|one| Value::Object(one.entity.clone()));
            Value::Array(php_array![
                "date" => Value::new_object(day.date.clone()),
                "span" => span,
                "activities" => PhpArray::list(activities),
            ])
        });
        Value::Array(PhpArray::list(segments))
    }
}

impl PhpObject for Group {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\PlannerBundle\\Planner\\WeeklyPlannerGroup"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        names(&[
            "getKey",
            "isTimeOff",
            "getReservation",
            "getCustomer",
            "getProject",
            "getCustomerName",
            "getProjectName",
            "getPlannedHours",
            "getTentativeHours",
            "hasTentative",
            "isPlannedTwiceOn",
            "getJoinableAfter",
            "getSegments",
        ])
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let first = arguments.first();
        let answer = match name.to_ascii_lowercase().as_str() {
            "getkey" => self.key.as_str().into(),
            "istimeoff" => Value::Bool(self.is_time_off()),
            "getreservation" => entity_value(self.reservation.as_ref()),
            "getcustomer" => entity_value(self.customer.as_ref()),
            "getproject" => entity_value(self.project.as_ref()),
            "getcustomername" => self.customer_name.as_str().into(),
            "getprojectname" => self
                .project_name
                .as_deref()
                .map_or(Value::Null, Value::from),
            "getplannedhours" => self.hours(false).into(),
            "gettentativehours" => self.hours(true).into(),
            "hastentative" => Value::Bool(self.bookings.iter().any(|one| one.is_tentative())),
            "isplannedtwiceon" => {
                let day = first.and_then(date_of).map(|day| day.format(DAY));
                Value::Bool(day.is_some_and(|day| self.is_twice_on(&day)))
            }
            "getjoinableafter" => {
                let activity = first.and_then(Value::as_object);
                return Some(activity.map_or(Ok(Value::Null), |one| self.joinable_after(one)));
            }
            "getsegments" => self.segments(),
            _ => return None,
        };
        Some(Ok(answer))
    }
}

/// `WeeklyPlannerUserRow`.
#[derive(Debug)]
pub(crate) struct Row {
    pub(crate) user_id: i64,
    pub(crate) user: Object,
    pub(crate) days: Vec<Arc<Day>>,
    /// The activities that the page shows, each once.
    pub(crate) bookings: Vec<Arc<Booking>>,
    /// The hours of an activity of more than one day, also out of the weeks.
    pub(crate) booking_hours: HashMap<i64, f64>,
    /// Today as `Y-m-d`.
    pub(crate) today: String,
}

impl Row {
    /// `getFreeHours()`: the capacity from today that is not planned.
    fn free(&self) -> f64 {
        let days = self.days.iter().filter(|day| day.name >= self.today);
        let free = days.fold(0.0, |sum, day| sum + (day.capacity() - day.planned()));
        round(free, 2)
    }

    /// `getUpcomingTentativeHours()`.
    fn upcoming_tentative(&self) -> f64 {
        let days = self.days.iter().filter(|day| day.name >= self.today);
        round(days.fold(0.0, |sum, day| sum + day.tentative()), 2)
    }

    /// `getGroups()`.
    fn groups(&self) -> Result<Value, Thrown> {
        let mut groups: Vec<Group> = Vec::new();
        for booking in &self.bookings {
            let key = Group::key_for(booking)?;
            let place = groups.iter().position(|group| group.key == key);
            let place = if let Some(place) = place {
                place
            } else {
                groups.push(Group::new(key, booking, &self.days)?);
                groups.len() - 1
            };
            if let Some(group) = groups.get_mut(place) {
                group.bookings.push(Arc::clone(booking));
            }
        }
        groups.sort_by(|one, other| compare(&one.order(), &other.order()));
        let groups = groups.into_iter().map(Value::new_object);
        Ok(Value::Array(PhpArray::list(groups)))
    }

    /// The day with this date.
    fn day(&self, name: &str) -> Option<&Arc<Day>> {
        self.days.iter().find(|day| day.name == name)
    }

    /// `getUncountedDays($activity, $from, $span)`: the positions of the days
    /// off that the activity only crosses.
    fn uncounted_days(&self, arguments: &[Value]) -> Value {
        let [activity, from, span] = arguments else {
            return Value::Array(PhpArray::new());
        };
        let id = activity
            .as_object()
            .and_then(|one| id_of(one).ok().flatten());
        let booking = self.bookings.iter().find(|one| Some(one.id) == id);
        let from = date_of(from).map_or_else(String::new, |from| from.format(DAY));
        let days = self.days.iter().skip_while(|day| day.name != from);
        let span = usize::try_from(to_int(span)).unwrap_or(0);
        let days = iter::zip(0_i64.., days.take(span));
        let uncounted = days.filter(|(_, day)| booking.is_some_and(|one| !day.counts(one)));
        Value::Array(PhpArray::list(
            uncounted.map(|(place, _)| Value::Int(place)),
        ))
    }
}

/// A row for a template.
#[derive(Debug)]
struct RowView(Arc<Row>);

impl PhpObject for RowView {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\PlannerBundle\\Planner\\WeeklyPlannerUserRow"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        names(&[
            "getUser",
            "getBookingHours",
            "getDay",
            "getUncountedDays",
            "getDays",
            "getWeeks",
            "getGroups",
            "getUpcomingTentativeHours",
            "getFreeHours",
        ])
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let row = &*self.0;
        let answer = match name.to_ascii_lowercase().as_str() {
            "getuser" => Value::Object(row.user.clone()),
            "getbookinghours" => {
                let id = arguments.first().and_then(Value::as_object);
                let id = id.and_then(|activity| id_of(activity).ok().flatten());
                let hours = id.and_then(|id| row.booking_hours.get(&id));
                hours.map_or(Value::Null, |hours| (*hours).into())
            }
            "getday" => {
                let day = arguments.first().and_then(date_of);
                let day = day.and_then(|day| row.day(&day.format(DAY)));
                day.map_or(Value::Null, |day| {
                    Value::new_object(DayView(Arc::clone(day)))
                })
            }
            "getuncounteddays" => row.uncounted_days(arguments),
            "getdays" => day_values(&row.days),
            "getweeks" => {
                let weeks = row.days.chunks(DAYS_PER_WEEK);
                let weeks = weeks.map(|days| Value::new_object(Week(days.to_vec())));
                Value::Array(PhpArray::list(weeks))
            }
            "getgroups" => return Some(row.groups()),
            "getupcomingtentativehours" => row.upcoming_tentative().into(),
            "getfreehours" => row.free().into(),
            _ => return None,
        };
        Some(Ok(answer))
    }
}

/// `WeeklyPlannerData`.
#[derive(Debug)]
pub(crate) struct Planner {
    pub(crate) dates: Vec<DateTimeImmutable>,
    pub(crate) rows: Vec<Arc<Row>>,
}

impl Planner {
    /// `sortByFreeHours()`.
    pub(crate) fn sort_by_free_hours(&mut self) {
        self.rows
            .sort_by(|one, other| other.free().total_cmp(&one.free()));
    }

    /// The sum of a value of all days of all users.
    fn total(&self, value: impl Fn(&Day) -> f64) -> Value {
        let rows = self.rows.iter();
        let sum = rows.fold(0.0, |sum, row| sum + total(&row.days, &value));
        sum.into()
    }

    /// The sum of a value of one day of all users.
    fn total_of_day(&self, arguments: &[Value], value: impl Fn(&Day) -> f64) -> Value {
        let day = arguments.first().and_then(date_of);
        let day = day.map_or_else(String::new, |day| day.format(DAY));
        let days = self.rows.iter().filter_map(|row| row.day(&day));
        days.fold(0.0, |sum, day| sum + value(day)).into()
    }
}

impl PhpObject for Planner {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\PlannerBundle\\Planner\\WeeklyPlannerData"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        names(&[
            "getDateHeaders",
            "getRows",
            "getTotalActualHoursForDay",
            "getTotalPlannedHoursForDay",
            "getTotalTentativeHoursForDay",
            "getTotalActualHours",
            "getTotalCapacityHours",
            "getTotalPlannedHours",
            "getTotalTentativeHours",
        ])
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let answer = match name.to_ascii_lowercase().as_str() {
            "getdateheaders" => {
                let dates = self.dates.iter().cloned().map(Value::new_object);
                Value::Array(PhpArray::list(dates))
            }
            "getrows" => {
                let rows = self.rows.iter();
                let rows = rows.map(|row| {
                    let view = Value::new_object(RowView(Arc::clone(row)));
                    (row.user_id, view)
                });
                Value::Array(rows.collect())
            }
            "gettotalactualhoursforday" => self.total_of_day(arguments, |day| day.actual),
            "gettotalplannedhoursforday" => self.total_of_day(arguments, Day::planned),
            "gettotaltentativehoursforday" => self.total_of_day(arguments, Day::tentative),
            "gettotalactualhours" => self.total(|day| day.actual),
            "gettotalcapacityhours" => self.total(Day::capacity),
            "gettotalplannedhours" => self.total(Day::planned),
            "gettotaltentativehours" => self.total(Day::tentative),
            _ => return None,
        };
        Some(Ok(answer))
    }
}
