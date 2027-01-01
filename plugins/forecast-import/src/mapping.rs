//! `Import/MappingService.php`, `Import/KimaiCatalogue.php` and
//! `Repository/MappingRepository.php`: where the people and the projects of
//! Forecast go.
//!
//! A decision of a user comes first. Without one, a person goes to the user
//! with the same mail address, and a placeholder goes nowhere. The time off of
//! Forecast stays time off, and a project with the name of a reservation
//! becomes that reservation.

use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::HashMap;

use indexmap::IndexMap;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, read_text, related, text, write};
use kimai_rs::doctrine::mapping::{PROJECT, USER};
use kimai_rs::repository::{find_by_ids, objects};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use planner::entity::trim;

use crate::data::{Assignee, Booked, ForecastData};
use crate::entity::{MAPPING, now};
use crate::reservation::Reservations;
use crate::suggester::{Candidate, Suggester, Suggestion};
use crate::target::{Kind, Target, apply, of_mapping};

/// The kinds of decisions.
pub(crate) const PERSON: &str = "person";
pub(crate) const PLACEHOLDER: &str = "placeholder";
pub(crate) const A_PROJECT: &str = "project";
const TAG: &str = "tag";
const OPTION: &str = "option";

/// The action of a tag for plans that are not certain.
const TENTATIVE: &str = "tentative";
const PROJECT_NOTES: &str = "project_notes";
const ASSIGNMENT_NOTES: &str = "assignment_notes";

/// `NoteOptions`: the notes that become a part of the comments.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the two settings of the page, which do not depend on each other"
)]
pub(crate) struct NoteOptions {
    pub(crate) project: bool,
    pub(crate) assignment: bool,
}

/// `MappingSet`: all decisions for one import.
pub(crate) struct Decisions {
    pub(crate) assignees: HashMap<Assignee, Target>,
    pub(crate) projects: HashMap<i64, Target>,
    tentative_tags: Vec<String>,
    pub(crate) notes: NoteOptions,
}

impl Decisions {
    /// `isTentative($tags)`.
    pub(crate) fn is_tentative(&self, tags: &[String]) -> bool {
        tags.iter().any(|tag| {
            let mut tentative = self.tentative_tags.iter();
            tentative.any(|one| trim(one).eq_ignore_ascii_case(trim(tag)))
        })
    }
}

/// A person or a placeholder with assignments.
pub(crate) struct PersonRow {
    pub(crate) assignee: Assignee,
    pub(crate) name: String,
    pub(crate) email: Option<String>,
    is_archived: bool,
    pub(crate) assignments: i64,
    planned: Option<Booked>,
    pub(crate) target: Option<Target>,
}

/// A project with assignments.
pub(crate) struct ProjectRow {
    pub(crate) id: i64,
    pub(crate) client: Option<String>,
    pub(crate) name: String,
    tags: Vec<String>,
    is_archived: bool,
    notes: Option<String>,
    assignment_notes: Vec<String>,
    pub(crate) assignments: i64,
    planned: Option<Booked>,
    pub(crate) target: Option<Target>,
    pub(crate) suggestions: Vec<Suggestion>,
}

fn optional(text: Option<&str>) -> Value {
    text.map_or(Value::Null, Value::from)
}

fn texts(texts: &[String]) -> PhpArray {
    PhpArray::list(texts.iter().map(|text| text.as_str().into()))
}

/// The target of a row for its page.
fn target_value(target: Option<&Target>, reservations: &Reservations<'_>) -> Result<Value, Thrown> {
    let value = target.map(|target| target.value(reservations));
    Ok(value.transpose()?.unwrap_or_default())
}

fn planned_value(planned: Option<&Booked>) -> Value {
    planned.map_or(Value::Null, Booked::value)
}

impl PersonRow {
    /// The kind and the id in Forecast.
    pub(crate) fn key(&self) -> (&'static str, i64) {
        match self.assignee {
            Assignee::Person(id) => (PERSON, id),
            Assignee::Placeholder(id) => (PLACEHOLDER, id),
            Assignee::Everyone => ("", 0),
        }
    }

