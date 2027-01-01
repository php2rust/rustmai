//! `getQueryBuilderForFormType()` of the repositories: the customers,
//! projects, activities and tags that a user can select in a form.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::expr::Andx;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::list;
use super::query::Viewer;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::read;
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, INVOICE_TEMPLATE, PROJECT, TAG, TEAM, USER};

/// The type of a parameter that is `true` or `false`.
pub const BOOLEAN: &str = "boolean";

/// `getPermissionCriteria()`: each of these entities has no team, or a team
/// of the user. The names are the aliases in the query.
///
/// # Errors
///
/// A condition is not valid.
pub fn add_permissions(
    builder: &mut QueryBuilder,
    viewer: &Viewer,
    entities: &[&str],
) -> Result<(), Thrown> {
    if viewer.sees_all_data {
        return Ok(());
    }
    let expr = builder.expr();
    let permissions = expr.and_x(Vec::new())?;
    for entity in entities {
        let has_no_team = format!("SIZE({entity}.teams) = 0");
        if viewer.teams.is_empty() {
            permissions.add(has_no_team)?;
        } else {
            let is_member = expr.is_member_of(":teams", &format!("{entity}.teams"));
            permissions.add(expr.or_x(vec![has_no_team.into(), is_member.into()])?)?;
        }
    }
    if !viewer.teams.is_empty() {
        let teams: Vec<i64> = viewer.teams.iter().map(|team| team.id).collect();
        builder.set_parameter("teams", list(&teams), None);
    }
    builder.and_where(vec![permissions.into()])?;
    Ok(())
}

/// The permissions for the projects `p` of the customers `c`.
pub(super) fn add_project_permissions(
    builder: &mut QueryBuilder,
    viewer: &Viewer,
) -> Result<(), Thrown> {
    // Kimai has another order for a user without a team.
    let entities = if viewer.teams.is_empty() {
        ["c", "p"]
    } else {
        ["p", "c"]
    };
    add_permissions(builder, viewer, &entities)
}

/// The usual condition, or one of the selected entities. A selected entity
/// can be hidden, but the user must have the permission for it.
fn add_selected(
    builder: &mut QueryBuilder,
    main: Andx,
    alias: &str,
    name: &str,
    selected: &[i64],
) -> Result<(), Thrown> {
    let expr = builder.expr();
    let either = expr.or_x(Vec::new())?;
    if !selected.is_empty() {
        either.add(expr.r#in(&format!("{alias}.id"), format!(":{name}"))?)?;
        builder.set_parameter(name, list(selected), None);
    }
    either.add(main)?;
    builder.and_where(vec![either.into()])?;
    Ok(())
}

/// The customers for this user, without the `ignored` one.
///
/// # Errors
///
/// The query is not valid.
pub fn customers(
    manager: &EntityManager,
    viewer: &Viewer,
    selected: &[i64],
    ignored: Option<i64>,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("c")])?
        .from(CUSTOMER, "c", None)?
        .order_by("c.name", Some("ASC".into()))?
        .set_parameter("visible", true, Some(BOOLEAN.into()));
    let mut main = expr.and_x(vec![expr.eq("c.visible", ":visible").into()])?;
    if let Some(ignored) = ignored {
        main = expr.and_x(vec![main.into(), expr.neq("c.id", ":ignored").into()])?;
        builder.set_parameter("ignored", ignored, None);
    }
    add_selected(&mut builder, main, "c", "customer", selected)?;
    add_permissions(&mut builder, viewer, &["c"])?;
    Ok(builder)
}

/// The teams that this user leads, or all of them.
///
/// # Errors
///
/// The query is not valid.
pub fn teams(manager: &EntityManager, viewer: &Viewer) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("t")])?
        .from(TEAM, "t", None)?
        .order_by("t.name", Some("ASC".into()))?;
    add_lead(&mut builder, viewer)?;
    Ok(builder)
}

/// `addPermissionCriteria()` of the teams: the user leads the team.
pub(super) fn add_lead(builder: &mut QueryBuilder, viewer: &Viewer) -> Result<(), Thrown> {
    if viewer.sees_all_data {
        return Ok(());
    }
    let expr = builder.expr();
    let is_lead = expr.and_x(vec![
        expr.eq("members.user", ":id").into(),
        expr.eq("members.teamlead", true).into(),
    ])?;
    builder
        .left_join("t.members", "members", None, None, None)?
        .and_where(vec![expr.or_x(vec![is_lead.into()])?.into()])?
        .set_parameter("id", viewer.id, None);
    Ok(())
}

