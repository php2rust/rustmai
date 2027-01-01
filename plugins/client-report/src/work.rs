//! `WorkReport/WorkReportBuilder.php`: who worked on what, and for how long.
//!
//! The page, the PDF and the API show the same array, and each sum is made one
//! time. An entry belongs to the day of its begin in the time zone of the
//! report. An entry that still runs is a warning and is in no sum.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, items, read, read_text, related};
use kimai_rs::doctrine::getters::local_date;
use kimai_rs::repository::query::{Order, TimesheetQuery};
use kimai_rs::repository::timesheet;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::{compare, to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_http_kernel::exception::Throwable;

use crate::numbers::{HOUR, hm, hours, percent};
use crate::report::{duration, is_billable};
use crate::request::{DAY, Parser, WorkQuery, ids};

const LONG_ENTRY: i64 = 10 * HOUR;
const LONG_DAY: i64 = 12 * HOUR;
/// `DATE_ATOM`.
pub(crate) const ATOM: &str = "Y-m-d\\TH:i:sP";

/// The seconds and the number of some entries.
#[derive(Default, Clone, Copy)]
struct Sum {
    seconds: i64,
    billable: i64,
    entries: i64,
}

impl Sum {
    const fn add(&mut self, seconds: i64, billable: i64) {
        self.seconds += seconds;
        self.billable += billable;
        self.entries += 1;
    }

    /// `durations($seconds, $billable)`.
    fn durations(self) -> PhpArray {
        let others = self.seconds - self.billable;
        php_array![
            "seconds" => self.seconds,
            "hours" => hours(self.seconds),
            "hm" => hm(self.seconds),
            "billableSeconds" => self.billable,
            "billableHours" => hours(self.billable),
            "billableHm" => hm(self.billable),
            "nonBillableSeconds" => others,
            "nonBillableHm" => hm(others),
        ]
    }
}

/// The entries of a person, a project, a customer, an activity or a tag.
struct Group {
    id: i64,
    /// The values that describe it.
    head: PhpArray,
    sum: Sum,
    /// The seconds of each person of a project, or each project of a person.
    parts: Vec<(i64, i64)>,
}

/// Groups in the order of their first entry.
#[derive(Default)]
struct Groups {
    places: HashMap<i64, usize>,
    all: Vec<Group>,
}

impl Groups {
    /// The group with an id, which a new group gets with its values.
    fn group(&mut self, id: i64, head: impl FnOnce() -> PhpArray) -> &mut Group {
        let place = *self.places.entry(id).or_insert_with(|| {
            self.all.push(Group {
                id,
                head: head(),
                sum: Sum::default(),
                parts: Vec::new(),
            });
            self.all.len() - 1
        });
        &mut self.all[place]
    }

    fn head(&self, id: i64) -> PhpArray {
        let place = self.places.get(&id);
        place.map_or_else(PhpArray::new, |place| self.all[*place].head.clone())
    }

    /// `ranked($items, $total)`.
    fn ranked(mut self, total: i64) -> PhpArray {
        self.all.sort_by_key(|group| Reverse(group.sum.seconds));
        let groups = self.all.into_iter();
        rows(groups.map(|group| {
            let mut row = group.head;
            extend(&mut row, &group.sum.durations());
            row.insert("entries", group.sum.entries.into());
            row.insert("share", percent(group.sum.seconds, total).into());
            row
        }))
    }
}

/// A list of arrays.
pub(crate) fn rows(rows: impl IntoIterator<Item = PhpArray>) -> PhpArray {
    PhpArray::list(rows.into_iter().map(Value::Array))
}

/// Adds the values of another array.
pub(crate) fn extend(array: &mut PhpArray, other: &PhpArray) {
    array.extend(
        other
            .iter()
            .map(|(name, value)| (name.clone(), value.clone())),
    );
}

/// Adds seconds to a part. The parts stay in the order of the first entry.
fn add_part(parts: &mut Vec<(i64, i64)>, id: i64, seconds: i64) {
    match parts.iter_mut().find(|(known, _)| *known == id) {
        Some((_, sum)) => *sum += seconds,
        None => parts.push((id, seconds)),
    }
}

/// `arsort($parts)`.
fn sorted(mut parts: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    parts.sort_by_key(|(_, seconds)| Reverse(*seconds));
    parts
}

/// The id and the name of an entity, or `null`.
fn reference(entity: Option<&Object>) -> Result<Value, Thrown> {
    let Some(entity) = entity else {
        return Ok(Value::Null);
    };
    Ok(php_array!["id" => id(entity)?, "name" => read(entity, "name")?].into())
}

/// The same for a group, which has empty values without an entity.
fn head(entity: Option<&Object>) -> Result<PhpArray, Thrown> {
    if let Value::Array(head) = reference(entity)? {
        Ok(head)
    } else {
        Ok(php_array!["id" => Value::Null, "name" => Value::Null])
    }
}

/// `userRef($user)`.
fn user_reference(user: &Object) -> Result<PhpArray, Thrown> {
    Ok(php_array![
        "id" => id(user)?,
        "username" => read(user, "username")?,
        "name" => display_name_of(user)?,
    ])
}

/// An entry that has ended.
struct Entry {
    id: i64,
    date: String,
    begin: DateTimeImmutable,
    end: Option<DateTimeImmutable>,
    seconds: i64,
    user: PhpArray,
    project: Option<Object>,
    description: String,
}

fn atom(date: Option<&DateTimeImmutable>) -> Value {
    date.map_or(Value::Null, |date| date.format(ATOM).into())
}

fn name_of(entity: Option<&Object>) -> Result<Value, Thrown> {
    entity.map_or(Ok(Value::Null), |entity| read(entity, "name"))
}

impl Entry {
    /// `warning($entry)`.
    fn warning(&self) -> Result<Value, Thrown> {
        Ok(php_array![
            "entryId" => self.id,
            "user" => self.user.clone(),
            "date" => self.date.as_str(),
            "begin" => atom(Some(&self.begin)),
            "end" => atom(self.end.as_ref()),
            "seconds" => self.seconds,
            "hm" => hm(self.seconds),
            "project" => name_of(self.project.as_ref())?,
            "description" => self.description.as_str(),
        ]
        .into())
    }

    /// One of two entries at the same time.
    fn part(&self) -> Result<PhpArray, Thrown> {
        Ok(php_array![
            "id" => self.id,
            "begin" => atom(Some(&self.begin)),
            "end" => atom(self.end.as_ref()),
            "project" => name_of(self.project.as_ref())?,
        ])
    }

    /// It ends on a later day, but not at midnight.
    fn crosses_midnight(&self) -> bool {
        self.end
            .as_ref()
            .is_some_and(|end| end.format(DAY) != self.date && end.format("H:i:s") != "00:00:00")
    }
}

/// `overlaps($list)`: entries of one person at the same time. The list is in
/// the order of the begin, so each one is compared with the latest end.
fn overlaps(entries: &[Entry]) -> Result<Vec<Value>, Thrown> {
    let mut result = Vec::new();
    let mut latest: Option<(i64, &Entry)> = None;
    for entry in entries {
        let Some(end) = entry.end.as_ref().map(DateTimeImmutable::get_timestamp) else {
            continue;
        };
        let begin = entry.begin.get_timestamp();
        if let Some((latest_end, first)) = latest.filter(|(end, _)| begin < *end) {
            let seconds = end.min(latest_end) - begin;
            result.push(Value::Array(php_array![
                "user" => entry.user.clone(),
                "date" => entry.date.as_str(),
                "entryIds" => php_array![first.id, entry.id],
                "seconds" => seconds,
                "hm" => hm(seconds),
                "first" => first.part()?,
                "second" => entry.part()?,
            ]));
        }
        if latest.is_none_or(|(latest_end, _)| end > latest_end) {
            latest = Some((end, entry));
        }
    }
    Ok(result)
}

/// The sums of money in one currency.
#[derive(Default)]
struct Amount {
    currency: String,
    rate: f64,
    billable: f64,
    internal: f64,
}

/// The report while it reads the entries.
struct Report<'a> {
    query: &'a WorkQuery,
    shows_rates: bool,
    now: DateTimeImmutable,
    total: Sum,
    days: BTreeMap<String, Sum>,
    users: Groups,
    /// The seconds of each day of a person.
    user_days: HashMap<i64, BTreeMap<String, i64>>,
    projects: Groups,
    customers: Groups,
    activities: Groups,
    tags: Groups,
    amounts: Vec<Amount>,
    /// The entries for the answer, and those of each person in the order of
    /// the first one.
    rows: Vec<Value>,
    people: Vec<(i64, Vec<Entry>)>,
    running: Vec<Value>,
    without_description: Vec<Value>,
    long_entries: Vec<Value>,
    over_midnight: Vec<Value>,
}

