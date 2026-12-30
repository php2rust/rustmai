//! `src/Repository/TimesheetRepository.php`: the query of a list.

use php2rs_compatibility_tools::value::datetime::DateTime;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::query::{State, TimesheetQuery};
use super::search::{self, add_search_term};
use crate::doctrine::RequestDatabase;
use crate::doctrine::mapping::{TIMESHEET, TIMESHEET_META};

/// An entity that can be given to teams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamEntity {
    Project,
    Customer,
    Activity,
}

impl TeamEntity {
    /// The teams of the entity in a query.
    const fn teams(self) -> &'static str {
        match self {
            Self::Project => "p.teams",
            Self::Customer => "c.teams",
            Self::Activity => "a.teams",
        }
    }
}

/// `hasTeamRestrictions($entity)`: the entities that are given to teams. A
/// list needs no condition for the others.
///
/// # Errors
///
/// What the database reports.
pub fn team_restrictions(database: &RequestDatabase) -> Result<Vec<TeamEntity>, Thrown> {
    let sql = "SELECT EXISTS(SELECT 1 FROM kimai2_projects_teams) AS projects, \
               EXISTS(SELECT 1 FROM kimai2_customers_teams) AS customers, \
               EXISTS(SELECT 1 FROM kimai2_activities_teams) AS activities";
    let rows = database.rows(sql, &PhpArray::default())?;
    let has_teams = |name| {
        let value = rows.first().and_then(|row| row.get(&Key::from(name)));
        value.is_some_and(Value::is_truthy)
    };
    let entities = [
        ("projects", TeamEntity::Project),
        ("customers", TeamEntity::Customer),
        ("activities", TeamEntity::Activity),
    ];
    let restricted = entities.into_iter().filter(|entry| has_teams(entry.0));
    Ok(restricted.map(|(_, entity)| entity).collect())
}

/// The ids, each one time.
fn unique(ids: impl IntoIterator<Item = i64>) -> Vec<i64> {
    let mut unique = Vec::new();
    for id in ids {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    unique
}

/// The ids as an array of PHP.
fn list(ids: &[i64]) -> Value {
    Value::Array(PhpArray::list(ids.iter().copied().map(Value::Int)))
}

/// `addPermissionCriteria($qb, $user, $teams)`: only the records whose
/// project, customer and activity have no team, or one of these teams.
fn add_permission_criteria(
    builder: &mut QueryBuilder,
    teams: &[i64],
    restricted: &[TeamEntity],
) -> Result<(), Thrown> {
    let expr = builder.expr();
    // Kimai has another order in the two cases.
    let entities = if teams.is_empty() {
        [
            TeamEntity::Customer,
            TeamEntity::Project,
            TeamEntity::Activity,
        ]
    } else {
        [
            TeamEntity::Project,
            TeamEntity::Customer,
            TeamEntity::Activity,
        ]
    };
    for entity in entities {
        if !restricted.contains(&entity) {
            continue;
        }
        let has_no_team = format!("SIZE({}) = 0", entity.teams());
        if teams.is_empty() {
            builder.and_where(vec![has_no_team.into()])?;
        } else {
            let is_member = expr.is_member_of(":teams", entity.teams());
            let either = expr.or_x(vec![has_no_team.into(), is_member.into()])?;
            builder.and_where(vec![either.into()])?;
            builder.set_parameter("teams", list(teams), None);
        }
    }
    Ok(())
}

/// The conditions for what the user selected in the search form.
fn add_filters(builder: &mut QueryBuilder, query: &TimesheetQuery) -> Result<(), Thrown> {
    let expr = builder.expr();
    if let Some(begin) = &query.begin {
        builder
            .and_where(vec![expr.gte("t.begin", ":begin").into()])?
            .set_parameter("begin", DateTime::object(begin.clone()), None);
    }
    match query.state {
        Some(State::Running) => builder.and_where(vec![expr.is_null("t.end").into()])?,
        Some(State::Stopped) => builder.and_where(vec![expr.is_not_null("t.end").into()])?,
        None => builder,
    };
    if let Some(end) = &query.end {
        builder
            .and_where(vec![expr.lte("t.begin", ":end").into()])?
            .set_parameter("end", DateTime::object(end.clone()), None);
    }
    for (name, value) in [
        ("exported", query.is_exported),
        ("billable", query.is_billable),
    ] {
        if let Some(value) = value {
            let condition = format!("t.{name} = :{name}");
            builder.and_where(vec![condition.into()])?.set_parameter(
                name,
                value,
                Some("boolean".into()),
            );
        }
    }
    for (name, field, ids) in [
        ("activity", "t.activity", &query.activities),
        ("project", "t.project", &query.projects),
        ("customer", "p.customer", &query.customers),
    ] {
        if !ids.is_empty() {
            builder
                .and_where(vec![expr.r#in(field, format!(":{name}"))?.into()])?
                .set_parameter(name, list(ids), None);
        }
    }
    if !query.tags.is_empty() {
        builder
            .and_where(vec![expr.is_member_of(":tags", "t.tags").into()])?
            .set_parameter("tags", list(&query.tags), None);
    }
    Ok(())
}

/// `getQueryBuilderForQuery($query)`.
///
/// # Errors
///
/// The query is not valid.
pub fn query_builder(
    manager: &EntityManager,
    query: &TimesheetQuery,
    restricted: &[TeamEntity],
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("t")])?
        .from(TIMESHEET, "t", None)?;

    let order = query.order.keyword();
    let order_by = match query.order_by.as_str() {
        "project" => "p.name".to_owned(),
        "customer" => "c.name".to_owned(),
        "activity" => "a.name".to_owned(),
        column => format!("t.{column}"),
    };
    builder.add_order_by(order_by, Some(order.into()))?;
    // Records with the same value must have a fixed order, or a record can be
    // on two pages.
    builder.add_order_by("t.id", Some(order.into()))?;

    let viewer = &query.viewer;
    let mut users: Vec<i64> = query.user.into_iter().collect();
    let mut teams = Vec::new();
    if users.is_empty() && !viewer.sees_all_data {
        users.push(viewer.id);
        for team in viewer.teams.iter().filter(|team| team.is_led) {
            teams.push(team.id);
            users.extend(&team.members);
        }
    }
    let users = unique(users);
    if !users.is_empty() {
        builder.and_where(vec![expr.r#in("t.user", list(&users))?.into()])?;
    }

    add_filters(&mut builder, query)?;

    let restricted = if viewer.sees_all_data {
        &[]
    } else {
        restricted
    };
    let own_teams = viewer.teams.iter().map(|team| team.id);
    let teams = unique(teams.into_iter().chain(own_teams));
    add_permission_criteria(&mut builder, &teams, restricted)?;
    if let Some(search) = &query.search_term {
        let configuration = search::Configuration {
            field: "t.description",
            meta_class: TIMESHEET_META,
            meta_owner: "timesheet",
        };
        add_search_term(&mut builder, &configuration, search)?;
    }

    let has_order = |name| query.order_by == name;
    let needs_customer = has_order("customer")
        || !query.customers.is_empty()
        || restricted.contains(&TeamEntity::Customer);
    if needs_customer || has_order("project") || restricted.contains(&TeamEntity::Project) {
        builder.left_join("t.project", "p", None, None, None)?;
    }
    if needs_customer {
        builder.left_join("p.customer", "c", None, None, None)?;
    }
    if has_order("activity") || restricted.contains(&TeamEntity::Activity) {
        builder.left_join("t.activity", "a", None, None, None)?;
    }
    Ok(builder)
}