/// The enabled users that this user can select: the members of the teams that
/// the user leads, and the user.
///
/// # Errors
///
/// The query is not valid.
pub fn users(manager: &EntityManager, viewer: &Viewer) -> Result<QueryBuilder, Thrown> {
    let mut builder = all_users(manager, viewer)?;
    let is_enabled = builder.expr().eq("u.enabled", ":enabled");
    builder.and_where(vec![is_enabled.into()])?.set_parameter(
        "enabled",
        true,
        Some(BOOLEAN.into()),
    );
    Ok(builder)
}

/// The same with the users who cannot sign in (`setVisibility()` with
/// `SHOW_BOTH`).
///
/// # Errors
///
/// The query is not valid.
pub fn all_users(manager: &EntityManager, viewer: &Viewer) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    let name = "COALESCE(NULLIF(u.alias, ''), u.username) as HIDDEN userOrder";
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?
        .and_where(vec![expr.eq("u.systemAccount", ":system").into()])?
        .set_parameter("system", false, Some(BOOLEAN.into()))
        .add_select(vec![Value::from(name)])?
        .order_by("userOrder", Some("ASC".into()))?;
    if viewer.sees_all_data {
        return Ok(builder);
    }
    let either = expr.or_x(Vec::new())?;
    let mut led = viewer.teams.iter().filter(|team| team.is_led).peekable();
    if led.peek().is_some() {
        let mut members: Vec<i64> = Vec::new();
        for &member in led.flat_map(|team| &team.members) {
            if !members.contains(&member) {
                members.push(member);
            }
        }
        builder.set_parameter("teamMember", list(&members), None);
        either.add(expr.r#in("u.id", ":teamMember")?)?;
    }
    either.add(expr.eq("u.id", ":self"))?;
    builder
        .set_parameter("self", viewer.id, None)
        .and_where(vec![either.into()])?;
    Ok(builder)
}

/// The templates of the invoices.
///
/// # Errors
///
/// The query is not valid.
pub fn invoice_templates(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("t")])?
        .from(INVOICE_TEMPLATE, "t", None)?
        .order_by("t.name", None)?;
    Ok(builder)
}

/// `addProjectStartAndEndDate()`: the project has begun and has not ended on
/// the first and on the last day of a period.
pub(super) fn add_period(
    builder: &mut QueryBuilder,
    main: &Andx,
    start: Option<&DateTimeImmutable>,
    end: Option<&DateTimeImmutable>,
) -> Result<(), Thrown> {
    let expr = builder.expr();
    let begun = ("DATE(p.start) <= DATE", "p.start");
    let not_ended = ("DATE(p.end) >= DATE", "p.end");
    for (parameter, day, rules) in [
        ("start", start, [begun, not_ended]),
        ("end", end, [not_ended, begun]),
    ] {
        let Some(day) = day else {
            continue;
        };
        let period = expr.and_x(Vec::new())?;
        for (comparison, column) in rules {
            period.add(expr.or_x(vec![
                format!("{comparison}(:{parameter})").into(),
                expr.is_null(column).into(),
            ])?)?;
        }
        main.add(period)?;
        builder.set_parameter(parameter, DateTime::object(day.clone()), None);
    }
    Ok(())
}

/// The projects of these customers, or of all: those of one day, or those of
/// each date. The `ignored` one is not there.
///
/// # Errors
///
/// The query is not valid.
pub fn projects(
    manager: &EntityManager,
    viewer: &Viewer,
    selected: &[i64],
    customers: &[i64],
    day: Option<&DateTimeImmutable>,
    ignored: Option<i64>,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("p")])?
        .from(PROJECT, "p", None)?
        .left_join("p.customer", "c", None, None, None)?
        .add_order_by("c.name", Some("ASC".into()))?
        .add_order_by("p.name", Some("ASC".into()))?
        .set_parameter("visible", true, Some(BOOLEAN.into()))
        .set_parameter("customer_visible", true, Some(BOOLEAN.into()));
    let mut main = expr.and_x(vec![
        expr.eq("p.visible", ":visible").into(),
        expr.eq("c.visible", ":customer_visible").into(),
    ])?;
    if let Some(day) = day {
        builder.add_select(vec![Value::from("c")])?;
        add_period(&mut builder, &main, Some(day), Some(day))?;
    }
    if !customers.is_empty() {
        main.add(expr.r#in("p.customer", ":customer")?)?;
        builder.set_parameter("customer", list(customers), None);
    }
    if let Some(ignored) = ignored {
        main = expr.and_x(vec![main.into(), expr.neq("p.id", ":ignored").into()])?;
        builder.set_parameter("ignored", ignored, None);
    }
    add_selected(&mut builder, main, "p", "project", selected)?;
    add_project_permissions(&mut builder, viewer)?;
    Ok(builder)
}

