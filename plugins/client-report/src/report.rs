//! `Report/ReportBuilder.php` and `Report/ReportData.php`: what the client
//! sees.

use std::collections::{BTreeSet, HashSet};

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, id_of, read, read_text, related};
use kimai_rs::doctrine::getters::local_date;
use kimai_rs::repository::query::{Order, State, TimesheetQuery};
use kimai_rs::repository::timesheet;
use kimai_rs::twig::object::view_object;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

use crate::entity::{date, ids};
use crate::numbers::{percent, ratio};

/// The seconds of each name, in the order of the first record.
#[derive(Default)]
struct Ranking(Vec<(String, i64)>);

impl Ranking {
    fn add(&mut self, name: String, seconds: i64) {
        match self.0.iter_mut().find(|(known, _)| *known == name) {
            Some((_, sum)) => *sum += seconds,
            None => self.0.push((name, seconds)),
        }
    }

    /// The names with time, the longest time first.
    fn ranked(mut self) -> Vec<(String, i64)> {
        self.0.retain(|(_, seconds)| *seconds > 0);
        self.0
            .sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
        self.0
    }
}

/// `ReportData`.
pub(crate) struct ReportData {
    /// The records that the client sees. The sums have all records.
    pub entries: Vec<Object>,
    pub total: i64,
    pub billable: i64,
    pub entry_count: usize,
    pub people: usize,
    pub days: usize,
    /// The time to pay, by person and by activity.
    pub per_person: Vec<(String, i64)>,
    pub per_activity: Vec<(String, i64)>,
}

/// The `duration` of a record.
pub(crate) fn duration(record: &Object) -> Result<i64, Thrown> {
    Ok(to_int(&read(record, "duration")?))
}

pub(crate) fn is_billable(record: &Object) -> Result<bool, Thrown> {
    Ok(read(record, "billable")?.is_truthy())
}

/// A day of the report at this time.
fn moment(
    report: &Object,
    property: &str,
    [hour, minute, second]: [i64; 3],
) -> Result<Option<DateTimeImmutable>, Thrown> {
    let day = date(report, property)?;
    day.map(|day| day.set_time(hour, minute, second, 0))
        .transpose()
        .map_err(|error| thrown(&error))
}

/// `fetchEntries($report)`. The query has no viewer: the person who made the
/// link decided what the client can see.
fn entries(database: &RequestDatabase, report: &Object) -> Result<Vec<Object>, Thrown> {
    let mut query = TimesheetQuery::new(None);
    query.base.order = Order::Ascending;
    query.begin = moment(report, "dateStart", [0, 0, 0])?;
    query.end = moment(report, "dateEnd", [23, 59, 59])?;
    query.state = Some(State::Stopped);
    if let Some(project) = related(report, "project")? {
        query.projects = vec![id(&project)?];
    } else if let Some(customer) = related(report, "customer")? {
        query.customers = vec![id(&customer)?];
    }
    query.users = ids(report, "users")?;
    query.activities = ids(report, "activities")?;
    query.tags = ids(report, "tags")?;
    let mut entries = timesheet::find_all(database, &query)?;
    let excluded: HashSet<_> = ids(report, "excludedProjects")?.into_iter().collect();
    if !excluded.is_empty() {
        let projects = entries.iter().map(|entry| {
            let project = related(entry, "project")?;
            project.as_ref().map_or(Ok(None), id_of)
        });
        let projects: Vec<_> = projects.collect::<Result<_, Thrown>>()?;
        let mut projects = projects.into_iter().flatten();
        entries.retain(|_| {
            projects
                .next()
                .is_none_or(|project| !excluded.contains(&project))
        });
    }
    Ok(entries)
}

impl ReportData {
    /// `build($report)`.
    pub(crate) fn new(database: &RequestDatabase, report: &Object) -> Result<Self, Thrown> {
        let entries = entries(database, report)?;
        let (mut total, mut billable) = (0, 0);
        let mut days = BTreeSet::new();
        let (mut per_person, mut per_activity) = (Ranking::default(), Ranking::default());
        let mut visible = Vec::new();
        let shows_all = read(report, "showNonBillable")?.is_truthy();
        for entry in &entries {
            let seconds = duration(entry)?;
            let is_billable = is_billable(entry)?;
            let paid = if is_billable { seconds } else { 0 };
            total += seconds;
            billable += paid;
            if let Some(user) = related(entry, "user")? {
                per_person.add(display_name_of(&user)?, paid);
            }
            if is_billable && let Some(activity) = related(entry, "activity")? {
                per_activity.add(read_text(&activity, "name")?, paid);
            }
            if let Some(begin) = local_date(entry, "begin")? {
                days.insert(begin.format("Y-m-d"));
            }
            if is_billable || shows_all {
                visible.push(entry.clone());
            }
        }
        Ok(Self {
            entry_count: entries.len(),
            entries: visible,
            total,
            billable,
            people: per_person.0.len(),
            days: days.len(),
            per_person: per_person.ranked(),
            per_activity: per_activity.ranked(),
        })
    }

    /// `getNonBillableSeconds()`.
    pub(crate) const fn non_billable(&self) -> i64 {
        self.total - self.billable
    }

    /// `getBillablePercent()`.
    pub(crate) fn percent(&self) -> f64 {
        percent(self.billable, self.total)
    }

    /// `getAverageDailySeconds()`.
    pub(crate) fn per_day(&self) -> Value {
        let days = i64::try_from(self.days).unwrap_or(i64::MAX);
        Value::Int(to_int(&round(ratio(self.billable, days), 0).into()))
    }

    /// The object for the templates.
    pub(crate) fn view(&self) -> Value {
        let ranking = |list: &[(String, i64)]| -> Value {
            let list = list.iter();
            list.map(|(name, seconds)| (name.as_str(), Value::Int(*seconds)))
                .collect::<PhpArray>()
                .into()
        };
        let entries = self.entries.iter().cloned().map(Value::Object);
        view_object(
            "KimaiPlugin\\ClientReportBundle\\Report\\ReportData",
            [
                ("entries", PhpArray::list(entries).into()),
                ("totalSeconds", self.total.into()),
                ("billableSeconds", self.billable.into()),
                ("getNonBillableSeconds", self.non_billable().into()),
                ("hasNonBillable", (self.non_billable() > 0).into()),
                ("getBillablePercent", self.percent().into()),
                (
                    "dayCount",
                    i64::try_from(self.days).unwrap_or(i64::MAX).into(),
                ),
                ("getAverageDailySeconds", self.per_day()),
                ("perPerson", ranking(&self.per_person)),
                ("perActivity", ranking(&self.per_activity)),
            ],
        )
    }
}
