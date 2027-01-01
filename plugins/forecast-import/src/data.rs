//! `Forecast/ForecastData.php`: what one account of Forecast has for a period.

use std::collections::{BTreeSet, HashMap};

use indexmap::IndexMap;
use kimai_rs::date_time_factory::modify;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::string::strnatcasecmp;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use planner::entity::{DAY, midnight, trim};

use crate::client::Refusal;

const PEOPLE: &str = "people";
const PLACEHOLDERS: &str = "placeholders";
const CLIENTS: &str = "clients";
const PROJECTS: &str = "projects";
const ASSIGNMENTS: &str = "assignments";
/// The fields that the records of each list must have.
const REQUIRED: [(&str, &[&str]); 5] = [
    (
        PEOPLE,
        &["id", "first_name", "last_name", "email", "archived"],
    ),
    (PLACEHOLDERS, &["id", "name", "archived"]),
    (CLIENTS, &["id", "name"]),
    (PROJECTS, &["id", "name", "client_id", "tags", "archived"]),
    (
        ASSIGNMENTS,
        &[
            "id",
            "start_date",
            "end_date",
            "allocation",
            "project_id",
            "person_id",
            "placeholder_id",
            "updated_at",
        ],
    ),
];
/// `DATE_ATOM`.
const ATOM: &str = "Y-m-d\\TH:i:sP";
const SECONDS_PER_HOUR: f64 = 3600.0;
const LAST_WORKING_DAY: i64 = 5;

/// A person of Forecast.
pub(crate) struct Person {
    pub(crate) name: String,
    pub(crate) email: Option<String>,
    pub(crate) is_archived: bool,
    /// The seconds of a week.
    pub(crate) weekly_capacity: i64,
    /// The English names of the days.
    pub(crate) working_days: Vec<String>,
}

/// A placeholder of Forecast: work for a person who is not known yet.
pub(crate) struct Placeholder {
    pub(crate) name: String,
    pub(crate) is_archived: bool,
}

/// A project of Forecast.
pub(crate) struct Project {
    pub(crate) name: String,
    pub(crate) client: Option<i64>,
    pub(crate) tags: Vec<String>,
    pub(crate) is_archived: bool,
    pub(crate) notes: String,
}

/// Who an assignment is for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Assignee {
    Person(i64),
    Placeholder(i64),
    /// A day off for all people at the same time.
    Everyone,
}

/// An assignment of Forecast.
pub(crate) struct Assignment {
    pub(crate) id: i64,
    /// The first and the last day.
    pub(crate) days: [String; 2],
    /// The seconds of each day, or nothing for a whole day.
    pub(crate) allocation: Option<i64>,
    pub(crate) project: i64,
    pub(crate) assignee: Assignee,
    pub(crate) notes: String,
    pub(crate) is_active_on_days_off: bool,
    updated_at: Value,
}

/// What is planned for a person or a project in the period.
pub(crate) struct Booked {
    hours: f64,
    /// The days of the bookings without hours.
    days: i32,
    bookings: i64,
    /// The first and the last day.
    range: [String; 2],
}

impl Booked {
    pub(crate) fn value(&self) -> Value {
        let [first, last] = &self.range;
        php_array![
            "hours" => self.hours,
            "days" => i64::from(self.days),
            "bookings" => self.bookings,
            "first" => first.as_str(),
            "last" => last.as_str(),
        ]
        .into()
    }
}

/// One thing for each project, and one for each person or placeholder.
pub(crate) struct PerRecord<T> {
    pub(crate) projects: IndexMap<i64, T>,
    pub(crate) assignees: IndexMap<Assignee, T>,
}

impl<T> PerRecord<T> {
    fn new() -> Self {
        Self {
            projects: IndexMap::new(),
            assignees: IndexMap::new(),
        }
    }
}