    pub(crate) fn value(&self, reservations: &Reservations<'_>) -> Result<Value, Thrown> {
        let (kind, id) = self.key();
        Ok(php_array![
            "kind" => kind,
            "id" => id,
            "name" => self.name.as_str(),
            "email" => optional(self.email.as_deref()),
            "archived" => self.is_archived,
            "assignments" => self.assignments,
            "planned" => planned_value(self.planned.as_ref()),
            "target" => target_value(self.target.as_ref(), reservations)?,
        ]
        .into())
    }
}

impl ProjectRow {
    pub(crate) fn value(&self, reservations: &Reservations<'_>) -> Result<Value, Thrown> {
        let suggestions = self.suggestions.iter().map(|suggestion| {
            let candidate = php_array![
                "customerName" => suggestion.candidate.customer.as_str(),
                "projectName" => suggestion.candidate.name.as_str(),
            ];
            php_array!["candidate" => candidate, "score" => suggestion.score].into()
        });
        Ok(php_array![
            "id" => self.id,
            "client" => optional(self.client.as_deref()),
            "name" => self.name.as_str(),
            "tags" => texts(&self.tags),
            "archived" => self.is_archived,
            "notes" => optional(self.notes.as_deref()),
            "assignmentNotes" => texts(&self.assignment_notes),
            "assignments" => self.assignments,
            "planned" => planned_value(self.planned.as_ref()),
            "target" => target_value(self.target.as_ref(), reservations)?,
            "suggestions" => PhpArray::list(suggestions),
        ]
        .into())
    }
}

pub(crate) struct Mappings<'a> {
    database: &'a RequestDatabase,
    pub(crate) reservations: Reservations<'a>,
    users: OnceCell<HashMap<String, Object>>,
    suggester: OnceCell<Suggester>,
}

/// `mb_strtolower(trim($email))`.
fn clean(email: &str) -> String {
    trim(email).to_lowercase()
}

impl<'a> Mappings<'a> {
    pub(crate) const fn new(database: &'a RequestDatabase) -> Self {
        Self {
            database,
            reservations: Reservations::new(database),
            users: OnceCell::new(),
            suggester: OnceCell::new(),
        }
    }

    /// `userByEmail($email)`.
    fn user(&self, email: Option<&str>) -> Result<Option<Object>, Thrown> {
        let Some(email) = email.map(clean).filter(|email| !email.is_empty()) else {
            return Ok(None);
        };
        if let Some(users) = self.users.get() {
            return Ok(users.get(&email).cloned());
        }
        let mut builder = self.database.manager()?.create_query_builder();
        builder.select(vec!["u".into()])?.from(USER, "u", None)?;
        let mut users = HashMap::new();
        for user in objects(&builder)? {
            if let Some(email) = text(&read(&user, "email")?) {
                users.insert(clean(&email), user);
            }
        }
        Ok(self.users.get_or_init(|| users).get(&email).cloned())
    }

    /// `project($id)`.
    pub(crate) fn project(&self, id: i64) -> Result<Option<Object>, Thrown> {
        let found = find_by_ids(self.database.manager()?, PROJECT, &[id], &[]);
        Ok(found?.pop())
    }

    /// `projectCandidates()`: the visible projects of visible customers.
    fn suggester(&self) -> Result<&Suggester, Thrown> {
        if let Some(suggester) = self.suggester.get() {
            return Ok(suggester);
        }
        let sql = "SELECT p.id, p.name, c.name AS customer FROM kimai2_projects p \
            INNER JOIN kimai2_customers c ON c.id = p.customer_id WHERE p.visible = 1 AND c.visible = 1";
        let rows = self.database.rows(sql, &PhpArray::new())?;
        let candidates = rows.iter().map(|row| {
            let get = |name: &str| row.get(&name.into()).cloned().unwrap_or_default();
            Candidate {
                customer: text(&get("customer")).unwrap_or_default(),
                id: to_int(&get("id")),
                name: text(&get("name")).unwrap_or_default(),
            }
        });
        let suggester = Suggester::new(candidates.collect());
        Ok(self.suggester.get_or_init(|| suggester))
    }

