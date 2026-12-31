//! `Service/ReportScope.php` and `Service/SummaryService.php`: the records of
//! the summary, and the choices of its filter.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TIMESHEET, USER};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::{User, display_name_of};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;

/// The characters that `trim()` removes.
const SPACES: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
pub(crate) const DAY: &str = "Y-m-d";

/// Something that a record belongs to.
#[derive(Clone)]
pub(crate) struct Part {
    pub(crate) id: i64,
    pub(crate) name: String,
}

/// `SummaryEntry`: a record that has ended.
pub(crate) struct Entry {
    pub(crate) date: DateTimeImmutable,
    pub(crate) duration: i64,
    pub(crate) billable: bool,
    pub(crate) description: String,
    pub(crate) user: Part,
    pub(crate) customer: Part,
    pub(crate) project: Part,
    pub(crate) activity: Part,
}

impl Entry {
    fn read(row: &PhpArray) -> Option<Self> {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let words = |name: &str| text(&field(name)).unwrap_or_default();
        let part = |id: &str, name: &str| Part {
            id: to_int(&field(id)),
            name: words(name),
        };
        let mut user = part("userId", "username");
        let alias = words("alias").trim_matches(SPACES).to_owned();
        if !alias.is_empty() {
            user.name = alias;
        }
        Some(Self {
            date: date_of(&field("day"))?,
            duration: to_int(&field("duration")),
            billable: field("billable").is_truthy(),
            description: words("description").trim_matches(SPACES).to_owned(),
            user,
            customer: part("customerId", "customerName"),
            project: part("projectId", "projectName"),
            activity: part("activityId", "activityName"),
        })
    }

    /// `getProjectLabel()`.
    pub(crate) fn project_label(&self) -> String {
        format!("{} [{}]", self.project.name, self.customer.name)
    }
}

/// `SummaryFilter`.
pub(crate) struct Filter {
    pub(crate) from: DateTimeImmutable,
    pub(crate) to: DateTimeImmutable,
    pub(crate) users: Vec<i64>,
    pub(crate) customers: Vec<i64>,
    pub(crate) projects: Vec<i64>,
    pub(crate) activities: Vec<i64>,
    pub(crate) top: usize,
}

/// `ReportScope`: the users whose records the viewer can see.
pub(crate) struct Scope {
    /// The users by name, with those that are not enabled.
    users: Vec<(Part, bool)>,
    /// The viewer can see all records, also those of users that do not exist.
    sees_everyone: bool,
}

impl Scope {
    /// `visibleUsers($viewer)`.
    pub(crate) fn new(services: &Services, viewer: &User) -> Result<Self, Throwable> {
        let sees_everyone = viewer.is_admin() || services.viewer(viewer)?.sees_all_data;
        let load = || {
            let mut users = Vec::new();
            let manager = services.database.manager()?;
            for entity in run_now(manager.get_repository(USER)?.find_all())? {
                let user = User::from_entity(&entity)?;
                if sees_everyone || services.permissions.can_access(&user, viewer, false)? {
                    let name = display_name_of(&entity)?;
                    users.push((
                        Part {
                            id: user.id(),
                            name,
                        },
                        user.is_enabled(),
                    ));
                }
            }
            users.sort_by_cached_key(|(user, _)| user.name.to_ascii_lowercase());
            Ok::<_, Thrown>(users)
        };
        Ok(Self {
            users: load().map_err(throwable)?,
            sees_everyone,
        })
    }
}

fn list(ids: impl IntoIterator<Item = i64>) -> Value {
    PhpArray::list(ids.into_iter().map(Value::Int)).into()
}

