//! `Import/Importer.php` and `Repository/ImportedPlanningRepository.php`:
//! writes a [`Plan`] into the planner.
//!
//! A new import changes only what is different:
//!
//! - what Forecast did not change stays, with the changes that users made here;
//! - a changed assignment gets new plans in the period;
//! - an assignment that does not exist any more loses its plans;
//! - an assignment without a decision keeps them.
//!
//! The days before and after the period stay as they are.

use std::collections::HashSet;

use indexmap::IndexMap;
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, read_text, related, text, write};
use kimai_rs::repository::objects;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use planner::entity::{
    DAY, PLANNED_ACTIVITY, copy_planning, dates, hours_per_day, is_on, midnight, new_activity,
    set_date, set_reservation, set_tentative, set_time_off,
};

use crate::data::each_day;
use crate::entity::{IMPORTED, now};
use crate::plan::{GROUP_PREFIX, Plan, Planned};
use crate::reservation::{Reservations, has_planner};
use crate::target::Kind;

/// The first and the last day of a part.
type Days = [String; 2];

/// What happens to an assignment.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Status {
    Created,
    Updated,
    Removed,
    Unchanged,
}

impl Status {
    pub(crate) const ALL: [Self; 4] =
        [Self::Created, Self::Updated, Self::Removed, Self::Unchanged];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Removed => "removed",
            Self::Unchanged => "unchanged",
        }
    }
}

/// An imported plan that an import takes away.
pub(crate) struct RemovedPlan {
    pub(crate) user: (i64, String),
    pub(crate) label: String,
    pub(crate) days: Days,
    pub(crate) hours: Option<f64>,
    pub(crate) is_time_off: bool,
}

/// `ImportResult`.
#[derive(Default)]
pub(crate) struct ImportResult {
    pub(crate) statuses: IndexMap<i64, Status>,
    pub(crate) plans_created: usize,
    pub(crate) plans_removed: usize,
    pub(crate) plans_shortened: usize,
    pub(crate) removed: Vec<RemovedPlan>,
}

/// A number for a template.
pub(crate) fn number(number: usize) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

impl ImportResult {
    /// The number of assignments with this status.
    pub(crate) fn count(&self, status: Status) -> usize {
        let statuses = self.statuses.values();
        statuses.filter(|one| **one == status).count()
    }

    /// `hasChanges()`.
    fn has_changes(&self) -> bool {
        let mut statuses = self.statuses.values();
        statuses.any(|status| *status != Status::Unchanged)
    }

    /// The numbers of assignments by their status.
    pub(crate) fn counts(&self) -> PhpArray {
        let counts = Status::ALL.map(|status| (status.name(), number(self.count(status))));
        PhpArray::from_iter(counts)
    }

    pub(crate) fn value(&self) -> Value {
        let mut value = self.counts();
        value.union(&php_array![
            "hasChanges" => self.has_changes(),
            "planningsCreated" => number(self.plans_created),
            "planningsRemoved" => number(self.plans_removed),
            "planningsShortened" => number(self.plans_shortened),
        ]);
        value.into()
    }
}

/// `ImportedPlanning`: a plan that an import made. The link stays when a user
/// deletes the plan, so that the next import does not make it again.
struct Link {
    entity: Object,
    assignment: i64,
    activity: Option<Object>,
    days: Days,
    fingerprint: String,
}

/// The imported plans of the assignments.
struct Known {
    links: IndexMap<i64, Vec<Link>>,
    /// The second part of a plan that a user divided has no link.
    parts: IndexMap<i64, Vec<Object>>,
}

/// The day in a property.
fn day_of(entity: &Object, property: &str) -> Result<String, Thrown> {
    let date = date_of(&read(entity, property)?);
    Ok(date.map_or_else(String::new, |date| date.format(DAY)))
}

/// The first and the last day of a plan.
fn days_of(activity: &Object) -> Result<Option<Days>, Thrown> {
    let days = dates(activity)?;
    Ok(days.map(|days| days.map(|day| day.format(DAY))))
}