/// Whose activities a form shows.
#[derive(Debug, Clone, Copy)]
pub enum ActivityScope<'a> {
    /// Only the activities that have no project.
    Global,
    /// The activities that have no project, and those of all visible projects.
    All,
    /// The activities of these projects.
    Projects {
        ids: &'a [i64],
        /// Also the activities that have no project. One project can refuse
        /// them (`isGlobalActivities()`).
        includes_global: bool,
    },
}

/// `setWithCustomer(true)`: the query of [`projects`] loads the customers too.
/// Without them, a form that shows all projects has a query for each customer.
///
/// # Errors
///
/// The query is not valid.
pub fn with_customers(mut projects: QueryBuilder) -> Result<QueryBuilder, Thrown> {
    projects.add_select(vec![Value::from("c")])?;
    Ok(projects)
}

/// The activities for this user, without the `ignored` one.
///
/// # Errors
///
/// The query is not valid.
pub fn activities(
    manager: &EntityManager,
    viewer: &Viewer,
    selected: &[i64],
    scope: ActivityScope<'_>,
    ignored: Option<i64>,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("a")])?
        .from(ACTIVITY, "a", None)?
        .add_order_by("a.project", Some("DESC".into()))?
        .add_order_by("a.name", Some("ASC".into()))?
        .set_parameter("visible", true, Some(BOOLEAN.into()));
    let is_global = || Value::from(expr.is_null("a.project"));
    // A selected activity can have a project, whose teams count too.
    let has_project = !matches!(scope, ActivityScope::Global) || !selected.is_empty();
    if has_project {
        builder
            .add_select(vec![Value::from("p")])?
            .add_select(vec![Value::from("c")])?
            .left_join("a.project", "p", None, None, None)?
            .left_join("p.customer", "c", None, None, None)?;
    }

    let mut main = expr.and_x(vec![expr.eq("a.visible", ":visible").into()])?;
    if !matches!(scope, ActivityScope::Global) {
        let is_visible = expr.and_x(vec![
            expr.eq("p.visible", ":is_visible").into(),
            expr.eq("c.visible", ":is_visible").into(),
        ])?;
        main.add(expr.or_x(vec![is_global(), is_visible.into()])?)?;
        builder.set_parameter("is_visible", true, Some(BOOLEAN.into()));
    }
    match scope {
        ActivityScope::All => {}
        ActivityScope::Global => {
            main.add(is_global())?;
        }
        ActivityScope::Projects {
            ids,
            includes_global,
        } => {
            let of_projects = expr.or_x(vec![expr.r#in("a.project", ":project")?.into()])?;
            if includes_global {
                of_projects.add(is_global())?;
            }
            main.add(of_projects)?;
            builder.set_parameter("project", list(ids), None);
        }
    }
    if let Some(ignored) = ignored {
        main = expr.and_x(vec![main.into(), expr.neq("a.id", ":ignored").into()])?;
        builder.set_parameter("ignored", ignored, None);
    }
    add_selected(&mut builder, main, "a", "activity", selected)?;
    let entities: &[&str] = if has_project {
        &["a", "p", "c"]
    } else {
        &["a"]
    };
    add_permissions(&mut builder, viewer, entities)?;
    Ok(builder)
}

/// `isGlobalActivities()`: a project can refuse the activities that have no
/// project. The question is only for one project.
pub(super) fn includes_global(manager: &EntityManager, projects: &[i64]) -> Result<bool, Thrown> {
    let &[project] = projects else {
        return Ok(true);
    };
    match run_now(manager.find(PROJECT, project.into()))? {
        Some(project) => Ok(read(&project, "globalActivities")?.is_truthy()),
        None => Ok(true),
    }
}

/// The activities for these projects, or without a project the global ones.
///
/// # Errors
///
/// The query is not valid, or the database does not answer.
pub fn activities_of(
    database: &RequestDatabase,
    viewer: &Viewer,
    selected: &[i64],
    projects: &[i64],
) -> Result<QueryBuilder, Thrown> {
    let manager = database.manager()?;
    let scope = if projects.is_empty() {
        ActivityScope::Global
    } else {
        ActivityScope::Projects {
            ids: projects,
            includes_global: includes_global(manager, projects)?,
        }
    };
    activities(manager, viewer, selected, scope, None)
}

/// The tags, which are the same for each user.
///
/// # Errors
///
/// The query is not valid.
pub fn tags(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("tag")])?
        .from(TAG, "tag", None)?
        .order_by("tag.name", Some("ASC".into()))?
        .and_where(vec![expr.eq("tag.visible", ":visible").into()])?
        .set_parameter("visible", true, Some(BOOLEAN.into()));
    Ok(builder)
}
