//! The customers, projects and activities that the user can select:
//! `Service/BookingOptions.php` and the queries of `Service/QuickCreator.php`.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, read, read_text, related};
use kimai_rs::repository::choices::{activities_of, customers, projects};
use kimai_rs::repository::objects;
use kimai_rs::repository::query::Viewer;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::trim;

/// The length of the name of a tag.
const TAG_LENGTH: std::ops::RangeInclusive<usize> = 2..=100;

/// If a project permits the activities that have no project.
///
/// # Errors
///
/// The project cannot be read.
pub fn permits_global_activities(project: &Object) -> Result<bool, Thrown> {
    Ok(read(project, "globalActivities")?.is_truthy())
}

/// The id of the entity in a property.
///
/// # Errors
///
/// The entity cannot be read.
pub fn related_id(entity: &Object, property: &str) -> Result<Option<i64>, Thrown> {
    let other = related(entity, property)?;
    Ok(other.map(|other| id_of(&other)).transpose()?.flatten())
}

/// The entity with this id.
///
/// # Errors
///
/// An entity cannot be read.
pub fn with_id(entities: Vec<Object>, id: i64) -> Result<Option<Object>, Thrown> {
    first(entities, |entity| Ok(id_of(entity)? == Some(id)))
}

/// The first entity for which the test is true.
fn first(
    entities: Vec<Object>,
    is_wanted: impl Fn(&Object) -> Result<bool, Thrown>,
) -> Result<Option<Object>, Thrown> {
    for entity in entities {
        if is_wanted(&entity)? {
            return Ok(Some(entity));
        }
    }
    Ok(None)
}

/// `findByName()`: a name in capital letters is the same name.
pub(crate) fn by_name(
    entities: Vec<Object>,
    name: &str,
    is_wanted: impl Fn(&Object) -> Result<bool, Thrown>,
) -> Result<Option<Object>, Thrown> {
    let name = name.to_lowercase();
    first(entities, |entity| {
        Ok(read_text(entity, "name")?.to_lowercase() == name && is_wanted(entity)?)
    })
}

/// `fitsProject($activity, $project)`: an activity without a project fits, if
/// the project permits it.
///
/// # Errors
///
/// An entity cannot be read.
pub fn fits(activity: &Object, project: &Object) -> Result<bool, Thrown> {
    match related(activity, "project")? {
        None => permits_global_activities(project),
        Some(owner) => Ok(id_of(&owner)? == id_of(project)?),
    }
}

/// `groupProjectsByCustomer($projects)`: the customers in the order of their
/// first project. `describe` gives the values of a project.
///
/// # Errors
///
/// An entity cannot be read.
pub fn by_customer(
    projects: &[Object],
    describe: impl Fn(&Object) -> Result<PhpArray, Thrown>,
) -> Result<PhpArray, Thrown> {
    let mut customers: Vec<(Option<i64>, String, Vec<Value>)> = Vec::new();
    for project in projects {
        let id = related_id(project, "customer")?;
        let values = Value::Array(describe(project)?);
        if let Some((_, _, projects)) = customers.iter_mut().find(|(known, ..)| *known == id) {
            projects.push(values);
            continue;
        }
        let name = related(project, "customer")?;
        let name = name.map(|customer| read_text(&customer, "name"));
        customers.push((id, name.transpose()?.unwrap_or_default(), vec![values]));
    }
    let customers = customers.into_iter().map(|(_, name, projects)| {
        Value::Array(php_array!["name" => name, "projects" => PhpArray::list(projects)])
    });
    Ok(PhpArray::list(customers))
}

/// `parseTagNames($value)`: the names between the commas. The last of two
/// equal names stays.
#[must_use]
pub fn tag_names(value: &str) -> Vec<String> {
    let mut names: Vec<(String, String)> = Vec::new();
    for name in value.split(',').map(trim) {
        if !TAG_LENGTH.contains(&name.chars().count()) {
            continue;
        }
        let key = name.to_lowercase();
        if let Some((_, known)) = names.iter_mut().find(|(known, _)| *known == key) {
            name.clone_into(known);
        } else {
            names.push((key, name.to_owned()));
        }
    }
    names.into_iter().map(|(_, name)| name).collect()
}

/// What a user can select.
pub struct Choices<'a> {
    pub database: &'a RequestDatabase,
    pub viewer: Viewer,
}

impl Choices<'_> {
    /// `findCustomers($user)`.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn customers(&self) -> Result<Vec<Object>, Thrown> {
        let manager = self.database.manager()?;
        objects(&customers(manager, &self.viewer, &[], None)?)
    }

    /// `findProjects($user)`: those of today.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn projects(&self) -> Result<Vec<Object>, Thrown> {
        let manager = self.database.manager()?;
        let now = DateTimeImmutable::now();
        let projects = projects(manager, &self.viewer, &[], &[], Some(&now), None)?;
        objects(&projects)
    }

    /// `findActivities($user, $projects)`: those of the projects and the
    /// global ones. Without a project, only the global ones.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn activities(&self, projects: &[Object]) -> Result<Vec<Object>, Thrown> {
        let ids = projects.iter().map(id_of).collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<i64> = ids.into_iter().flatten().collect();
        objects(&activities_of(self.database, &self.viewer, &[], &ids)?)
    }

    /// `findProject($user, $id)`.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn project(&self, id: i64) -> Result<Option<Object>, Thrown> {
        with_id(self.projects()?, id)
    }

    /// `getCustomerNames($user)`.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn customer_names(&self) -> Result<PhpArray, Thrown> {
        let customers = self.customers()?;
        let names = customers.iter().map(|customer| read_text(customer, "name"));
        let names = names.collect::<Result<Vec<_>, _>>()?;
        Ok(PhpArray::list(names.into_iter().map(Value::from)))
    }
}