/// `findAllByAssignment()`.
fn links(database: &RequestDatabase) -> Result<IndexMap<i64, Vec<Link>>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["i".into(), "a".into()])?
        .from(IMPORTED, "i", None)?
        .left_join("i.plannedActivity", "a", None, None, None)?
        .order_by("i.id", Some("ASC".into()))?;
    let mut links: IndexMap<i64, Vec<Link>> = IndexMap::new();
    for entity in objects(&builder)? {
        let assignment = to_int(&read(&entity, "forecastAssignmentId")?);
        links.entry(assignment).or_default().push(Link {
            assignment,
            activity: related(&entity, "plannedActivity")?,
            days: [day_of(&entity, "partBegin")?, day_of(&entity, "partEnd")?],
            fingerprint: read_text(&entity, "fingerprint")?,
            entity,
        });
    }
    Ok(links)
}

/// `findUnlinkedParts()`. Such a part has the same work as an imported plan and
/// is in its days, or it has the series of an assignment.
fn parts(database: &RequestDatabase) -> Result<IndexMap<i64, Vec<Object>>, Thrown> {
    let has_no_link =
        format!("NOT EXISTS (SELECT i2.id FROM {IMPORTED} i2 WHERE i2.plannedActivity = a)");
    let mut parts: IndexMap<i64, Vec<Object>> = IndexMap::new();
    let mut seen = HashSet::new();
    let mut add = |assignment: i64, activity: Object| -> Result<(), Thrown> {
        if seen.insert(id(&activity)?) {
            parts.entry(assignment).or_default().push(activity);
        }
        Ok(())
    };

    let same = |name: &str| {
        let both_empty = format!("(a.{name} IS NULL AND la.{name} IS NULL)");
        Value::from(format!("(a.{name} = la.{name} OR {both_empty})"))
    };
    let other = Some("a.user = la.user AND a.id <> la.id".into());
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec![
            "a".into(),
            "l.forecastAssignmentId AS assignment".into(),
        ])?
        .from(IMPORTED, "l", None)?
        .join("l.plannedActivity", "la", None, None, None)?
        .join(PLANNED_ACTIVITY, "a", Some("WITH"), other, None)?
        .and_where(vec![
            same("customer"),
            same("project"),
            "a.begin >= l.partBegin".into(),
            "a.end <= l.partEnd".into(),
            has_no_link.as_str().into(),
            same("reservation"),
        ])?;
    let rows = run_now(builder.get_query()?.get_result(1))?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    for row in rows.filter_map(Value::as_array) {
        let assignment = row.get(&"assignment".into()).map_or(0, to_int);
        if let Some(activity) = row.get(&0.into()).and_then(Value::as_object) {
            add(assignment, activity.clone())?;
        }
    }

    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["a".into()])?
        .from(PLANNED_ACTIVITY, "a", None)?
        .and_where(vec!["a.recurrenceGroup LIKE :prefix".into()])?
        .and_where(vec![has_no_link.into()])?
        .set_parameter("prefix", format!("{GROUP_PREFIX}%"), None);
    for activity in objects(&builder)? {
        let group = read_text(&activity, "recurrenceGroup")?;
        // `idFromGroup($group)`.
        let number = group.strip_prefix(GROUP_PREFIX).unwrap_or_default();
        let is_number = number.bytes().all(|byte| byte.is_ascii_digit());
        if let Some(assignment) = number.parse().ok().filter(|_| is_number) {
            add(assignment, activity)?;
        }
    }
    Ok(parts)
}

/// `countPlannings()`.
pub(crate) fn count(database: &RequestDatabase) -> Result<i64, Thrown> {
    if !has_planner() {
        return Ok(0);
    }
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["COUNT(i.id)".into()])?
        .from(IMPORTED, "i", None)?
        .and_where(vec!["i.plannedActivity IS NOT NULL".into()])?;
    run_now(builder.get_query()?.get_single_scalar_result()).map(|count| to_int(&count))
}

