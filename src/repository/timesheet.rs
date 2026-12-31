//! `src/Repository/TimesheetRepository.php`: the query of a list.

use std::collections::{BTreeMap, BTreeSet};

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::Expr;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::query::{State, Team, TimesheetQuery, Viewer};
use super::search::{self, MetaFields, add_search_term};
use super::{find_by_ids as find_entities, list, objects};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, id_of, related};
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TIMESHEET, TIMESHEET_META};
use crate::pagination::Pagination;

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

    /// The condition for an entity with a prefix before its name.
    fn condition(self, expr: Expr, prefix: &str, teams: &[i64]) -> Result<Value, Thrown> {
        let property = format!("{prefix}{}", self.teams());
        let has_no_team = format!("SIZE({property}) = 0");
        if teams.is_empty() {
            return Ok(has_no_team.into());
        }
        let is_member = expr.is_member_of(&format!(":{prefix}teams"), &property);
        Ok(expr
            .or_x(vec![has_no_team.into(), is_member.into()])?
            .into())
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
        builder.and_where(vec![entity.condition(expr, "", teams)?])?;
        if !teams.is_empty() {
            builder.set_parameter("teams", list(teams), None);
        }
    }
    Ok(())
}

/// `addPermissionCriteriaForUser($qb, $user)`: all records of the viewer, and
/// of other users only those whose project, customer and activity the viewer
/// has access to.
///
/// # Errors
///
/// What the database reports.
pub fn add_permission_criteria_for_user(
    database: &RequestDatabase,
    builder: &mut QueryBuilder,
    viewer: &Viewer,
) -> Result<(), Thrown> {
    let restricted = team_restrictions(database)?;
    if viewer.sees_all_data || restricted.is_empty() {
        return Ok(());
    }
    let (expr, prefix, teams) = (builder.expr(), "permission_", viewer.team_ids());
    let conditions = restricted.iter();
    let conditions = conditions.map(|entity| entity.condition(expr, prefix, &teams));
    let has_access = expr.and_x(conditions.collect::<Result<_, _>>()?)?;
    let is_own = expr.eq("t.user", ":permission_user");
    let either = expr.or_x(vec![is_own.into(), has_access.into()])?;
    builder
        .and_where(vec![either.into()])?
        .set_parameter("permission_user", viewer.id, None);
    if !teams.is_empty() {
        builder.set_parameter("permission_teams", list(&teams), None);
    }
    let has = |entity| restricted.contains(&entity);
    if has(TeamEntity::Project) || has(TeamEntity::Customer) {
        builder.left_join("t.project", "permission_p", None, None, None)?;
    }
    if has(TeamEntity::Customer) {
        builder.left_join("permission_p.customer", "permission_c", None, None, None)?;
    }
    if has(TeamEntity::Activity) {
        builder.left_join("t.activity", "permission_a", None, None, None)?;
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
    if let Some(time) = &query.modified_after {
        builder
            .and_where(vec![expr.gte("t.modifiedAt", ":modified_at").into()])?
            .set_parameter("modified_at", DateTime::object(time.clone()), None);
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

    let order = query.base.order.keyword();
    let order_by = match query.base.order_by.as_str() {
        "project" => "p.name".to_owned(),
        "customer" => "c.name".to_owned(),
        "activity" => "a.name".to_owned(),
        column => format!("t.{column}"),
    };
    builder.add_order_by(order_by, Some(order.into()))?;
    // Records with the same value must have a fixed order, or a record can be
    // on two pages.
    builder.add_order_by("t.id", Some(order.into()))?;

    // For a user who sees all data, there is no other condition.
    let viewer = query.viewer.as_ref().filter(|viewer| !viewer.sees_all_data);
    let users = query.user.iter().chain(&query.users);
    let mut users: Vec<i64> = users.copied().collect();
    let mut teams: Vec<&Team> = query.teams.iter().collect();
    if let Some(viewer) = viewer.filter(|_| users.is_empty()) {
        users.push(viewer.id);
        if teams.is_empty() {
            teams.extend(viewer.teams.iter().filter(|team| team.is_led));
        }
    }
    users.extend(teams.iter().flat_map(|team| &team.members));
    let users = unique(users);
    if !users.is_empty() {
        builder.and_where(vec![expr.r#in("t.user", list(&users))?.into()])?;
    }

    add_filters(&mut builder, query)?;

    let restricted = if viewer.is_some() { restricted } else { &[] };
    let own_teams = viewer.into_iter().flat_map(|viewer| &viewer.teams);
    let teams = unique(teams.into_iter().chain(own_teams).map(|team| team.id));
    add_permission_criteria(&mut builder, &teams, restricted)?;
    if let Some(search) = &query.base.search_term {
        let configuration = search::Configuration {
            fields: &["t.description"],
            meta: Some(MetaFields {
                class: TIMESHEET_META,
                property: "meta",
                owner: "timesheet",
            }),
        };
        add_search_term(&mut builder, &configuration, search)?;
    }

    let has_order = |name| query.base.order_by == name;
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

/// `TimesheetResult`: the numbers of all records that match, and the records
/// of one page.
pub struct TimesheetResult {
    /// The number of all records, and the page.
    pub pagination: Pagination,
    /// The seconds of all records.
    pub duration: i64,
    pub records: Vec<Object>,
}

/// `getTimesheetResult($query)`. A page after the last one becomes the last
/// one.
///
/// # Errors
///
/// What the database reports.
pub fn find(database: &RequestDatabase, query: &TimesheetQuery) -> Result<TimesheetResult, Thrown> {
    let manager = database.manager()?;
    let restricted = team_restrictions(database)?;
    let mut statistic = query_builder(manager, query, &restricted)?;
    statistic.reset_dql_part("orderBy");
    statistic.select(vec![
        "COUNT(t.id) as counter".into(),
        "COALESCE(SUM(t.duration), 0) as duration".into(),
    ])?;
    let Value::Array(rows) = run_now(statistic.get_query()?.get_array_result())? else {
        return Err(Thrown::new("LogicException", "The query has no result.", 0));
    };
    let number = |name: &str| match rows.values().next() {
        Some(Value::Array(row)) => row.get(&Key::from(name)).map_or(0, to_int),
        _ => 0,
    };
    let (count, duration) = (number("counter"), number("duration"));

    let pagination = Pagination::new(count, query.base.page_size, query.base.page);
    let mut page = query_builder(manager, query, &restricted)?;
    page.set_first_result(Some(pagination.offset()))
        .set_max_results(Some(query.base.page_size))?;
    Ok(TimesheetResult {
        pagination,
        duration,
        records: records_of(manager, &page)?,
    })
}

/// `getTimesheetResult($query)->getResults()`: all records that match, not
/// only those of a page.
///
/// # Errors
///
/// What the database reports.
pub fn find_all(database: &RequestDatabase, query: &TimesheetQuery) -> Result<Vec<Object>, Thrown> {
    let manager = database.manager()?;
    let builder = query_builder(manager, query, &team_restrictions(database)?)?;
    records_of(manager, &builder)
}

/// `ExportableResultStatistic`: the records of one customer.
#[derive(Debug, Clone)]
pub struct CustomerStatistic {
    pub customer: Object,
    pub count: i64,
    /// The seconds.
    pub duration: i64,
    pub rate: f64,
}

/// `getPreview($query, $maxItems)` of
/// `src/Export/TimesheetExportRepository.php`: the numbers of all records that
/// match, and the first records.
///
/// # Errors
///
/// What the database reports.
pub fn preview(
    database: &RequestDatabase,
    query: &TimesheetQuery,
    limit: i64,
) -> Result<(Vec<CustomerStatistic>, Vec<Object>), Thrown> {
    let manager = database.manager()?;
    let restricted = team_restrictions(database)?;
    let mut builder = query_builder(manager, query, &restricted)?;
    builder.reset_dql_part("orderBy");
    builder.select(vec![
        "COUNT(t.id) as counter".into(),
        "IDENTITY(p.customer) as customer".into(),
        "COALESCE(SUM(t.duration), 0) as duration".into(),
        "COALESCE(SUM(t.rate), 0) as rate".into(),
    ])?;
    builder.group_by(&["p.customer"])?;
    if !builder.get_all_aliases()?.iter().any(|alias| alias == "p") {
        builder.left_join("t.project", "p", None, None, None)?;
    }
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let rows = match rows {
        Value::Array(rows) => rows,
        _ => PhpArray::new(),
    };
    let value = |row: &PhpArray, name: &str| row.get(&Key::from(name)).cloned();
    let number = |row: &PhpArray, name: &str| to_int(&value(row, name).unwrap_or_default());
    let rows: Vec<_> = rows.values().filter_map(Value::as_array).collect();
    let ids: Vec<_> = rows.iter().map(|row| number(row, "customer")).collect();
    let mut customers = BTreeMap::new();
    for customer in find_entities(manager, CUSTOMER, &ids, &[])? {
        customers.insert(id(&customer)?, customer);
    }
    let statistic = rows.iter().zip(&ids).filter_map(|(row, id)| {
        Some(CustomerStatistic {
            customer: customers.get(id)?.clone(),
            count: number(row, "counter"),
            duration: number(row, "duration"),
            rate: to_float(&value(row, "rate").unwrap_or_default()),
        })
    });

    let mut first = query_builder(manager, query, &restricted)?;
    first.set_max_results(Some(limit))?;
    Ok((statistic.collect(), records_of(manager, &first)?))
}

/// `setExported($timesheets)`: marks records as exported.
///
/// # Errors
///
/// What the database reports.
pub fn set_exported(database: &RequestDatabase, ids: &[i64]) -> Result<(), Thrown> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut builder = database.manager()?.create_query_builder();
    let is_wanted = builder.expr().r#in("t.id", list(ids))?;
    builder
        .update(Some(TIMESHEET), Some("t"))?
        .set("t.exported", ":exported")?
        .and_where(vec![is_wanted.into()])?
        .set_parameter("exported", true, None);
    run_now(builder.get_query()?.execute(None, None)).map(drop)
}

/// The records of a query, with what the lists show of them.
fn records_of(manager: &EntityManager, builder: &QueryBuilder) -> Result<Vec<Object>, Thrown> {
    let records = objects(builder)?;
    load_related(manager, &records)?;
    Ok(records)
}

/// The ids of the entities that a property names, each one time.
fn related_ids(entities: &[Object], property: &str) -> Result<Vec<i64>, Thrown> {
    let mut ids = BTreeSet::new();
    for entity in entities {
        let related = related(entity, property)?;
        ids.extend(related.as_ref().map(id_of).transpose()?.flatten());
    }
    Ok(ids.into_iter().collect())
}

/// `TimesheetLoader`: loads the tags, the activities, the projects and their
/// customers with one query each. Without it, each record would need a query
/// for its tags.
fn load_related(manager: &EntityManager, records: &[Object]) -> Result<(), Thrown> {
    let ids: Vec<_> = records.iter().map(id_of).collect::<Result<_, _>>()?;
    for (class, selection, joined, ids) in [
        (
            TIMESHEET,
            "PARTIAL e.{id}",
            Some("e.tags"),
            ids.into_iter().flatten().collect(),
        ),
        (
            PROJECT,
            "e",
            Some("e.customer"),
            related_ids(records, "project")?,
        ),
        (ACTIVITY, "e", None, related_ids(records, "activity")?),
    ] {
        if ids.is_empty() {
            continue;
        }
        let mut builder = manager.create_query_builder();
        let is_wanted = builder.expr().r#in("e.id", list(&ids))?;
        builder
            .select(vec![Value::from(selection)])?
            .from(class, "e", None)?
            .and_where(vec![is_wanted.into()])?;
        if let Some(property) = joined {
            builder
                .add_select(vec![Value::from("joined")])?
                .left_join(property, "joined", None, None, None)?;
        }
        objects(&builder)?;
    }
    Ok(())
}

/// `getRecentActivityIds($user, $startFrom, $limit, $viewer)`: the newest record for
/// each project and activity that a user worked on since `begin`, the newest
/// one first. The viewer must have access to it.
///
/// # Errors
///
/// What the database reports.
pub fn recent_activity_ids(
    database: &RequestDatabase,
    user_id: i64,
    begin: Option<&DateTimeImmutable>,
    limit: i64,
    viewer: &Viewer,
) -> Result<Vec<i64>, Thrown> {
    let builder = recent_activities_builder(
        database.manager()?,
        user_id,
        begin,
        limit,
        viewer,
        &team_restrictions(database)?,
    )?;
    let Value::Array(rows) = run_now(builder.get_query()?.get_scalar_result())? else {
        return Ok(Vec::new());
    };
    let ids = rows.values().filter_map(|row| match row {
        Value::Array(row) => row.get(&Key::from("maxid")).map(to_int),
        _ => None,
    });
    Ok(ids.collect())
}

/// The query of [`recent_activity_ids`].
///
/// # Errors
///
/// The query is not valid.
pub fn recent_activities_builder(
    manager: &EntityManager,
    user_id: i64,
    begin: Option<&DateTimeImmutable>,
    limit: i64,
    viewer: &Viewer,
    restricted: &[TeamEntity],
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec!["MAX(t.id) AS maxid".into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec![expr.eq("t.user", ":user").into()])?
        .group_by(&["t.project", "t.activity"])?
        .order_by("maxid", Some("DESC".into()))?
        .set_max_results(Some(limit))?
        .set_parameter("user", user_id, None);
    if let Some(begin) = begin {
        builder
            .and_where(vec![expr.gte("t.begin", ":begin").into()])?
            .set_parameter("begin", DateTime::object(begin.clone()), None);
    }
    let restricted = if viewer.sees_all_data {
        &[]
    } else {
        restricted
    };
    add_permission_criteria(&mut builder, &viewer.team_ids(), restricted)?;
    let has = |entity| restricted.contains(&entity);
    if has(TeamEntity::Project) || has(TeamEntity::Customer) {
        builder.join("t.project", "p", None, None, None)?;
    }
    if has(TeamEntity::Customer) {
        builder.join("p.customer", "c", None, None, None)?;
    }
    if has(TeamEntity::Activity) {
        builder.join("t.activity", "a", None, None, None)?;
    }
    Ok(builder)
}

/// `findTimesheetsById($viewer, $ids)`: the records that the viewer has access
/// to, those that run last, then by their end.
///
/// # Errors
///
/// What the database reports.
pub fn find_by_ids(
    database: &RequestDatabase,
    viewer: &Viewer,
    ids: &[i64],
) -> Result<Vec<Object>, Thrown> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let manager = database.manager()?;
    let restricted = team_restrictions(database)?;
    let mut builder = manager.create_query_builder();
    let is_wanted = builder.expr().r#in("t.id", list(ids))?;
    builder
        .select(vec![Value::from("t")])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec![is_wanted.into()])?
        .order_by("t.end", Some("DESC".into()))?
        .join("t.project", "p", None, None, None)?
        .join("p.customer", "c", None, None, None)?;
    if restricted.contains(&TeamEntity::Activity) {
        builder.left_join("t.activity", "a", None, None, None)?;
    }
    let restricted = if viewer.sees_all_data {
        &[]
    } else {
        &*restricted
    };
    add_permission_criteria(&mut builder, &viewer.team_ids(), restricted)?;
    records_of(manager, &builder)
}

/// `getActiveEntries($user)`: the records that run, of one user or of all, the
/// newest one first.
///
/// # Errors
///
/// What the database reports.
pub fn active_entries(
    manager: &EntityManager,
    user_id: Option<i64>,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_running = builder.expr().is_null("t.end");
    builder
        .select(vec![Value::from("t")])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec![is_running.into()])?
        .order_by("t.begin", Some("DESC".into()))?;
    if let Some(user_id) = user_id {
        builder
            .and_where(vec![Value::from("t.user = :user")])?
            .set_parameter("user", user_id, None);
    }
    objects(&builder)
}
