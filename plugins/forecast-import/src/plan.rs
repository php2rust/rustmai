//! `Import/PlanBuilder.php`, `Import/Plan.php`, `Import/PlannedAssignment.php`
//! and `Import/KimaiWorkDayCalendar.php`: what an import would do.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use kimai_rs::doctrine::entity::id;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use kimai_rs::working_time::mode::calculator_for;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use planner::entity::{DAY, days_between, midnight, trim};
use planner::holidays::HolidayProvider;

use crate::data::{Assignee, Assignment, ForecastData, each_day, hours};
use crate::mapping::{Decisions, Mappings};
use crate::target::{Kind, Target};

const PERSON_UNMAPPED: &str = "person_unmapped";
const PLACEHOLDER_UNMAPPED: &str = "placeholder_unmapped";
const PROJECT_UNMAPPED: &str = "project_unmapped";
const USER_DISABLED: &str = "user_disabled";
const NO_WORK_CONTRACT: &str = "no_work_contract";
const FOR_EVERYONE: &str = "for_everyone";
/// `BLOCKING`: the problems that stop the import of an assignment. The planner of
/// this program knows time off and reserved time, so these are no problem here.
pub(crate) const BLOCKING: [&str; 3] = [PERSON_UNMAPPED, PLACEHOLDER_UNMAPPED, PROJECT_UNMAPPED];

/// `GROUP_PREFIX`: the start of the name of a series.
pub(crate) const GROUP_PREFIX: &str = "forecast-";
/// `DEFAULT_DAY_HOURS`.
const DEFAULT_HOURS: f64 = 8.0;
const MOST_HOURS: f64 = 24.0;
const DAYS_PER_WEEK: usize = 7;
/// The flags and the depth of `json_encode($value)`.
const JSON: (i64, usize) = (0, 512);

/// What an assignment of Forecast becomes: a plan for each part with days that
/// follow each other.
pub(crate) struct Planned {
    pub(crate) id: i64,
    pub(crate) user: Object,
    pub(crate) user_id: i64,
    pub(crate) user_name: String,
    pub(crate) target: Target,
    pub(crate) hours: Option<f64>,
    pub(crate) is_tentative: bool,
    pub(crate) comment: Option<String>,
    pub(crate) parts: Vec<[String; 2]>,
    /// A hash of the assignment and its target. It does not depend on the period
    /// of the import.
    pub(crate) fingerprint: String,
}

impl Planned {
    pub(crate) fn is_time_off(&self) -> bool {
        self.target.kind == Kind::TimeOff
    }

    /// `recurrenceGroup()`: the parts are a series.
    pub(crate) fn group(&self) -> Option<String> {
        (self.parts.len() > 1).then(|| format!("{GROUP_PREFIX}{}", self.id))
    }

    /// `totalHours()`.
    #[expect(clippy::cast_precision_loss, reason = "PHP also uses a float")]
    pub(crate) fn total_hours(&self) -> Result<f64, Thrown> {
        let Some(hours) = self.hours.filter(|_| !self.is_time_off()) else {
            return Ok(0.0);
        };
        self.parts.iter().try_fold(0.0, |sum, [begin, end]| {
            let days = days_between(&midnight(begin)?, &midnight(end)?)? + 1;
            Ok(sum + hours * days as f64)
        })
    }
}

/// `Plan`.
pub(crate) struct Plan {
    /// The first and the last day.
    pub(crate) range: [String; 2],
    pub(crate) assignments: IndexMap<i64, Planned>,
    /// The assignments without a decision. What an earlier import made for them
    /// stays.
    pub(crate) unresolved: HashSet<i64>,
    /// How many assignments have a problem, by the problem and its subject.
    pub(crate) problems: IndexMap<&'static str, IndexMap<String, i64>>,
}

impl Plan {
    fn problem(&mut self, problem: &'static str, subject: String) {
        let subjects = self.problems.entry(problem).or_default();
        *subjects.entry(subject).or_default() += 1;
    }

    pub(crate) fn total_hours(&self) -> Result<f64, Thrown> {
        let mut assignments = self.assignments.values();
        assignments.try_fold(0.0, |sum, one| Ok(sum + one.total_hours()?))
    }

    /// What the preview shows.
    pub(crate) fn value(&self, data: &ForecastData) -> Value {
        let problems = self.problems.iter().map(|(problem, subjects)| {
            let subjects = subjects.iter();
            let subjects = subjects.map(|(name, count)| (name.as_str(), Value::Int(*count)));
            (*problem, Value::Array(PhpArray::from_iter(subjects)))
        });
        php_array![
            "begin" => Value::new_object(data.begin.clone()),
            "end" => Value::new_object(data.end.clone()),
            "problems" => PhpArray::from_iter(problems),
        ]
        .into()
    }
}

/// `KimaiWorkDayCalendar`: the days on which the users work.
struct Calendar<'a> {
    holidays: HolidayProvider<'a>,
    users: HashMap<i64, User>,
}