    /// `findByKind($kind)`: the decisions by their keys.
    fn saved(&self, kind: &str) -> Result<IndexMap<String, Object>, Thrown> {
        let mut builder = self.database.manager()?.create_query_builder();
        builder
            .select(vec!["m".into(), "u".into(), "c".into(), "p".into()])?
            .from(MAPPING, "m", None)?
            .left_join("m.user", "u", None, None, None)?
            .left_join("m.customer", "c", None, None, None)?
            .left_join("m.project", "p", None, None, None)?
            .and_where(vec!["m.kind = :kind".into()])?
            .order_by("m.id", Some("ASC".into()))?
            .set_parameter("kind", kind, None);
        let saved = objects(&builder)?.into_iter();
        saved
            .map(|mapping| Ok((read_text(&mapping, "forecastKey")?, mapping)))
            .collect()
    }

    fn store(&self, mappings: &[Object]) -> Result<(), Thrown> {
        let manager = self.database.manager()?;
        for mapping in mappings {
            manager.persist(mapping)?;
        }
        run_now(manager.flush())
    }

    /// The decision with this key, or a new one.
    fn mapping(saved: &IndexMap<String, Object>, kind: &str, key: &str) -> Result<Object, Thrown> {
        if let Some(known) = saved.get(key) {
            return Ok(known.clone());
        }
        let mapping = construct(MAPPING, &[])?;
        write(&mapping, "kind", kind.into())?;
        write(&mapping, "forecastKey", key.into())?;
        write(&mapping, "action", Kind::Skip.name().into())?;
        write(&mapping, "updatedAt", now())?;
        Ok(mapping)
    }

    /// `mappingSet($data, $notes)`.
    pub(crate) fn decisions(
        &self,
        data: &ForecastData,
        notes: Option<NoteOptions>,
    ) -> Result<Decisions, Thrown> {
        let assignees = self.person_rows(data)?.into_iter();
        let projects = self.project_rows(data, false)?.into_iter();
        Ok(Decisions {
            assignees: assignees
                .filter_map(|row| Some((row.assignee, row.target?)))
                .collect(),
            projects: projects
                .filter_map(|row| Some((row.id, row.target?)))
                .collect(),
            tentative_tags: self.tentative_tags()?,
            notes: match notes {
                Some(notes) => notes,
                None => self.note_options()?,
            },
        })
    }

    /// `noteOptions()`.
    pub(crate) fn note_options(&self) -> Result<NoteOptions, Thrown> {
        let saved = self.saved(OPTION)?;
        let is_on = |key: &str, default: bool| match saved.get(key) {
            Some(option) => Ok::<_, Thrown>(read_text(option, "action")? == "on"),
            None => Ok(default),
        };
        Ok(NoteOptions {
            project: is_on(PROJECT_NOTES, false)?,
            assignment: is_on(ASSIGNMENT_NOTES, true)?,
        })
    }

    /// `saveNoteOptions($notes)`.
    pub(crate) fn save_note_options(&self, notes: NoteOptions) -> Result<(), Thrown> {
        let saved = self.saved(OPTION)?;
        let options = [
            (PROJECT_NOTES, notes.project),
            (ASSIGNMENT_NOTES, notes.assignment),
        ];
        let options = options.map(|(key, is_on)| {
            let action = if is_on { "on" } else { "off" };
            Self::mark(&saved, OPTION, key, action)
        });
        self.store(&options.into_iter().collect::<Result<Vec<_>, _>>()?)
    }

    /// `markOption($on)` and `markTentative($tentative)`.
    fn mark(
        saved: &IndexMap<String, Object>,
        kind: &str,
        key: &str,
        action: &str,
    ) -> Result<Object, Thrown> {
        let mapping = Self::mapping(saved, kind, key)?;
        write(&mapping, "action", action.into())?;
        write(&mapping, "updatedAt", now())?;
        Ok(mapping)
    }