impl<'a> Report<'a> {
    fn new(query: &'a WorkQuery, shows_rates: bool) -> Result<Self, Thrown> {
        let mut days = BTreeMap::new();
        let mut day = query.range.begin.clone();
        while day.get_timestamp() <= query.range.end.get_timestamp() {
            days.insert(day.format(DAY), Sum::default());
            day = day.modify("+1 day").map_err(|error| thrown(&error))?;
        }
        Ok(Self {
            query,
            shows_rates,
            now: now(&query.zone),
            total: Sum::default(),
            days,
            users: Groups::default(),
            user_days: HashMap::new(),
            projects: Groups::default(),
            customers: Groups::default(),
            activities: Groups::default(),
            tags: Groups::default(),
            amounts: Vec::new(),
            rows: Vec::new(),
            people: Vec::new(),
            running: Vec::new(),
            without_description: Vec::new(),
            long_entries: Vec::new(),
            over_midnight: Vec::new(),
        })
    }

    fn add(&mut self, record: &Object) -> Result<(), Thrown> {
        let local = |property| -> Result<_, Thrown> {
            let date = local_date(record, property)?;
            Ok(date.map(|date| date.set_timezone(&self.query.zone)))
        };
        let (Some(user), Some(begin)) = (related(record, "user")?, local("begin")?) else {
            return Ok(());
        };
        let end = local("end")?;
        let project = related(record, "project")?;
        let date = begin.format(DAY);
        let reference = user_reference(&user)?;
        if end.is_none() {
            let elapsed = self.now.get_timestamp() - begin.get_timestamp();
            self.running.push(Value::Array(php_array![
                "entryId" => id(record)?,
                "user" => reference,
                "date" => date,
                "begin" => atom(Some(&begin)),
                "elapsedSeconds" => elapsed.max(0),
                "project" => name_of(project.as_ref())?,
                "description" => read(record, "description")?,
            ]));
            return Ok(());
        }
        let description = read_text(record, "description")?;
        let entry = Entry {
            id: id(record)?,
            date,
            begin,
            end,
            seconds: duration(record)?.max(0),
            user: reference,
            project,
            description: crate::request::trim(&description).to_owned(),
        };
        self.add_entry(record, &entry, id(&user)?)?;
        self.warn(&entry)?;
        let user = id(&user)?;
        match self.people.iter_mut().find(|(known, _)| *known == user) {
            Some((_, entries)) => entries.push(entry),
            None => self.people.push((user, vec![entry])),
        }
        Ok(())
    }