impl Calendar<'_> {
    fn user(&mut self, user: &Object) -> Result<&User, Thrown> {
        let id = id(user)?;
        match self.users.entry(id) {
            Entry::Occupied(known) => Ok(known.into_mut()),
            Entry::Vacant(place) => Ok(place.insert(User::from_entity(user)?)),
        }
    }

    fn is_work_day(&mut self, user: i64, day: &DateTimeImmutable) -> Result<bool, Thrown> {
        let Some(user) = self.users.get(&user) else {
            return Ok(false);
        };
        if calculator_for(user).work_hours(day) <= 0 {
            return Ok(false);
        }
        Ok(self.holidays.holidays(user, [day, day])?.is_empty())
    }
}

/// `comment(...)`: the texts on their own lines, without those that are there
/// already.
fn comment(texts: [Option<&str>; 3]) -> Option<String> {
    let mut comment = String::new();
    let mut known: Vec<&str> = Vec::new();
    for text in texts.into_iter().flatten().map(trim) {
        let is_known = known.contains(&text) || comment.split('\n').any(|line| trim(line) == text);
        if text.is_empty() || is_known {
            continue;
        }
        if !comment.is_empty() {
            comment.push('\n');
        }
        comment.push_str(text);
        known.push(text);
    }
    Some(comment).filter(|comment| !comment.is_empty())
}

/// Makes a [`Plan`].
struct Builder<'a> {
    data: &'a ForecastData,
    decisions: Decisions,
    mappings: &'a Mappings<'a>,
    calendar: Calendar<'a>,
    plan: Plan,
}

/// `build($data, $mappings)`.
pub(crate) fn build(
    services: &Services,
    locale: &str,
    mappings: &Mappings<'_>,
    data: &ForecastData,
    decisions: Decisions,
) -> Result<Plan, Thrown> {
    let mut builder = Builder {
        data,
        decisions,
        mappings,
        calendar: Calendar {
            holidays: HolidayProvider::new(&services.configuration, locale),
            users: HashMap::new(),
        },
        plan: Plan {
            range: data.range(),
            assignments: IndexMap::new(),
            unresolved: HashSet::new(),
            problems: IndexMap::new(),
        },
    };
    for assignment in data.assignments.values() {
        builder.add(assignment)?;
    }
    Ok(builder.plan)
}