    /// `personRows($data)`: first those without a target, then those with the
    /// most assignments.
    pub(crate) fn person_rows(&self, data: &ForecastData) -> Result<Vec<PersonRow>, Thrown> {
        let counts = data.counts().assignees;
        let mut planned = data.totals()?.assignees;
        let (people, placeholders) = (self.saved(PERSON)?, self.saved(PLACEHOLDER)?);
        let target = |saved: &IndexMap<String, Object>, id: i64| {
            let mapping = saved.get(&id.to_string());
            Ok::<_, Thrown>(mapping.map(of_mapping).transpose()?.flatten())
        };
        let mut rows = Vec::with_capacity(counts.len());
        for (assignee, assignments) in counts {
            let planned = planned.swap_remove(&assignee);
            let row = match assignee {
                Assignee::Person(id) => {
                    let person = data.people.get(&id);
                    let email = person.and_then(|person| person.email.clone());
                    let target = match target(&people, id)? {
                        Some(target) => Some(target),
                        None => self
                            .user(email.as_deref())?
                            .map(|user| Target::user(user).automatic()),
                    };
                    PersonRow {
                        name: data.person_name(id),
                        email,
                        is_archived: person.is_some_and(|person| person.is_archived),
                        assignee,
                        assignments,
                        planned,
                        target,
                    }
                }
                Assignee::Placeholder(id) => {
                    let placeholder = data.placeholders.get(&id);
                    let target = target(&placeholders, id)?;
                    PersonRow {
                        name: data.placeholder_name(id),
                        email: None,
                        is_archived: placeholder.is_some_and(|one| one.is_archived),
                        assignee,
                        assignments,
                        planned,
                        target: Some(target.unwrap_or_else(|| Target::new(Kind::Skip))),
                    }
                }
                Assignee::Everyone => continue,
            };
            rows.push(row);
        }
        // PHP has all people before the placeholders.
        rows.sort_by_key(|row| {
            let is_placeholder = matches!(row.assignee, Assignee::Placeholder(_));
            (
                row.target.is_some(),
                Reverse(row.assignments),
                is_placeholder,
            )
        });
        Ok(rows)
    }

    /// `projectRows($data, $withSuggestions)`, in the same order.
    pub(crate) fn project_rows(
        &self,
        data: &ForecastData,
        with_suggestions: bool,
    ) -> Result<Vec<ProjectRow>, Thrown> {
        let counts = data.counts().projects;
        let mut planned = data.totals()?.projects;
        let mut notes = data.notes();
        let saved = self.saved(A_PROJECT)?;
        let mut rows = Vec::with_capacity(counts.len());
        for (id, assignments) in counts {
            let project = data.projects.get(&id);
            let client = project.and_then(|project| data.client_name(project.client));
            let name = project.map_or_else(|| format!("#{id}"), |project| project.name.clone());
            let target = match saved.get(&id.to_string()) {
                Some(mapping) => of_mapping(mapping)?,
                None => None,
            };
            let target = self.target_of_project(data, id, &name, target)?;
            let suggestions = if with_suggestions && target.is_none() {
                self.suggester()?.suggest(client, &name)
            } else {
                Vec::new()
            };
            let notes = notes.remove(&id).unwrap_or_default();
            let own_notes = project.map(|project| project.notes.clone());
            rows.push(ProjectRow {
                id,
                client: client.map(str::to_owned),
                name,
                tags: project.map_or_else(Vec::new, |project| project.tags.clone()),
                is_archived: project.is_some_and(|project| project.is_archived),
                notes: own_notes.filter(|notes| !notes.is_empty()),
                assignment_notes: notes.into_iter().map(str::to_owned).collect(),
                assignments,
                planned: planned.swap_remove(&id),
                target,
                suggestions,
            });
        }
        rows.sort_by_key(|row| (row.target.is_some(), Reverse(row.assignments)));
        Ok(rows)
    }