impl Known {
    fn new(database: &RequestDatabase) -> Result<Self, Thrown> {
        if !has_planner() {
            return Ok(Self {
                links: IndexMap::new(),
                parts: IndexMap::new(),
            });
        }
        Ok(Self {
            links: links(database)?,
            parts: parts(database)?,
        })
    }

    fn links(&self, assignment: i64) -> &[Link] {
        self.links.get(&assignment).map_or(&[], Vec::as_slice)
    }

    fn parts(&self, assignment: i64) -> &[Object] {
        self.parts.get(&assignment).map_or(&[], Vec::as_slice)
    }
}

fn overlaps([begin, end]: &Days, [first, last]: &Days) -> bool {
    end >= first && begin <= last
}

/// A day some days later or earlier.
fn moved(day: &str, modifier: &str) -> Result<String, Thrown> {
    Ok(modify(&midnight(day)?, modifier)?.format(DAY))
}

/// `outside($begin, $end, $plan)`: the days before and after the period, or
/// nothing if the days are not in the period.
fn outside(days: &Days, period: &Days) -> Result<Option<Vec<Days>>, Thrown> {
    if !overlaps(days, period) {
        return Ok(None);
    }
    let ([begin, end], [first, last]) = (days, period);
    let mut remaining = Vec::new();
    if begin < first {
        remaining.push([begin.clone(), moved(first, "-1 day")?]);
    }
    if end > last {
        remaining.push([moved(last, "+1 day")?, end.clone()]);
    }
    Ok(Some(remaining))
}

/// `isUnchanged($relevant, $assignment)`: each of its days had a plan.
fn is_unchanged(links: &[&Link], planned: &Planned) -> Result<bool, Thrown> {
    let mut covered = HashSet::new();
    for link in links {
        if link.fingerprint != planned.fingerprint {
            return Ok(false);
        }
        covered.extend(each_day(&link.days)?.iter().map(|day| day.format(DAY)));
    }
    for part in &planned.parts {
        let days = each_day(part)?;
        if !days.iter().all(|day| covered.contains(&day.format(DAY))) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `label($activity)`.
fn label(activity: &Object) -> Result<String, Thrown> {
    let name = |part: &str| -> Result<Option<String>, Thrown> {
        let part = related(activity, part)?;
        let name = part.map(|part| read(&part, "name")).transpose()?;
        Ok(name.as_ref().and_then(text))
    };
    if let Some(name) = name("reservation")? {
        return Ok(name);
    }
    let customer = name("customer")?.unwrap_or_default();
    Ok(match name("project")? {
        Some(project) => format!("{customer} / {project}"),
        None => customer,
    })
}

/// `describe(...)`: a plan that the import takes away, with its days in the
/// period.
fn describe(activity: &Object, period: &Days) -> Result<Option<RemovedPlan>, Thrown> {
    let Some([begin, end]) = days_of(activity)?.filter(|days| overlaps(days, period)) else {
        return Ok(None);
    };
    let Some(user) = related(activity, "user")? else {
        return Ok(None);
    };
    let [first, last] = period;
    Ok(Some(RemovedPlan {
        user: (id(&user)?, display_name_of(&user)?),
        label: label(activity)?,
        days: [begin.max(first.clone()), end.min(last.clone())],
        hours: hours_per_day(activity)?,
        is_time_off: is_on(activity, "timeOff")?,
    }))
}

fn set_days(activity: &Object, [begin, end]: &Days) -> Result<(), Thrown> {
    set_date(activity, "begin", &midnight(begin)?)?;
    set_date(activity, "end", &midnight(end)?)
}

/// `moveTo($begin, $end)`.
fn move_link(link: &Object, [begin, end]: &Days) -> Result<(), Thrown> {
    write(link, "partBegin", Value::new_object(midnight(begin)?))?;
    write(link, "partEnd", Value::new_object(midnight(end)?))
}

/// `new ImportedPlanning(...)`.
fn new_link(
    assignment: i64,
    activity: &Object,
    days: &Days,
    fingerprint: &str,
) -> Result<Object, Thrown> {
    let link = construct(IMPORTED, &[])?;
    write(&link, "forecastAssignmentId", assignment.into())?;
    write(&link, "plannedActivity", Value::Object(activity.clone()))?;
    move_link(&link, days)?;
    write(&link, "fingerprint", fingerprint.into())?;
    write(&link, "importedAt", now())?;
    Ok(link)
}

/// Writes the plans, or only counts what it would write.
pub(crate) struct Importer<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) reservations: &'a Reservations<'a>,
    pub(crate) is_dry_run: bool,
}