    fn add_entry(&mut self, record: &Object, entry: &Entry, user: i64) -> Result<(), Thrown> {
        let seconds = entry.seconds;
        let is_billable = is_billable(record)?;
        let billable = if is_billable { seconds } else { 0 };
        self.total.add(seconds, billable);
        // The filter of the dates never gives an entry of another day.
        let Some(day) = self.days.get_mut(&entry.date) else {
            let message = format!(
                "Entry {} begins on {}, outside the report period.",
                entry.id, entry.date
            );
            return Err(Thrown::new("LogicException", message.as_str(), 0));
        };
        day.add(seconds, billable);

        let project = entry.project.as_ref();
        let customer = project.map(|project| related(project, "customer"));
        let customer = customer.transpose()?.flatten();
        let customer = customer.as_ref();
        let activity = related(record, "activity")?;
        let activity = activity.as_ref();
        let key = |entity: Option<&Object>| entity.map_or(Ok(0), id);

        let project_id = key(project)?;
        let person = self.users.group(user, || entry.user.clone());
        person.sum.add(seconds, billable);
        add_part(&mut person.parts, project_id, seconds);
        let days = self.user_days.entry(user).or_default();
        *days.entry(entry.date.clone()).or_default() += seconds;

        let mut project_head = head(project)?;
        project_head.insert("customer", reference(customer)?);
        let group = self.projects.group(project_id, || project_head);
        group.sum.add(seconds, billable);
        add_part(&mut group.parts, user, seconds);

        for (groups, entity) in [
            (&mut self.customers, customer),
            (&mut self.activities, activity),
        ] {
            let head = head(entity)?;
            let group = groups.group(key(entity)?, || head);
            group.sum.add(seconds, billable);
        }
        let tags = items(record, "tags")?;
        for tag in &tags {
            let head = head(Some(tag))?;
            let group = self.tags.group(id(tag)?, || head);
            group.sum.add(seconds, billable);
        }

        let mut row = php_array![
            "id" => entry.id,
            "date" => entry.date.as_str(),
            "begin" => atom(Some(&entry.begin)),
            "end" => atom(entry.end.as_ref()),
            "seconds" => seconds,
            "hm" => hm(seconds),
            "user" => entry.user.clone(),
            "customer" => reference(customer)?,
            "project" => reference(project)?,
            "activity" => reference(activity)?,
            "description" => entry.description.as_str(),
            "tags" => PhpArray::list(
                tags.iter().map(|tag| read(tag, "name")).collect::<Result<Vec<_>, _>>()?,
            ),
            "billable" => is_billable,
            "exported" => read(record, "exported")?.is_truthy(),
        ];
        if self.shows_rates {
            let currency = customer.map(|customer| read_text(customer, "currency"));
            let currency = currency.transpose()?.unwrap_or_default();
            self.add_rates(record, &mut row, is_billable, currency)?;
        }
        let mut own = PhpArray::new();
        for field in items(record, "meta")? {
            if read(&field, "visible")?.is_truthy() {
                own.insert(read_text(&field, "name")?.as_str(), read(&field, "value")?);
            }
        }
        if !own.is_empty() {
            row.insert("meta", own.into());
        }
        self.rows.push(Value::Array(row));
        Ok(())
    }