impl Builder<'_> {
    /// `projectLabel($data, $projectId)`.
    fn project_label(&self, id: i64) -> String {
        let Some(project) = self.data.projects.get(&id) else {
            return format!("#{id}");
        };
        match self.data.client_name(project.client) {
            Some(client) => format!("{client} / {}", project.name),
            None => project.name.clone(),
        }
    }

    /// `unresolved($forecastId, $problem, $subject)`.
    fn unresolved(&mut self, assignment: &Assignment, problem: &'static str, subject: String) {
        self.plan.unresolved.insert(assignment.id);
        self.plan.problem(problem, subject);
    }

    fn add(&mut self, assignment: &Assignment) -> Result<(), Thrown> {
        let Some(days) = assignment.days_in(&self.plan.range) else {
            return Ok(());
        };
        let label = self.project_label(assignment.project);
        // The planner has its own public holidays.
        if assignment.assignee == Assignee::Everyone {
            let [begin, end] = &days;
            let days = if begin == end {
                begin.clone()
            } else {
                format!("{begin} – {end}")
            };
            self.plan.problem(FOR_EVERYONE, format!("{days} ({label})"));
            return Ok(());
        }
        let Some(user) = self.user(assignment) else {
            return Ok(());
        };
        let Some(target) = self.decisions.projects.get(&assignment.project).cloned() else {
            self.unresolved(assignment, PROJECT_UNMAPPED, label);
            return Ok(());
        };
        if target.is_skip() {
            return Ok(());
        }
        let planned = self.planned(assignment, days, (&user, target))?;
        self.plan.assignments.insert(assignment.id, planned);
        Ok(())
    }

    /// `resolveUser(...)`: nobody if the decision is to import nothing, or if
    /// there is no decision.
    fn user(&mut self, assignment: &Assignment) -> Option<Object> {
        if let Some(target) = self.decisions.assignees.get(&assignment.assignee) {
            return target.user.clone();
        }
        let (problem, name) = match assignment.assignee {
            Assignee::Placeholder(id) => (PLACEHOLDER_UNMAPPED, self.data.placeholder_name(id)),
            Assignee::Person(id) => (PERSON_UNMAPPED, self.data.person_name(id)),
            Assignee::Everyone => return None,
        };
        self.unresolved(assignment, problem, name);
        None
    }

    fn planned(
        &mut self,
        assignment: &Assignment,
        days: [String; 2],
        (user, target): (&Object, Target),
    ) -> Result<Planned, Thrown> {
        let project = self.data.projects.get(&assignment.project);
        let is_tentative = target.kind == Kind::Work
            && project.is_some_and(|project| self.decisions.is_tentative(&project.tags));
        let (user_id, user_name, is_enabled) = {
            let user = self.calendar.user(user)?;
            (user.id(), user.display_name().to_owned(), user.is_enabled())
        };
        if !is_enabled {
            self.plan.problem(USER_DISABLED, user_name.clone());
        }
        let hours = self.hours_per_day(assignment, target.kind == Kind::TimeOff);
        let notes = self.decisions.notes;
        let project_notes = project.filter(|_| notes.project);
        let comment = comment([
            target.comment.as_deref(),
            project_notes.map(|project| project.notes.as_str()),
            notes.assignment.then_some(assignment.notes.as_str()),
        ]);
        let parts = if assignment.is_active_on_days_off {
            vec![days]
        } else {
            self.working_runs(assignment, (user_id, &user_name), days)?
        };
        let mut planned = Planned {
            id: assignment.id,
            user: user.clone(),
            user_id,
            user_name,
            target,
            hours,
            is_tentative,
            comment,
            parts,
            fingerprint: String::new(),
        };
        planned.fingerprint = self.fingerprint(assignment, &planned)?;
        Ok(planned)
    }

    fn fingerprint(&self, assignment: &Assignment, planned: &Planned) -> Result<String, Thrown> {
        let target = &planned.target;
        let id_of = |entity: &Option<Object>| -> Result<Value, Thrown> {
            let id = entity.as_ref().map(id).transpose()?;
            Ok(id.map_or(Value::Null, Value::Int))
        };
        let [begin, end] = &assignment.days;
        let comment = planned.comment.as_deref();
        let mut values = vec![
            begin.as_str().into(),
            end.as_str().into(),
            assignment.allocation.map_or(Value::Null, Value::Int),
            comment.map_or(Value::Null, Value::from),
            assignment.is_active_on_days_off.into(),
            planned.user_id.into(),
            id_of(&target.customer)?,
            id_of(&target.project)?,
            planned.is_time_off().into(),
            planned.is_tentative.into(),
            planned.hours.map_or(Value::Null, Value::Float),
        ];
        if let Some(reservation) = target.reservation {
            let key = self.mappings.reservations.fingerprint_key(reservation)?;
            values.push(key.into());
        }
        let (flags, depth) = JSON;
        let json = encode(&Value::Array(PhpArray::list(values)), flags, depth).ok();
        let json = json.and_then(|encoded| encoded.json).unwrap_or_default();
        let hash = hash(b"sha1", json.as_bytes(), Output::Hex)?;
        Ok(hash.to_string_lossy().into_owned())
    }

    /// `hoursPerDay(...)`: nothing is the whole day, which only time off can
    /// have.
    fn hours_per_day(&self, assignment: &Assignment, is_time_off: bool) -> Option<f64> {
        if let Some(seconds) = assignment.allocation.filter(|seconds| *seconds > 0) {
            return Some(round(hours(seconds), 2).min(MOST_HOURS));
        }
        if is_time_off {
            return None;
        }
        let person = match assignment.assignee {
            Assignee::Person(id) => self.data.people.get(&id),
            _ => None,
        };
        let day = person.and_then(|person| {
            let days = i32::try_from(person.working_days.len()).ok()?;
            let works = person.weekly_capacity > 0 && days > 0;
            works.then(|| round(weekly_hours(person.weekly_capacity, days), 2).min(MOST_HOURS))
        });
        Some(day.unwrap_or(DEFAULT_HOURS))
    }

    /// `workingRuns(...)`: the parts with the working days of the user. If the
    /// user has no contract, the working days in Forecast count.
    fn working_runs(
        &mut self,
        assignment: &Assignment,
        (user, name): (i64, &str),
        days: [String; 2],
    ) -> Result<Vec<[String; 2]>, Thrown> {
        let [begin, _] = &days;
        let mut day = midnight(begin)?;
        let mut works = false;
        for _ in 0..DAYS_PER_WEEK {
            works = works || self.calendar.is_work_day(user, &day)?;
            day = kimai_rs::date_time_factory::modify(&day, "+1 day")?;
        }
        let forecast_days = match assignment.assignee {
            Assignee::Person(id) if !works => self.data.people.get(&id),
            _ => None,
        };
        let forecast_days = forecast_days.map(|person| &person.working_days);
        let forecast_days = forecast_days.filter(|days| !days.is_empty());
        if forecast_days.is_some() {
            self.plan.problem(NO_WORK_CONTRACT, name.to_owned());
        }
        let mut runs: Vec<[String; 2]> = Vec::new();
        let mut is_open = false;
        for day in each_day(&days)? {
            let is_work_day = match forecast_days {
                Some(days) => days.contains(&day.format("l").to_lowercase()),
                None => self.calendar.is_work_day(user, &day)?,
            };
            let text = day.format(DAY);
            match runs.last_mut() {
                Some([_, end]) if is_work_day && is_open => *end = text,
                _ if is_work_day => runs.push([text.clone(), text]),
                _ => {}
            }
            is_open = is_work_day;
        }
        Ok(if runs.is_empty() { vec![days] } else { runs })
    }
}

/// The hours of one of the working days of a week.
#[expect(clippy::cast_precision_loss, reason = "PHP also uses a float")]
fn weekly_hours(seconds: i64, days: i32) -> f64 {
    seconds as f64 / f64::from(days) / 3600.0
}