/// All data of one request to Forecast.
pub(crate) struct ForecastData {
    pub(crate) account: String,
    pub(crate) begin: DateTimeImmutable,
    pub(crate) end: DateTimeImmutable,
    pub(crate) fetched_at: DateTimeImmutable,
    pub(crate) people: HashMap<i64, Person>,
    pub(crate) placeholders: HashMap<i64, Placeholder>,
    clients: HashMap<i64, String>,
    pub(crate) projects: HashMap<i64, Project>,
    pub(crate) assignments: IndexMap<i64, Assignment>,
    /// The lists as Forecast sent them.
    lists: PhpArray,
}

/// A field of a record, or `null`.
fn field(record: &PhpArray, name: &str) -> Value {
    record.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// A value as text. `null` is an empty text.
fn text(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

/// `(array) $value`.
fn array(value: Value) -> PhpArray {
    match value {
        Value::Array(array) => array,
        Value::Null => PhpArray::new(),
        value => PhpArray::list([value]),
    }
}

fn number(record: &PhpArray, name: &str) -> Option<i64> {
    let value = field(record, name);
    (!value.is_null()).then(|| to_int(&value))
}

/// If the text has the form of a day, such as `2026-01-31`.
fn is_day(value: &Value) -> bool {
    let text = match value {
        Value::String(text) => text.as_bytes(),
        _ => return false,
    };
    text.len() == 10
        && text.iter().enumerate().all(|(place, byte)| match place {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

impl Person {
    fn new(record: &PhpArray) -> Self {
        let name = |part| text(&field(record, part));
        let name = format!("{} {}", name("first_name"), name("last_name"));
        let email = field(record, "email");
        let days = array(field(record, "working_days"));
        let days = days.iter().filter(|(_, works)| works.is_truthy());
        Self {
            name: trim(&name).to_owned(),
            email: (!email.is_null()).then(|| text(&email)),
            is_archived: field(record, "archived").is_truthy(),
            weekly_capacity: to_int(&field(record, "weekly_capacity")),
            working_days: days.map(|(day, _)| text(&day.to_value())).collect(),
        }
    }
}

impl Project {
    fn new(record: &PhpArray) -> Self {
        Self {
            name: text(&field(record, "name")),
            client: number(record, "client_id"),
            tags: array(field(record, "tags")).values().map(text).collect(),
            is_archived: field(record, "archived").is_truthy(),
            notes: trim(&text(&field(record, "notes"))).to_owned(),
        }
    }

    /// Forecast has the time off in a project with this name and no client.
    fn is_time_off(&self) -> bool {
        self.client.is_none() && trim(&self.name).eq_ignore_ascii_case("Time Off")
    }
}

impl Assignment {
    /// `checkAssignment($assignment)` and its values.
    fn new(id: i64, record: &PhpArray) -> Result<Self, Refusal> {
        for name in ["start_date", "end_date"] {
            if !is_day(&field(record, name)) {
                return Err(Refusal(format!(
                    "Forecast sent an assignment with \"{name}\" that is not a date. Its API may have changed; nothing was imported."
                )));
            }
        }
        let days = ["start_date", "end_date"].map(|name| text(&field(record, name)));
        if days[1] < days[0] {
            return Err(Refusal(
                "Forecast sent an assignment that ends before it starts. Nothing was imported."
                    .to_owned(),
            ));
        }
        let allocation = match field(record, "allocation") {
            Value::Null => None,
            Value::Int(seconds) => Some(seconds),
            _ => {
                return Err(Refusal("Forecast sent an assignment whose \"allocation\" is not a number of seconds. Its API may have changed; nothing was imported.".to_owned()));
            }
        };
        let assignee = match (
            number(record, "person_id"),
            number(record, "placeholder_id"),
        ) {
            (Some(person), _) => Assignee::Person(person),
            (None, Some(placeholder)) => Assignee::Placeholder(placeholder),
            (None, None) => Assignee::Everyone,
        };
        Ok(Self {
            id,
            days,
            allocation,
            project: to_int(&field(record, "project_id")),
            assignee,
            notes: trim(&text(&field(record, "notes"))).to_owned(),
            is_active_on_days_off: field(record, "active_on_days_off").is_truthy(),
            updated_at: field(record, "updated_at"),
        })
    }

    /// The days in a period, if there are some.
    pub(crate) fn days_in(&self, [begin, end]: &[String; 2]) -> Option<[String; 2]> {
        let [first, last] = &self.days;
        let (first, last) = (first.max(begin), last.min(end));
        (first <= last).then(|| [first.clone(), last.clone()])
    }
}

/// All days from the first to the last one.
pub(crate) fn each_day([first, last]: &[String; 2]) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let mut days = Vec::new();
    let mut day = midnight(first)?;
    while day.format(DAY) <= *last {
        let next = modify(&day, "+1 day")?;
        days.push(day);
        day = next;
    }
    Ok(days)
}

/// The number of seconds as hours.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
pub(crate) fn hours(seconds: i64) -> f64 {
    seconds as f64 / SECONDS_PER_HOUR
}

impl ForecastData {
    /// `fromForecast(...)`. `lists` has the records that Forecast sent.
    pub(crate) fn new(
        account: String,
        [begin, end, fetched_at]: [DateTimeImmutable; 3],
        lists: &PhpArray,
    ) -> Result<Self, Refusal> {
        let mut data = Self {
            account,
            begin,
            end,
            fetched_at,
            people: HashMap::new(),
            placeholders: HashMap::new(),
            clients: HashMap::new(),
            projects: HashMap::new(),
            assignments: IndexMap::new(),
            lists: PhpArray::new(),
        };
        for (name, fields) in REQUIRED {
            let mut records = PhpArray::new();
            for record in array(field(lists, name)).values() {
                let Value::Array(record) = record else {
                    return Err(Refusal(format!(
                        "Forecast sent a {name} entry that is not a record. Its API may have changed."
                    )));
                };
                let missing = |name: &&&str| !record.contains_key(&Key::from(**name));
                if let Some(missing) = fields.iter().find(missing) {
                    return Err(Refusal(format!(
                        "Forecast's {name} no longer carry the field \"{missing}\", which the import needs. Its API may have changed; nothing was imported."
                    )));
                }
                let id = to_int(&field(record, "id"));
                data.add(name, id, record)?;
                records.insert(id, record.clone().into());
            }
            let records = PhpArray::list(records.values().cloned());
            data.lists.insert(name, records.into());
        }
        Ok(data)
    }

    fn add(&mut self, list: &str, id: i64, record: &PhpArray) -> Result<(), Refusal> {
        match list {
            PEOPLE => drop(self.people.insert(id, Person::new(record))),
            PLACEHOLDERS => {
                let placeholder = Placeholder {
                    name: text(&field(record, "name")),
                    is_archived: field(record, "archived").is_truthy(),
                };
                self.placeholders.insert(id, placeholder);
            }
            CLIENTS => drop(self.clients.insert(id, text(&field(record, "name")))),
            PROJECTS => drop(self.projects.insert(id, Project::new(record))),
            _ => drop(self.assignments.insert(id, Assignment::new(id, record)?)),
        }
        Ok(())
    }

    /// `fromArray($stored)`.
    pub(crate) fn from_stored(stored: &PhpArray) -> Result<Self, crate::client::Stop> {
        let date = |name| midnight(&text(&field(stored, name)));
        let dates = [date("begin")?, date("end")?, date("fetched_at")?];
        Ok(Self::new(
            text(&field(stored, "account_id")),
            dates,
            stored,
        )?)
    }

    /// `toArray()`.
    pub(crate) fn to_stored(&self) -> PhpArray {
        let mut stored = php_array![
            "account_id" => self.account.as_str(),
            "begin" => self.begin.format(DAY),
            "end" => self.end.format(DAY),
            "fetched_at" => self.fetched_at.format(ATOM),
        ];
        stored.union(&self.lists);
        stored
    }

    /// The first and the last day of the period.
    pub(crate) fn range(&self) -> [String; 2] {
        [self.begin.format(DAY), self.end.format(DAY)]
    }

    /// The time of the request, which a page sends back.
    pub(crate) fn version(&self) -> String {
        self.fetched_at.format(ATOM)
    }

    pub(crate) fn client_name(&self, client: Option<i64>) -> Option<&str> {
        self.clients.get(&client?).map(String::as_str)
    }

    pub(crate) fn person_name(&self, id: i64) -> String {
        let person = self.people.get(&id);
        person.map_or_else(|| format!("#{id}"), |person| person.name.clone())
    }

    pub(crate) fn placeholder_name(&self, id: i64) -> String {
        let placeholder = self.placeholders.get(&id);
        placeholder.map_or_else(|| format!("#{id}"), |one| one.name.clone())
    }

    pub(crate) fn is_time_off(&self, project: i64) -> bool {
        self.projects
            .get(&project)
            .is_some_and(Project::is_time_off)
    }

    /// `assignmentCounts()`: the number of assignments.
    pub(crate) fn counts(&self) -> PerRecord<i64> {
        let mut counts = PerRecord::new();
        for assignment in self.assignments.values() {
            *counts.projects.entry(assignment.project).or_default() += 1;
            if assignment.assignee != Assignee::Everyone {
                *counts.assignees.entry(assignment.assignee).or_default() += 1;
            }
        }
        counts
    }

    /// `assignmentNotes()`: the different notes in each project.
    pub(crate) fn notes(&self) -> HashMap<i64, Vec<&str>> {
        let mut notes: HashMap<i64, Vec<&str>> = HashMap::new();
        for assignment in self.assignments.values() {
            let note = assignment.notes.as_str();
            let known = notes.entry(assignment.project).or_default();
            if !note.is_empty() && !known.contains(&note) {
                known.push(note);
            }
        }
        notes
    }

    /// `plannedTotals()`. Forecast plans only working days, if an assignment
    /// does not include the other ones.
    pub(crate) fn totals(&self) -> Result<PerRecord<Booked>, Thrown> {
        let mut totals = PerRecord::new();
        let range = self.range();
        for assignment in self.assignments.values() {
            let Some(range) = assignment.days_in(&range) else {
                continue;
            };
            let counts = |day: &DateTimeImmutable| {
                assignment.is_active_on_days_off
                    || day.format("N").parse::<i64>().unwrap_or_default() <= LAST_WORKING_DAY
            };
            let days = each_day(&range)?;
            let days = days.into_iter().filter(counts).count();
            let days = i32::try_from(days).unwrap_or(i32::MAX);
            let add = |booked: &mut Booked| {
                match assignment.allocation {
                    Some(seconds) => booked.hours += hours(i64::from(days) * seconds),
                    None => booked.days += days,
                }
                booked.bookings += 1;
                let [first, last] = &mut booked.range;
                if range[0] < *first {
                    first.clone_from(&range[0]);
                }
                if range[1] > *last {
                    last.clone_from(&range[1]);
                }
            };
            let nothing = || Booked {
                hours: 0.0,
                days: 0,
                bookings: 0,
                range: range.clone(),
            };
            let project = totals.projects.entry(assignment.project);
            add(project.or_insert_with(nothing));
            if assignment.assignee != Assignee::Everyone {
                let assignee = totals.assignees.entry(assignment.assignee);
                add(assignee.or_insert_with(nothing));
            }
        }
        Ok(totals)
    }

    /// `projectTags()`: the tags of the projects with assignments.
    pub(crate) fn tags(&self) -> Vec<String> {
        let counts = self.counts();
        let projects = counts
            .projects
            .keys()
            .filter_map(|id| self.projects.get(id));
        let mut known = BTreeSet::new();
        let mut tags: Vec<String> = projects
            .flat_map(|project| &project.tags)
            .filter(|tag| known.insert(tag.as_str()))
            .cloned()
            .collect();
        tags.sort_by(|one, other| strnatcasecmp(one.as_bytes(), other.as_bytes()));
        tags
    }

    /// What the pages show of the data.
    pub(crate) fn value(&self) -> Value {
        let counts = self.counts();
        let (mut people, mut placeholders) = (PhpArray::new(), PhpArray::new());
        for (assignee, count) in &counts.assignees {
            match *assignee {
                Assignee::Person(id) => people.insert(id, Value::Int(*count)),
                Assignee::Placeholder(id) => placeholders.insert(id, Value::Int(*count)),
                Assignee::Everyone => {}
            }
        }
        let projects = counts.projects.iter();
        let projects = PhpArray::from_iter(projects.map(|(id, count)| (*id, Value::Int(*count))));
        let counts = php_array![
            "projects" => projects,
            "people" => people,
            "placeholders" => placeholders,
        ];
        php_array![
            "begin" => Value::new_object(self.begin.clone()),
            "end" => Value::new_object(self.end.clone()),
            "fetchedAt" => Value::new_object(self.fetched_at.clone()),
            "assignments" => field(&self.lists, ASSIGNMENTS),
            "assignmentCounts" => counts,
        ]
        .into()
    }
}

/// `ReadSummary`: what a request found, and the differences to the one before.
#[derive(Default)]
pub(crate) struct Summary {
    pub(crate) range: [String; 2],
    pub(crate) assignments: usize,
    pub(crate) people: usize,
    pub(crate) projects: usize,
    pub(crate) time_off: usize,
    /// Nothing if this is the first request.
    pub(crate) changes: Option<Changes>,
}

/// The assignments that are different in two requests.
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) new: i64,
    pub(crate) changed: i64,
    pub(crate) gone: i64,
    pub(crate) is_other_range: bool,
}

impl Changes {
    /// Only the days that are in both periods can show a change.
    fn new(data: &ForecastData, previous: &ForecastData) -> Self {
        let (range, before) = (data.range(), previous.range());
        let [begin, end] = &range;
        let common = [begin.max(&before[0]).clone(), end.min(&before[1]).clone()];
        let overlaps = |one: &Assignment| one.days[1] >= common[0] && one.days[0] <= common[1];
        let mut changes = Self {
            is_other_range: range != before,
            ..Self::default()
        };
        for (id, assignment) in &data.assignments {
            if !overlaps(assignment) {
                continue;
            }
            match previous.assignments.get(id) {
                None => changes.new += 1,
                Some(known) if known.updated_at != assignment.updated_at => changes.changed += 1,
                Some(_) => {}
            }
        }
        let gone = previous.assignments.iter();
        let gone = gone.filter(|(id, one)| !data.assignments.contains_key(*id) && overlaps(one));
        changes.gone = i64::try_from(gone.count()).unwrap_or(i64::MAX);
        changes
    }
}

impl Summary {
    /// `compare($data, $previous)`.
    pub(crate) fn new(data: &ForecastData, previous: Option<&ForecastData>) -> Self {
        let counts = data.counts();
        let people = counts.assignees.keys();
        let assignments = data.assignments.values();
        Self {
            range: data.range(),
            assignments: data.assignments.len(),
            people: people
                .filter(|assignee| matches!(assignee, Assignee::Person(_)))
                .count(),
            projects: counts.projects.len(),
            time_off: assignments
                .filter(|assignment| data.is_time_off(assignment.project))
                .count(),
            changes: previous.map(|previous| Changes::new(data, previous)),
        }
    }

    /// What the page shows after the request.
    pub(crate) fn value(&self) -> PhpArray {
        let none = Changes::default();
        let changes = self.changes.as_ref().unwrap_or(&none);
        php_array![
            "timeOff" => i64::try_from(self.time_off).unwrap_or(i64::MAX),
            "hasPrevious" => self.changes.is_some(),
            "new" => changes.new,
            "changed" => changes.changed,
            "gone" => changes.gone,
            "rangeChanged" => changes.is_other_range,
        ]
    }
}