/// `getEntries($viewer, $filter)`: the records of the period, the first day
/// first.
pub(crate) fn entries(
    database: &RequestDatabase,
    scope: &Scope,
    filter: &Filter,
) -> Result<Vec<Entry>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    let expr = builder.expr();
    let is_between = expr.between("t.date", ":from", ":to")?;
    builder
        .select(vec![
            "t.date AS day, t.duration AS duration".into(),
            "t.billable AS billable, t.description AS description".into(),
            "u.id AS userId, u.alias AS alias, u.username AS username".into(),
            "c.id AS customerId, c.name AS customerName".into(),
            "p.id AS projectId, p.name AS projectName".into(),
            "a.id AS activityId, a.name AS activityName".into(),
        ])?
        .from(TIMESHEET, "t", None)?
        .join("t.user", "u", None, None, None)?
        .join("t.project", "p", None, None, None)?
        .join("p.customer", "c", None, None, None)?
        .join("t.activity", "a", None, None, None)?
        .and_where(vec![expr.is_not_null("t.end").into()])?
        .and_where(vec![is_between.into()])?
        .set_parameter("from", filter.from.format(DAY), None)
        .set_parameter("to", filter.to.format(DAY), None)
        .order_by("t.date", Some("ASC".into()))?
        .add_order_by("t.begin", Some("ASC".into()))?;
    if !scope.sees_everyone {
        // The viewer is always one of the users, so the list is not empty.
        let users = list(scope.users.iter().map(|(user, _)| user.id));
        builder
            .and_where(vec![expr.r#in("u.id", ":scope")?.into()])?
            .set_parameter("scope", users, None);
    }
    for (name, field, ids) in [
        ("users", "u.id", &filter.users),
        ("customers", "c.id", &filter.customers),
        ("projects", "p.id", &filter.projects),
        ("activities", "a.id", &filter.activities),
    ] {
        if !ids.is_empty() {
            builder
                .and_where(vec![expr.r#in(field, format!(":{name}"))?.into()])?
                .set_parameter(name, list(ids.iter().copied()), None);
        }
    }
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    Ok(rows
        .filter_map(Value::as_array)
        .filter_map(Entry::read)
        .collect())
}

/// `getOptions($viewer)`: the choices of the filter.
pub(crate) struct Options {
    pub(crate) users: Vec<Part>,
    pub(crate) customers: Vec<Part>,
    pub(crate) projects: Vec<Part>,
    pub(crate) activities: Vec<Part>,
}

impl Options {
    pub(crate) fn new(database: &RequestDatabase, scope: &Scope) -> Result<Self, Thrown> {
        let enabled = scope.users.iter().filter(|(_, is_enabled)| *is_enabled);
        let customers =
            format!("SELECT e.id, e.name FROM {CUSTOMER} e WHERE e.visible = true ORDER BY e.name");
        let projects = format!(
            "SELECT e.id, e.name, c.name AS customer FROM {PROJECT} e JOIN e.customer c \
             WHERE e.visible = true AND c.visible = true ORDER BY c.name, e.name"
        );
        let activities =
            format!("SELECT e.id, e.name FROM {ACTIVITY} e WHERE e.visible = true ORDER BY e.name");
        Ok(Self {
            users: enabled.map(|(user, _)| user.clone()).collect(),
            customers: parts(database, &customers)?,
            projects: parts(database, &projects)?,
            activities: parts(database, &activities)?,
        })
    }

    /// The choices as the template reads them: the names by their numbers.
    pub(crate) fn value(&self) -> PhpArray {
        let lists = [
            ("users", &self.users),
            ("customers", &self.customers),
            ("projects", &self.projects),
            ("activities", &self.activities),
        ];
        let names = |parts: &[Part]| {
            let parts = parts.iter();
            let names = parts.map(|part| (Key::Int(part.id), Value::from(part.name.as_str())));
            Value::from(names.collect::<PhpArray>())
        };
        let lists = lists.map(|(name, parts)| (name, names(parts)));
        PhpArray::from_iter(lists)
    }
}

/// The number and the name of each row. A project has the name of its customer
/// behind its own.
fn parts(database: &RequestDatabase, dql: &str) -> Result<Vec<Part>, Thrown> {
    let query = database.manager()?.create_query(dql);
    let rows = run_now(query.get_array_result())?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    let rows = rows.filter_map(Value::as_array).map(|row| {
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let mut name = text(&field("name")).unwrap_or_default();
        if let Some(customer) = text(&field("customer")) {
            name = format!("{name} [{customer}]");
        }
        Part {
            id: to_int(&field("id")),
            name,
        }
    });
    Ok(rows.collect())
}