    fn add_rates(
        &mut self,
        record: &Object,
        row: &mut PhpArray,
        is_billable: bool,
        currency: String,
    ) -> Result<(), Thrown> {
        let rate = to_float(&read(record, "rate")?);
        let internal = read(record, "internalRate")?;
        let known = self.amounts.iter().position(|sum| sum.currency == currency);
        let place = known.unwrap_or(self.amounts.len());
        if known.is_none() {
            self.amounts.push(Amount {
                currency: currency.clone(),
                ..Amount::default()
            });
        }
        let amount = &mut self.amounts[place];
        amount.rate += rate;
        amount.internal += to_float(&internal);
        if is_billable {
            amount.billable += rate;
        }
        row.insert("rate", rate.into());
        row.insert("internalRate", internal);
        row.insert("hourlyRate", read(record, "hourlyRate")?);
        row.insert("fixedRate", read(record, "fixedRate")?);
        row.insert("currency", currency.into());
        Ok(())
    }

    fn warn(&mut self, entry: &Entry) -> Result<(), Thrown> {
        if entry.description.is_empty() {
            self.without_description.push(entry.warning()?);
        }
        if entry.seconds > LONG_ENTRY {
            self.long_entries.push(entry.warning()?);
        }
        if entry.crosses_midnight() {
            self.over_midnight.push(entry.warning()?);
        }
        Ok(())
    }

