//! `Service/TargetResolver.php`: finds the project and the activity for an
//! event.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, read, read_text, related};
use kimai_rs::repository::choices::{activities_of, projects};
use kimai_rs::repository::objects;
use kimai_rs::repository::query::Viewer;
use php2rs_compatibility_tools::value::{Object, Thrown};

use crate::rules::{Rule, contains_word, matching, trim};

/// What the user can select.
pub(crate) struct Targets {
    pub(crate) projects: Vec<Object>,
    pub(crate) activities: Vec<Object>,
}

/// The texts of an event, and the rules of the user.
#[derive(Clone, Copy)]
pub(crate) struct Texts<'a> {
    pub(crate) title: &'a str,
    pub(crate) description: &'a str,
    pub(crate) rules: &'a str,
}

/// An entity and how it was found.
pub(crate) type Guess = Option<(Object, &'static str)>;

/// `findInText($needles, $text)`: the longest name that the text has.
fn find_in(names: &[(String, &Object)], text: &str) -> Option<Object> {
    let mut names: Vec<_> = names.iter().collect();
    names.sort_by_key(|(name, _)| std::cmp::Reverse(name.chars().count()));
    let mut names = names.into_iter();
    let (_, found) = names.find(|(name, _)| contains_word(text, name))?;
    Some((*found).clone())
}

/// `guess()`.
fn guess(
    candidates: &[&Object],
    texts: Texts<'_>,
    target: fn(Rule<'_>) -> Option<&str>,
) -> Result<Guess, Thrown> {
    let read_all = |property: &str| {
        let names = candidates.iter().map(|candidate| {
            let name = read_text(candidate, property)?;
            Ok((trim(&name).to_owned(), *candidate))
        });
        names.collect::<Result<Vec<_>, Thrown>>()
    };
    let (numbers, names) = (read_all("number")?, read_all("name")?);
    for (names, text, source) in [
        (&numbers, texts.title, "number"),
        (&names, texts.title, "title"),
        (&names, texts.description, "description"),
    ] {
        if let Some(found) = find_in(names, text) {
            return Ok(Some((found, source)));
        }
    }
    for wanted in matching(texts.rules, texts.title).filter_map(target) {
        let wanted = wanted.to_lowercase();
        for candidate in candidates {
            for property in ["name", "number"] {
                if read_text(candidate, property)?.to_lowercase() == wanted {
                    return Ok(Some(((*candidate).clone(), "rule")));
                }
            }
        }
    }
    Ok(None)
}

impl Targets {
    /// `load($user)`.
    pub(crate) fn load(database: &RequestDatabase, viewer: &Viewer) -> Result<Self, Thrown> {
        let projects = projects(database.manager()?, viewer, &[], &[], None, None)?;
        let projects = objects(&projects)?;
        let ids = projects.iter().map(id_of).collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<i64> = ids.into_iter().flatten().collect();
        let activities = objects(&activities_of(database, viewer, &[], &ids)?)?;
        Ok(Self {
            projects,
            activities,
        })
    }

    /// `findProject($id)`.
    pub(crate) fn project(&self, id: i64) -> Result<Option<Object>, Thrown> {
        find(self.projects.iter(), id)
    }

    /// `findActivity($id, $project)`.
    pub(crate) fn activity(
        &self,
        id: i64,
        project: Option<&Object>,
    ) -> Result<Option<Object>, Thrown> {
        find(self.activities_for(project)?.into_iter(), id)
    }

    /// `getActivitiesFor($project)`: those of the project, and the global ones
    /// if the project permits them.
    fn activities_for(&self, project: Option<&Object>) -> Result<Vec<&Object>, Thrown> {
        let id = project.map(id_of).transpose()?.flatten();
        let permits_global = match project {
            Some(project) => read(project, "globalActivities")?.is_truthy(),
            None => true,
        };
        let mut activities = Vec::new();
        for activity in &self.activities {
            let is_for_project = match related(activity, "project")? {
                None => permits_global,
                Some(owner) => id.is_some() && id_of(&owner)? == id,
            };
            if is_for_project {
                activities.push(activity);
            }
        }
        Ok(activities)
    }

    /// `guessProject()`.
    pub(crate) fn guess_project(&self, texts: Texts<'_>) -> Result<Guess, Thrown> {
        let projects: Vec<_> = self.projects.iter().collect();
        guess(&projects, texts, |rule| rule.project)
    }

    /// `guessActivity()`.
    pub(crate) fn guess_activity(
        &self,
        project: Option<&Object>,
        texts: Texts<'_>,
    ) -> Result<Guess, Thrown> {
        guess(&self.activities_for(project)?, texts, |rule| rule.activity)
    }
}

/// The entity with an id.
fn find<'a>(
    mut entities: impl Iterator<Item = &'a Object>,
    id: i64,
) -> Result<Option<Object>, Thrown> {
    let found = entities.find_map(|entity| match id_of(entity) {
        Ok(known) => (known == Some(id)).then(|| Ok(entity.clone())),
        Err(error) => Some(Err(error)),
    });
    found.transpose()
}