    /// The stored target, or the one that its name gives.
    fn target_of_project(
        &self,
        data: &ForecastData,
        id: i64,
        name: &str,
        stored: Option<Target>,
    ) -> Result<Option<Target>, Thrown> {
        if let Some(target) = stored {
            let is_known = match target.reservation {
                Some(reservation) => self.reservations.find(reservation)?.is_some(),
                None => true,
            };
            if is_known {
                return Ok(Some(target));
            }
        }
        if data.is_time_off(id) {
            return Ok(Some(Target::new(Kind::TimeOff).automatic()));
        }
        let reservation = self.reservations.by_name(name)?;
        Ok(reservation.map(|id| Target::reservation(id).automatic()))
    }

    /// `save($kind, $forecastId, $target)`.
    pub(crate) fn save(&self, kind: &str, id: i64, target: &Target) -> Result<(), Thrown> {
        let mapping = Self::mapping(&self.saved(kind)?, kind, &id.to_string())?;
        apply(&mapping, target)?;
        self.store(&[mapping])
    }

    /// `acceptSuggestions(...)`: stores the best suggestion of each project, or
    /// of these projects only. Gives the number of them.
    pub(crate) fn accept(
        &self,
        data: &ForecastData,
        only: Option<&[i64]>,
        least: f64,
        is_stored: bool,
    ) -> Result<i64, Thrown> {
        let saved = self.saved(A_PROJECT)?;
        let mut mappings = Vec::new();
        for row in self.project_rows(data, true)? {
            let Some(best) = row.suggestions.first().filter(|best| best.score >= least) else {
                continue;
            };
            if only.is_some_and(|only| !only.contains(&row.id)) {
                continue;
            }
            let Some(project) = self.project(best.candidate.id)? else {
                continue;
            };
            let Some(customer) = related(&project, "customer")? else {
                continue;
            };
            // A decision that exists also changes for the rest of a dry run.
            let mapping = Self::mapping(&saved, A_PROJECT, &row.id.to_string())?;
            apply(&mapping, &Target::work(customer, Some(project)))?;
            mappings.push(mapping);
        }
        if is_stored {
            self.store(&mappings)?;
        }
        Ok(i64::try_from(mappings.len()).unwrap_or(i64::MAX))
    }

    /// `savedComment($kind, $forecastId)`, also if the target does not exist any
    /// more.
    pub(crate) fn saved_comment(&self, kind: &str, id: i64) -> Result<Option<String>, Thrown> {
        match self.saved(kind)?.get(&id.to_string()) {
            Some(mapping) => Ok(text(&read(mapping, "comment")?)),
            None => Ok(None),
        }
    }

    /// `forget($kind, $forecastId)`.
    pub(crate) fn forget(&self, kind: &str, id: i64) -> Result<(), Thrown> {
        match self.saved(kind)?.get(&id.to_string()) {
            Some(mapping) => self.database.remove(mapping),
            None => Ok(()),
        }
    }

    /// `tentativeTags()`.
    pub(crate) fn tentative_tags(&self) -> Result<Vec<String>, Thrown> {
        let mut tags = Vec::new();
        for (tag, mapping) in self.saved(TAG)? {
            if read_text(&mapping, "action")? == TENTATIVE {
                tags.push(tag);
            }
        }
        Ok(tags)
    }

    /// `saveTentativeTags($tags)`.
    pub(crate) fn save_tentative_tags(&self, tags: &[String]) -> Result<(), Thrown> {
        let saved = self.saved(TAG)?;
        let new = tags.iter().filter(|tag| !saved.contains_key(*tag));
        let mappings = saved.keys().chain(new).map(|tag| {
            let is_tentative = tags.contains(tag);
            let action = if is_tentative {
                TENTATIVE
            } else {
                Kind::Skip.name()
            };
            Self::mark(&saved, TAG, tag, action)
        });
        self.store(&mappings.collect::<Result<Vec<_>, _>>()?)
    }
}
