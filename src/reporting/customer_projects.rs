//! `src/Reporting/CustomerMonthlyProjects/CustomerMonthlyProjectsRepository.php`:
//! the work of the users in the activities of each project.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use super::statistic::Amounts;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, text};
use crate::doctrine::mapping::USER;
use crate::repository::find_by_ids;
use crate::repository::project_report::{
    CustomerQuery, activity_names, by_activity_and_user, project_names,
};
use crate::user::display_name_of;

/// Something with a name and its work.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub id: i64,
    pub name: String,
    pub amounts: Amounts,
}

impl Entry {
    fn value(&self) -> PhpArray {
        php_array![
            "id" => self.id,
            "name" => self.name.as_str(),
            "duration" => self.amounts.duration,
            "rate" => self.amounts.rate,
            "internalRate" => self.amounts.internal_rate,
        ]
    }
}

/// The work in one activity of a project.
#[derive(Debug, Default)]
pub struct ActivityWork {
    pub entry: Entry,
    pub users: Vec<Entry>,
}

/// The work in a project.
#[derive(Debug, Default)]
pub struct ProjectWork {
    pub entry: Entry,
    pub customer: i64,
    pub customer_name: String,
    pub currency: Option<String>,
    pub activities: Vec<ActivityWork>,
}

impl ProjectWork {
    /// The rows of the table that the project needs.
    pub fn max_users(&self) -> usize {
        let counts = self.activities.iter().map(|activity| activity.users.len());
        counts.max().unwrap_or(0)
    }

    fn value(&self) -> PhpArray {
        let activities = self.activities.iter().map(|activity| {
            let users = activity.users.iter();
            let users = users.map(|user| (Key::Int(user.id), Value::from(user.value())));
            let mut value = activity.entry.value();
            value.insert("users", PhpArray::from_iter(users).into());
            (Key::Int(activity.entry.id), Value::from(value))
        });
        let mut value = self.entry.value();
        value.insert("customer", self.customer_name.as_str().into());
        value.insert("customer_id", self.customer.into());
        value.insert("activities", PhpArray::from_iter(activities).into());
        let rows = i64::try_from(self.max_users()).unwrap_or(i64::MAX);
        value.insert("max_users", rows.into());
        value
    }
}

/// `ReportStats`.
#[derive(Debug, Default)]
pub struct CustomerReport {
    pub projects: Vec<ProjectWork>,
    /// The ids and the names of all activities, for the columns.
    pub activities: Vec<(i64, String)>,
    /// The columns of the projects, by their ids.
    names: PhpArray,
}

/// The entry with an id, which is added if it is new.
fn at<T: Default>(entries: &mut Vec<T>, id: i64, entry: fn(&mut T) -> &mut Entry) -> &mut T {
    let index = entries.iter_mut().position(|known| entry(known).id == id);
    let index = index.unwrap_or_else(|| {
        let mut new = T::default();
        entry(&mut new).id = id;
        entries.push(new);
        entries.len() - 1
    });
    &mut entries[index]
}

/// A column of a row.
fn column(rows: &PhpArray, id: i64, name: &str) -> Value {
    let row = rows.get(&Key::Int(id)).and_then(Value::as_array);
    let value = row.and_then(|row| row.get(&Key::from(name)).cloned());
    value.unwrap_or_default()
}

fn name(rows: &PhpArray, id: i64, column_name: &str) -> String {
    text(&column(rows, id, column_name)).unwrap_or_default()
}

impl CustomerReport {
    /// `getGroupedByCustomerProjectActivityUser()`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load(database: &RequestDatabase, query: &CustomerQuery<'_>) -> Result<Self, Thrown> {
        let manager = database.manager()?;
        let found = by_activity_and_user(database, query)?;
        let ids = |index: usize| found.iter().map(|(key, _)| key[index]).collect::<Vec<_>>();
        let names = project_names(manager, &ids(0))?;
        let activity_names = activity_names(manager, &ids(1))?;
        let mut users = PhpArray::new();
        for user in find_by_ids(manager, USER, &ids(2), &[])? {
            let row = php_array!["name" => display_name_of(&user)?];
            users.insert(id(&user)?, row.into());
        }

        let mut projects: Vec<ProjectWork> = Vec::new();
        for ([project_id, activity_id, user_id], amounts) in found {
            let project = at(&mut projects, project_id, |project| &mut project.entry);
            project.entry.amounts.add(amounts);
            let activities = &mut project.activities;
            let activity = at(activities, activity_id, |activity| &mut activity.entry);
            activity.entry.amounts.add(amounts);
            activity.entry.name = name(&activity_names, activity_id, "name");
            let user = at(&mut activity.users, user_id, |user| user);
            user.amounts.add(amounts);
            user.name = name(&users, user_id, "name");
        }
        for project in &mut projects {
            let id = project.entry.id;
            project.entry.name = name(&names, id, "name");
            project.customer = to_int(&column(&names, id, "customer_id"));
            project.customer_name = name(&names, id, "customer");
            project.currency = text(&column(&names, id, "currency"));
        }
        let activities = activity_names.values().filter_map(Value::as_array);
        let activities = activities.map(|row| {
            let field = |name| row.get(&Key::from(name)).cloned().unwrap_or_default();
            (
                to_int(&field("id")),
                text(&field("name")).unwrap_or_default(),
            )
        });
        Ok(Self {
            projects,
            activities: activities.collect(),
            names,
        })
    }

    /// The array for the template.
    pub fn value(&self) -> PhpArray {
        let projects = self.projects.iter();
        let projects = projects.map(|project| {
            let value = Value::from(project.value());
            (Key::Int(project.entry.id), value)
        });
        let activities = self.activities.iter().map(|(id, name)| {
            let row = php_array!["id" => *id, "name" => name.as_str()];
            (Key::Int(*id), Value::from(row))
        });
        php_array![
            "stats" => PhpArray::from_iter(projects),
            "projects" => self.names.clone(),
            "activities" => PhpArray::from_iter(activities),
        ]
    }
}
