//! `Service/ScopeResolver.php`, `Model/PlannerScope.php` and
//! `Model/ProjectOption.php`: the users and the projects that a planner can
//! see.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, items, read, related, text};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::user::{User, display_name_of, teams_of};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::page::Texts;

const ALL_PROJECTS: &str = "SELECT p.id, p.name, c.name AS customer FROM kimai2_projects p \
     INNER JOIN kimai2_customers c ON c.id = p.customer_id WHERE p.visible = 1 AND c.visible = 1";

/// The value of a column.
pub(crate) fn column(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// The text of a column.
pub(crate) fn column_text(row: &PhpArray, name: &str) -> String {
    text(&column(row, name)).unwrap_or_default()
}

/// The number of a column.
pub(crate) fn column_number(row: &PhpArray, name: &str) -> i64 {
    to_int(&column(row, name))
}

/// The marks of the values in a statement.
pub(crate) fn marks(count: usize) -> String {
    vec!["?"; count].join(", ")
}

/// `ProjectOption::label($project, $customer)`.
pub(crate) fn label(project: &str, customer: &str) -> String {
    format!("{project} [{customer}]")
}

/// A user whose week can be planned.
#[derive(Clone)]
pub(crate) struct Person {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) entity: Object,
}

/// A visible project.
pub(crate) struct Project {
    pub(crate) id: i64,
    pub(crate) label: String,
}

/// `PlannerScope`.
pub(crate) struct Scope {
    pub(crate) is_admin: bool,
    /// The teams that the planner leads.
    teams: Vec<String>,
    /// By the name.
    pub(crate) users: Vec<Person>,
    /// By the label.
    pub(crate) projects: Vec<Project>,
}

/// The enabled users, each one time and by the name.
fn people(entities: Vec<Object>) -> Result<Vec<Person>, Thrown> {
    let mut people = Vec::<Person>::new();
    for entity in entities {
        let id = id(&entity)?;
        if !read(&entity, "enabled")?.is_truthy() || people.iter().any(|known| known.id == id) {
            continue;
        }
        people.push(Person {
            id,
            name: display_name_of(&entity)?,
            entity,
        });
    }
    people.sort_by_key(|person| person.name.to_ascii_lowercase());
    Ok(people)
}

/// The name of a led team and its members, by the id of the team.
type Team = (i64, String, Vec<Object>);

/// The teams that a user leads.
fn led_teams(database: &RequestDatabase, planner: &User) -> Result<Vec<Team>, Thrown> {
    let Some(user) = run_now(database.manager()?.find(USER, planner.id().into()))? else {
        return Ok(Vec::new());
    };
    let mut led = Vec::new();
    for team in teams_of(&user)? {
        let mut users = Vec::new();
        let mut is_led = false;
        for member in items(&team, "members")? {
            let Some(person) = related(&member, "user")? else {
                continue;
            };
            if id(&person)? == planner.id() {
                is_led = read(&member, "teamlead")?.is_truthy();
            }
            users.push(person);
        }
        if is_led {
            let name = text(&read(&team, "name")?).unwrap_or_default();
            led.push((id(&team)?, name, users));
        }
    }
    Ok(led)
}

/// `loadProjects($teamIds)`. Without teams the planner sees all projects.
fn projects(database: &RequestDatabase, teams: Option<&[i64]>) -> Result<Vec<Project>, Thrown> {
    let mut statement = ALL_PROJECTS.to_owned();
    let mut values = Vec::new();
    for (table, owner) in [
        ("kimai2_projects_teams", ("project_id", "p.id")),
        ("kimai2_customers_teams", ("customer_id", "c.id")),
    ] {
        let Some(teams) = teams else {
            continue;
        };
        let (column, id) = owner;
        let of_owner = format!("SELECT 1 FROM {table} t WHERE t.{column} = {id}");
        statement = format!(
            "{statement} AND (NOT EXISTS ({of_owner}) OR EXISTS ({of_owner} AND t.team_id IN ({})))",
            marks(teams.len())
        );
        values.extend(teams.iter().map(|id| Value::Int(*id)));
    }
    statement.push_str(" ORDER BY c.name, p.name");
    let rows = database.rows(&statement, &PhpArray::list(values))?;
    let projects = rows.iter().map(|row| Project {
        id: column_number(row, "id"),
        label: label(&column_text(row, "name"), &column_text(row, "customer")),
    });
    let mut projects: Vec<_> = projects.collect();
    projects.sort_by_key(|project| project.label.to_ascii_lowercase());
    Ok(projects)
}

impl Scope {
    /// `resolve($planner)`.
    pub(crate) fn of(database: &RequestDatabase, planner: &User) -> Result<Self, Thrown> {
        if planner.is_admin() || planner.is_super_admin() {
            let users = run_now(database.manager()?.get_repository(USER)?.find_all())?;
            return Ok(Self {
                is_admin: true,
                teams: Vec::new(),
                users: people(users)?,
                projects: projects(database, None)?,
            });
        }
        let (mut ids, mut teams, mut users) = (Vec::new(), Vec::new(), Vec::new());
        for (id, name, members) in led_teams(database, planner)? {
            ids.push(id);
            teams.push(name);
            users.extend(members);
        }
        teams.sort();
        let projects = if ids.is_empty() {
            Vec::new()
        } else {
            projects(database, Some(&ids))?
        };
        Ok(Self {
            is_admin: false,
            teams,
            users: people(users)?,
            projects,
        })
    }

    /// `canPlan()`: an administrator, or the lead of a team.
    pub(crate) const fn can_plan(&self) -> bool {
        self.is_admin || !self.teams.is_empty()
    }

    /// `getUser($id)`.
    pub(crate) fn user(&self, id: i64) -> Option<&Person> {
        self.users.iter().find(|person| person.id == id)
    }

    /// Whether the planner sees the plan of a user. An administrator sees also
    /// those of users who are disabled now.
    pub(crate) fn has_plan_of(&self, user: i64) -> bool {
        self.is_admin || self.user(user).is_some()
    }

    /// `allowsProject($id)`.
    pub(crate) fn has_project(&self, id: i64) -> bool {
        self.projects.iter().any(|project| project.id == id)
    }

    /// `allowsRow($userId, $projectId)`.
    pub(crate) fn has_row(&self, user: i64, project: i64) -> bool {
        self.is_admin || (self.user(user).is_some() && self.has_project(project))
    }

    /// The scope as the templates read it.
    pub(crate) fn value(&self, texts: &Texts) -> Result<PhpArray, Thrown> {
        let caption = if self.is_admin {
            texts.text("weekly_planning.scope.admin")?
        } else {
            let values = php_array!["%teams%" => self.teams.join(", ")];
            texts.text_with("weekly_planning.scope.teams", &values)?
        };
        let users = self.users.iter();
        let users = users.map(|person| Value::Object(person.entity.clone()));
        Ok(php_array![
            "canPlan" => self.can_plan(),
            "users" => PhpArray::list(users),
            "caption" => caption,
        ])
    }
}
