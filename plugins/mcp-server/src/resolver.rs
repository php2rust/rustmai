//! `Resolver/EntityResolver.php`: finds a customer, a project or an activity
//! by its id or its name. It never guesses: with more than one match, the
//! agent gets all candidates with their ids.

use kimai_rs::doctrine::entity::{id, read_text};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT};
use kimai_rs::repository;
use kimai_rs::repository::query::{
    ActivityQuery, BaseQuery, CustomerQuery, ProjectQuery, Visibility,
};
use kimai_rs::search_term::SearchTerm;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::run_now::run_now;

use crate::failure::Failure;
use crate::tools::{Context, text};

/// The most candidates in a message.
const MOST_CANDIDATES: usize = 10;

/// `NarrowingTerm::sanitize($needle)`: a colon and an exclamation mark have a
/// meaning in a search, so that the search would not find names with them.
pub(crate) fn search_term(needle: &str) -> SearchTerm {
    SearchTerm::new(&needle.replace([':', '!'], " "))
}

/// The id, if the value looks like one.
fn id_in(needle: &Value) -> Option<i64> {
    let is_id = matches!(needle, Value::Int(_)) || {
        let text = text(needle);
        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
    };
    is_id.then(|| to_int(needle))
}

fn ambiguous(needle: &str, label: &str, matches: &[Object]) -> Result<Failure, Thrown> {
    let names = matches.iter().take(MOST_CANDIDATES);
    let names = names.map(|entity| {
        let name = read_text(entity, "name")?;
        Ok(format!("{name} (ID {})", id(entity)?))
    });
    let names = names.collect::<Result<Vec<_>, Thrown>>()?.join(", ");
    let count = matches.len();
    let more = match count.saturating_sub(MOST_CANDIDATES) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Ok(Failure::refused(format!(
        "The {label} name \"{needle}\" is ambiguous — {count} matches: {names}{more}. Retry using \
         the numeric ID."
    )))
}

/// `pickOne($needle, $candidates, $label, $scope)`. The search of the database
/// also looks at the comment, the number and more, so only the names count
/// here: first the same name, then the same name in another case, and then a
/// name with the text in it.
fn pick_one(
    needle: &str,
    candidates: Vec<Object>,
    label: &str,
    scope: &str,
) -> Result<Object, Failure> {
    let lowered = needle.to_lowercase();
    let (mut exact, mut insensitive, mut named) = (vec![], vec![], vec![]);
    for candidate in candidates {
        let name = read_text(&candidate, "name")?;
        let lowered_name = name.to_lowercase();
        if name == needle {
            exact.push(candidate.clone());
        }
        if lowered_name == lowered {
            insensitive.push(candidate.clone());
        }
        if lowered_name.contains(&lowered) {
            named.push(candidate);
        }
    }
    for matches in [exact, insensitive, named] {
        match matches.as_slice() {
            [] => {}
            [only] => return Ok(only.clone()),
            matches => return Err(ambiguous(needle, label, matches)?),
        }
    }
    let message = format!("No {label} found matching \"{needle}\"{scope}.");
    Err(Failure::Refused(message))
}

impl Context<'_> {
    fn by_id(&self, class: &str, id: i64, label: &str) -> Result<Object, Failure> {
        let entity = run_now(self.manager()?.find(class, Value::Int(id)))?;
        entity.ok_or_else(|| Failure::Refused(format!("No {label} found with ID {id}.")))
    }

    /// `resolveCustomer($needle, $includeInvisible)`.
    pub(crate) fn customer(
        &self,
        needle: &Value,
        visibility: Visibility,
    ) -> Result<Object, Failure> {
        if let Some(id) = id_in(needle) {
            return self.by_id(CUSTOMER, id, "customer");
        }
        let needle = text(needle);
        let mut query = CustomerQuery::new(self.viewer.clone());
        query.visibility = visibility;
        search(&mut query.base, &needle);
        let candidates = repository::customer::find_all(self.manager()?, &query)?;
        pick_one(&needle, candidates, "customer", "")
    }

    /// `resolveProject($needle, null, $includeInvisible)`.
    pub(crate) fn project(
        &self,
        needle: &Value,
        visibility: Visibility,
    ) -> Result<Object, Failure> {
        if let Some(id) = id_in(needle) {
            return self.by_id(PROJECT, id, "project");
        }
        let needle = text(needle);
        let mut query = ProjectQuery::new(self.viewer.clone());
        query.visibility = visibility;
        search(&mut query.base, &needle);
        let candidates = repository::project::find_all(self.manager()?, &query)?;
        pick_one(&needle, candidates, "project", "")
    }

    /// `resolveActivity($needle, $project, $includeInvisible)`: an activity of
    /// the project or a global one.
    pub(crate) fn activity(
        &self,
        needle: &Value,
        project: Option<&Object>,
        visibility: Visibility,
    ) -> Result<Object, Failure> {
        if let Some(id) = id_in(needle) {
            return self.by_id(ACTIVITY, id, "activity");
        }
        let needle = text(needle);
        let mut query = ActivityQuery::new(self.viewer.clone());
        query.visibility = visibility;
        search(&mut query.base, &needle);
        let scope = if let Some(project) = project {
            query.projects = vec![id(project)?];
            format!(" in project \"{}\"", read_text(project, "name")?)
        } else {
            String::new()
        };
        let candidates = repository::activity::find_all(self.manager()?, &query)?;
        pick_one(&needle, candidates, "activity", &scope)
    }
}

fn search(query: &mut BaseQuery, needle: &str) {
    query.search_term = Some(search_term(needle));
}