    /// The days on which a person worked very long.
    fn long_days(&self) -> Vec<Value> {
        let mut result = Vec::new();
        for user in &self.users.all {
            // PHP has the days in the order of the entries, which is the same.
            for (date, seconds) in self.user_days.get(&user.id).into_iter().flatten() {
                if *seconds > LONG_DAY {
                    result.push(Value::Array(php_array![
                        "user" => user.head.clone(),
                        "date" => date.as_str(),
                        "seconds" => *seconds,
                        "hm" => hm(*seconds),
                    ]));
                }
            }
        }
        result
    }

    fn warnings(&mut self) -> Result<[(&'static str, Vec<Value>); 6], Thrown> {
        let mut overlapping = Vec::new();
        for (_, entries) in &self.people {
            overlapping.extend(overlaps(entries)?);
        }
        let long_days = self.long_days();
        Ok([
            ("running", std::mem::take(&mut self.running)),
            (
                "missingDescription",
                std::mem::take(&mut self.without_description),
            ),
            ("overlaps", overlapping),
            ("longEntries", std::mem::take(&mut self.long_entries)),
            ("longDays", long_days),
            ("crossMidnight", std::mem::take(&mut self.over_midnight)),
        ])
    }

    /// `assertConsistent()`: the sum of each part must be the total. A report
    /// with wrong numbers must not go to a reader.
    fn check(&self) -> Result<(), Thrown> {
        let days: Vec<_> = self.days.values().copied().collect();
        let sums =
            |groups: &Groups| -> Vec<Sum> { groups.all.iter().map(|group| group.sum).collect() };
        for (name, sums) in [
            ("days", days),
            ("users", sums(&self.users)),
            ("projects", sums(&self.projects)),
            ("customers", sums(&self.customers)),
            ("activities", sums(&self.activities)),
        ] {
            let seconds: i64 = sums.iter().map(|sum| sum.seconds).sum();
            let billable: i64 = sums.iter().map(|sum| sum.billable).sum();
            if (seconds, billable) != (self.total.seconds, self.total.billable) {
                let message = format!(
                    "Work report is inconsistent: {name} add up to {seconds} seconds, the total is {}.",
                    self.total.seconds
                );
                return Err(Thrown::new("LogicException", message.as_str(), 0));
            }
        }
        Ok(())
    }

    /// `days($days)`.
    fn day_rows(&self) -> Result<PhpArray, Thrown> {
        let days = self.days.iter().map(|(date, sum)| {
            let day = DateTimeImmutable::new(date, None).map_err(|error| thrown(&error))?;
            let mut row = php_array![
                "date" => date.as_str(),
                "weekday" => to_int(&day.format("N").into()),
            ];
            extend(&mut row, &sum.durations());
            row.insert("entries", sum.entries.into());
            Ok(row)
        });
        Ok(rows(days.collect::<Result<Vec<_>, Thrown>>()?))
    }

    /// `users($users, $projects, $total)`.
    fn user_rows(&mut self) -> PhpArray {
        let mut users = std::mem::take(&mut self.users.all);
        let order = |group: &Group, other: &Group| {
            let [name, other_name] =
                [group, other].map(|group| group.head.get(&"name".into()).cloned());
            let names = compare(&name.unwrap_or_default(), &other_name.unwrap_or_default());
            other.sum.seconds.cmp(&group.sum.seconds).then(names)
        };
        users.sort_by(order);
        rows(users.into_iter().map(|user| {
            let projects = sorted(user.parts).into_iter().map(|(project, seconds)| {
                let mut row = self.projects.head(project);
                let customer = row.get(&"customer".into());
                let customer = customer.and_then(Value::as_array);
                let customer = customer.and_then(|customer| customer.get(&"name".into()));
                let customer = customer.cloned().unwrap_or_default();
                row.insert("customer", customer);
                row.insert("seconds", seconds.into());
                row.insert("hm", hm(seconds).into());
                row
            });
            let projects = rows(projects);
            let days = self.user_days.remove(&user.id).unwrap_or_default();
            let days = days.iter();
            let days = days.map(|(date, seconds)| (date.as_str(), Value::Int(*seconds)));
            let days: PhpArray = days.collect();
            let mut row = user.head;
            extend(&mut row, &user.sum.durations());
            row.insert("entries", user.sum.entries.into());
            row.insert(
                "share",
                percent(user.sum.seconds, self.total.seconds).into(),
            );
            row.insert("days", days.into());
            row.insert("projects", projects.into());
            row
        }))
    }

    /// `projects($projects, $users, $total)`. The result also has the values
    /// of the persons, so it comes before `user_rows()`.
    fn project_rows(&self) -> PhpArray {
        let mut projects: Vec<_> = self.projects.all.iter().collect();
        projects.sort_by_key(|group| Reverse(group.sum.seconds));
        rows(projects.into_iter().map(|project| {
            let parts = sorted(project.parts.clone()).into_iter();
            let users = rows(parts.map(|(user, seconds)| {
                let mut row = self.users.head(user);
                row.insert("seconds", seconds.into());
                row.insert("hm", hm(seconds).into());
                row
            }));
            let mut row = project.head.clone();
            extend(&mut row, &project.sum.durations());
            row.insert("entries", project.sum.entries.into());
            row.insert(
                "share",
                percent(project.sum.seconds, self.total.seconds).into(),
            );
            row.insert("users", users.into());
            row
        }))
    }

    /// The name of the period, the filters and the rules.
    fn meta(&self) -> Result<PhpArray, Thrown> {
        let query = self.query;
        let mut filters = PhpArray::new();
        for (name, entities) in query.filters.lists() {
            let entities = entities.iter();
            let entities: Result<Vec<Value>, Thrown> = if name == "users" {
                entities
                    .map(|user| user_reference(user).map(Value::Array))
                    .collect()
            } else {
                entities.map(|entity| reference(Some(entity))).collect()
            };
            filters.insert(name, PhpArray::list(entities?).into());
        }
        let is_billable = query.filters.is_billable;
        filters.insert("billable", is_billable.map_or(Value::Null, Value::Bool));
        Ok(php_array![
            "generatedAt" => atom(Some(&self.now)),
            "timezone" => query.zone.get_name(),
            "period" => query.period.as_deref().map_or(Value::Null, Value::from),
            "begin" => query.range.begin.format(DAY),
            "end" => query.range.end.format(DAY),
            "days" => query.range.days(),
            "filters" => filters,
            "ratesIncluded" => self.shows_rates,
            "rules" => php_array![
                "Durations are whole seconds; hm strings are cut to full minutes, hours are rounded to 2 decimals.",
                "An entry counts on the day it begins, in the report timezone.",
                "Running entries are listed under warnings.running and are not part of any total.",
                "Tag totals overlap: an entry with two tags counts under both.",
            ],
        ])
    }

    fn finish(mut self) -> Result<PhpArray, Thrown> {
        self.check()?;
        let warnings = self.warnings()?;
        let count = |list: usize| i64::try_from(list).unwrap_or(i64::MAX);
        let total = self.total;
        let mut totals = total.durations();
        let worked = self.days.values().filter(|day| day.entries > 0);
        totals.insert("entries", total.entries.into());
        totals.insert("users", count(self.users.all.len()).into());
        totals.insert("daysWithTime", count(worked.count()).into());
        totals.insert("runningExcluded", count(warnings[0].1.len()).into());
        let projects = self.project_rows();
        let mut report = php_array![
            "meta" => self.meta()?,
            "totals" => totals,
            "days" => self.day_rows()?,
            "users" => self.user_rows(),
            "projects" => projects,
            "customers" => self.customers.ranked(total.seconds),
            "activities" => self.activities.ranked(total.seconds),
            "tags" => self.tags.ranked(total.seconds),
        ];
        let number: usize = warnings.iter().map(|(_, list)| list.len()).sum();
        let warnings = warnings.into_iter();
        let warnings = warnings.map(|(name, list)| (name, Value::Array(PhpArray::list(list))));
        report.insert("warnings", warnings.collect::<PhpArray>().into());
        report.insert("warningCount", count(number).into());
        report.insert(
            "integrity",
            php_array![
                "ok" => true,
                "entriesCounted" => total.entries,
                "sumOfEntrySeconds" => total.seconds,
                "checked" => php_array![
                    "users", "days", "projects", "customers", "activities", "entries",
                ],
            ]
            .into(),
        );
        if self.shows_rates {
            let amounts = self.amounts.into_iter().map(|amount| {
                php_array![
                    "currency" => amount.currency,
                    "rate" => round(amount.rate, 2),
                    "billableRate" => round(amount.billable, 2),
                    "internalRate" => round(amount.internal, 2),
                ]
            });
            report.insert("amounts", rows(amounts).into());
        }
        if self.query.has_entries {
            report.insert("entries", PhpArray::list(self.rows).into());
        }
        Ok(report)
    }
}

fn now(zone: &DateTimeZone) -> DateTimeImmutable {
    DateTimeImmutable::now().set_timezone(zone)
}

/// `fetch($query, $viewer)`.
fn records(
    database: &RequestDatabase,
    parser: &Parser<'_>,
    query: &WorkQuery,
) -> Result<Vec<Object>, Thrown> {
    let filters = &query.filters;
    let mut users = ids(&filters.users)?;
    for team in &filters.teams {
        for member in items(team, "members")? {
            if let Some(user) = related(&member, "user")? {
                users.push(id(&user)?);
            }
        }
    }
    // A team without members gives no entries, not those of all users.
    if !filters.teams.is_empty() && users.is_empty() {
        return Ok(Vec::new());
    }
    let mut known = HashSet::new();
    users.retain(|user| known.insert(*user));
    let mut records = TimesheetQuery::new(Some(parser.viewer().clone()));
    records.base.order = Order::Ascending;
    records.begin = Some(query.range.begin.clone());
    records.end = Some(query.range.end.clone());
    records.users = users;
    records.customers = ids(&filters.customers)?;
    records.projects = ids(&filters.projects)?;
    records.activities = ids(&filters.activities)?;
    records.tags = ids(&filters.tags)?;
    records.is_billable = filters.is_billable;
    timesheet::find_all(database, &records)
}

/// `canSeeRates($query, $viewer)`.
fn shows_rates(parser: &Parser<'_>, query: &WorkQuery) -> Result<bool, Throwable> {
    if parser.services.is_granted("view_rate_other_timesheet")? {
        return Ok(true);
    }
    let users = ids(&query.filters.users).map_err(kimai_rs::error::throwable)?;
    Ok(users == [parser.user.id()] && parser.services.is_granted("view_rate_own_timesheet")?)
}

/// `build($query, $viewer)`.
pub(crate) fn build(parser: &Parser<'_>, query: &WorkQuery) -> Result<PhpArray, Throwable> {
    let shows_rates = shows_rates(parser, query)?;
    let build = || {
        let mut report = Report::new(query, shows_rates)?;
        for record in records(&parser.services.database, parser, query)? {
            report.add(&record)?;
        }
        report.finish()
    };
    build().map_err(kimai_rs::error::throwable)
}