impl Importer<'_> {
    /// `import($plan, $dryRun)`.
    pub(crate) fn import(&self, plan: &Plan) -> Result<ImportResult, Thrown> {
        let known = Known::new(self.database)?;
        let mut result = ImportResult::default();
        for (id, planned) in &plan.assignments {
            let links = known.links(*id).iter();
            let links: Vec<_> = links
                .filter(|link| overlaps(&link.days, &plan.range))
                .collect();
            if !links.is_empty() && is_unchanged(&links, planned)? {
                result.statuses.insert(*id, Status::Unchanged);
                continue;
            }
            let mut is_new = links.is_empty();
            for part in known.parts(*id) {
                let days = days_of(part)?;
                is_new = is_new && !days.is_some_and(|days| overlaps(&days, &plan.range));
            }
            let status = if is_new {
                Status::Created
            } else {
                Status::Updated
            };
            result.statuses.insert(*id, status);
            self.clear(&known, *id, &plan.range, &mut result)?;
            self.create(planned, &mut result)?;
        }
        self.remove_old(&known, plan, &mut result)?;
        if !self.is_dry_run {
            run_now(self.database.manager()?.flush())?;
        }
        Ok(result)
    }

    /// Removes the plans of the assignments that are not in the plan.
    fn remove_old(
        &self,
        known: &Known,
        plan: &Plan,
        result: &mut ImportResult,
    ) -> Result<(), Thrown> {
        let others = known.parts.keys();
        let others = others.filter(|id| !known.links.contains_key(*id));
        for id in known.links.keys().chain(others) {
            if plan.assignments.contains_key(id) || plan.unresolved.contains(id) {
                continue;
            }
            let linked = known.links(*id).iter();
            let linked = linked.filter_map(|link| link.activity.as_ref());
            for activity in linked.chain(known.parts(*id)) {
                result.removed.extend(describe(activity, &plan.range)?);
            }
            let before = result.plans_removed + result.plans_shortened;
            self.clear(known, *id, &plan.range, result)?;
            if result.plans_removed + result.plans_shortened > before {
                result.statuses.insert(*id, Status::Removed);
            }
        }
        Ok(())
    }

    fn persist(&self, entity: &Object) -> Result<(), Thrown> {
        self.database.manager()?.persist(entity)
    }

    /// Deletes an entity, if this import writes.
    fn delete(&self, entity: &Object) -> Result<(), Thrown> {
        if self.is_dry_run {
            return Ok(());
        }
        run_now(self.database.manager()?.remove(entity))
    }

    /// `clear(...)`: takes the plans of an assignment out of the period.
    fn clear(
        &self,
        known: &Known,
        assignment: i64,
        period: &Days,
        result: &mut ImportResult,
    ) -> Result<(), Thrown> {
        for link in known.links(assignment) {
            if let Some(activity) = &link.activity {
                self.cut(activity, Some(link), period, result)?;
                continue;
            }
            // A user deleted the plan. Its days outside the period stay known.
            match outside(&link.days, period)?.as_deref() {
                Some([]) => self.delete(&link.entity)?,
                Some([days, ..]) if !self.is_dry_run => {
                    move_link(&link.entity, days)?;
                    self.persist(&link.entity)?;
                }
                None | Some(_) => {}
            }
        }
        for part in known.parts(assignment) {
            self.cut(part, None, period, result)?;
        }
        Ok(())
    }

    /// `cut(...)`: removes the days of a plan in the period.
    fn cut(
        &self,
        activity: &Object,
        link: Option<&Link>,
        period: &Days,
        result: &mut ImportResult,
    ) -> Result<(), Thrown> {
        let Some(days) = days_of(activity)? else {
            return Ok(());
        };
        let Some(remaining) = outside(&days, period)? else {
            return Ok(());
        };
        let Some(first) = remaining.first() else {
            result.plans_removed += 1;
            if let Some(link) = link {
                self.delete(&link.entity)?;
            }
            return self.delete(activity);
        };
        result.plans_shortened += 1;
        if self.is_dry_run {
            return Ok(());
        }
        if let Some(after) = remaining.get(1) {
            let copy = copy(activity)?;
            set_days(&copy, after)?;
            self.persist(&copy)?;
            if let Some(link) = link {
                let link = new_link(link.assignment, &copy, after, &link.fingerprint)?;
                self.persist(&link)?;
            }
        }
        set_days(activity, first)?;
        self.persist(activity)?;
        if let Some(link) = link {
            move_link(&link.entity, first)?;
            self.persist(&link.entity)?;
        }
        Ok(())
    }

    /// `create($assignment, $result, $dryRun)`.
    fn create(&self, planned: &Planned, result: &mut ImportResult) -> Result<(), Thrown> {
        result.plans_created += planned.parts.len();
        if self.is_dry_run {
            return Ok(());
        }
        let optional = |text: Option<&str>| text.map_or(Value::Null, Value::from);
        let object = |object: &Option<Object>| object.clone().map_or(Value::Null, Value::Object);
        let target = &planned.target;
        for days in &planned.parts {
            let activity = new_activity()?;
            write(&activity, "user", Value::Object(planned.user.clone()))?;
            set_days(&activity, days)?;
            match (target.kind, target.reservation) {
                (Kind::TimeOff, _) => set_time_off(&activity, true)?,
                (_, Some(reservation)) => {
                    set_reservation(&activity, self.reservations.find(reservation)?)?;
                }
                _ => {
                    write(&activity, "customer", object(&target.customer))?;
                    write(&activity, "project", object(&target.project))?;
                    set_tentative(&activity, planned.is_tentative)?;
                }
            }
            let hours = planned.hours.map_or(Value::Null, Value::Float);
            write(&activity, "hoursPerDay", hours)?;
            write(&activity, "comment", optional(planned.comment.as_deref()))?;
            let group = planned.group();
            write(&activity, "recurrenceGroup", optional(group.as_deref()))?;
            self.persist(&activity)?;
            self.persist(&new_link(
                planned.id,
                &activity,
                days,
                &planned.fingerprint,
            )?)?;
        }
        Ok(())
    }

    /// `removeAll()`: deletes all imported plans, also those that a user
    /// divided. Gives the number of them.
    pub(crate) fn remove_all(&self) -> Result<i64, Thrown> {
        let known = Known::new(self.database)?;
        let mut count = 0;
        for link in known.links.values().flatten() {
            if let Some(activity) = &link.activity {
                self.delete(activity)?;
                count += 1;
            }
            self.delete(&link.entity)?;
        }
        for part in known.parts.values().flatten() {
            self.delete(part)?;
            count += 1;
        }
        run_now(self.database.manager()?.flush())?;
        Ok(count)
    }
}

/// `copy($activity)`. The title is only in old plans, and PHP does not copy it.
fn copy(activity: &Object) -> Result<Object, Thrown> {
    let copy = new_activity()?;
    copy_planning(activity, &copy)?;
    write(&copy, "title", Value::Null)?;
    let group = read(activity, "recurrenceGroup")?;
    write(&copy, "recurrenceGroup", group)?;
    Ok(copy)
}
