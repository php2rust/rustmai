//! `src/Repository/UserRepository.php`.

use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::choices::BOOLEAN;
use super::query::{UserQuery, Viewer};
use super::search::{Configuration, MetaFields, add_search_term};
use super::{details, list, load, objects, team};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::id;
use crate::doctrine::mapping::{TIMESHEET, USER, USER_PREFERENCE};
use crate::pagination::Page;
use crate::team::users;
use crate::user::ROLE_USER;

/// Where the search of the list looks.
const SEARCH: Configuration = Configuration {
    fields: &[
        "u.alias",
        "u.title",
        "u.accountNumber",
        "u.email",
        "u.username",
    ],
    meta: Some(MetaFields {
        class: USER_PREFERENCE,
        property: "preferences",
        owner: "user",
    }),
};

/// `addPermissionCriteria($qb, $user)`: all users, or the members of the
/// teams that the user leads and the user.
fn add_permissions(builder: &mut QueryBuilder, viewer: &Viewer) -> Result<(), Thrown> {
    if viewer.sees_all_data {
        return Ok(());
    }
    let expr = builder.expr();
    let either = expr.or_x(Vec::new())?;
    let led: Vec<_> = viewer.teams.iter().filter(|team| team.is_led).collect();
    if !led.is_empty() {
        let mut members: Vec<i64> = Vec::new();
        for id in led.iter().flat_map(|team| &team.members) {
            if !members.contains(id) {
                members.push(*id);
            }
        }
        builder.set_parameter("teamMember", list(&members), None);
        either.add(expr.r#in("u.id", ":teamMember")?)?;
    }
    either.add(expr.eq("u.id", ":self"))?;
    builder
        .set_parameter("self", viewer.id, None)
        .and_where(vec![either.into()])?;
    Ok(())
}

/// `getUsersForQuery($query)` of a report: all users that are no system
/// accounts and that this user can see, or those of them with an id of
/// `members`.
///
/// # Errors
///
/// What the database reports.
pub fn find_for_report(
    manager: &EntityManager,
    viewer: &Viewer,
    members: Option<&[i64]>,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?
        .add_order_by("u.username", Some("ASC".into()))?;
    add_permissions(&mut builder, viewer)?;
    if let Some(members) = members {
        builder
            .and_where(vec![expr.r#in("u.id", ":searchTeams")?.into()])?
            .set_parameter("searchTeams", list(members), None);
    }
    builder
        .and_where(vec![expr.eq("u.systemAccount", ":system").into()])?
        .set_parameter("system", false, Some(BOOLEAN.into()));
    objects(&builder)
}

/// Loads the preferences and the teams of the users (`UserLoader`).
fn load_details(manager: &EntityManager, users: &[Object]) -> Result<(), Thrown> {
    load(
        manager,
        USER,
        users,
        &[("entity.preferences", "preferences")],
    )?;
    let joins = [
        ("entity.memberships", "memberships"),
        ("memberships.team", "team"),
    ];
    load(manager, USER, users, &joins)
}

/// The users, by their names.
fn by_name(manager: &EntityManager) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?
        .add_order_by("u.username", Some("ASC".into()))?;
    Ok(builder)
}

/// Selects the users that have this role.
fn add_role(builder: &mut QueryBuilder, role: &str) -> Result<(), Thrown> {
    // The roles are a JSON list. With the quotes, a part of a name is not
    // found.
    builder.set_parameter("role", format!("%\"{role}\"%"), None);
    // The role that all users have is not stored.
    let condition = if role == ROLE_USER {
        builder.set_parameter("role1", "[]", None);
        "u.roles LIKE :role OR u.roles LIKE :role1"
    } else {
        "u.roles LIKE :role"
    };
    builder.and_where(vec![condition.into()]).map(drop)
}

/// Selects the users that are enabled, or those that are not.
fn add_enabled(builder: &mut QueryBuilder, is_enabled: bool) -> Result<(), Thrown> {
    let condition = builder.expr().eq("u.enabled", ":enabled");
    builder.and_where(vec![condition.into()])?.set_parameter(
        "enabled",
        is_enabled,
        Some(BOOLEAN.into()),
    );
    Ok(())
}

/// `getUsersForQuery(new UserQuery())` without a current user: all enabled
/// users.
///
/// # Errors
///
/// What the database reports.
pub fn find_enabled(manager: &EntityManager) -> Result<Vec<Object>, Thrown> {
    let mut builder = by_name(manager)?;
    add_enabled(&mut builder, true)?;
    let users = objects(&builder)?;
    load_details(manager, &users)?;
    Ok(users)
}

/// `findUsersWithRole($role)`.
///
/// # Errors
///
/// What the database reports.
pub fn find_with_role(manager: &EntityManager, role: &str) -> Result<Vec<Object>, Thrown> {
    let mut builder = by_name(manager)?;
    add_role(&mut builder, role)?;
    objects(&builder)
}

/// `getQueryBuilderForQuery($query)`.
///
/// # Errors
///
/// The query is not valid, or the database does not answer.
fn query_builder(manager: &EntityManager, query: &UserQuery) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let column = format!("u.{}", query.base.order_by);
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?
        .add_order_by(column, Some(query.base.order.keyword().into()))?;
    add_permissions(&mut builder, &query.viewer)?;
    if !query.teams.is_empty() {
        let mut members = Vec::new();
        for team in team::with_ids(manager, &query.teams)? {
            for user in users(&team)? {
                members.push(id(&user)?);
            }
        }
        let is_member = builder.expr().r#in("u.id", ":searchTeams")?;
        builder.and_where(vec![is_member.into()])?.set_parameter(
            "searchTeams",
            list(&members),
            None,
        );
    }
    if let Some(is_enabled) = query.visibility.condition() {
        add_enabled(&mut builder, is_enabled)?;
    }
    if let Some(role) = &query.role {
        add_role(&mut builder, role)?;
    }
    if let Some(is_system_account) = query.is_system_account {
        let condition = builder.expr().eq("u.systemAccount", ":system");
        builder.and_where(vec![condition.into()])?.set_parameter(
            "system",
            is_system_account,
            Some(BOOLEAN.into()),
        );
    }
    if let Some(search) = &query.base.search_term {
        add_search_term(&mut builder, &SEARCH, search)?;
    }
    Ok(builder)
}

/// `getUsersForQuery($query)`.
///
/// # Errors
///
/// What the database reports.
pub fn find_all(manager: &EntityManager, query: &UserQuery) -> Result<Vec<Object>, Thrown> {
    let users = objects(&query_builder(manager, query)?)?;
    load_details(manager, &users)?;
    Ok(users)
}

/// `loadUserByIdentifier($identifier)`: the user with this name or address.
/// `findOneBy(['username' => $name])` calls it too.
///
/// # Errors
///
/// What the database reports.
pub fn find_by_identifier(
    manager: &EntityManager,
    identifier: &str,
) -> Result<Option<Object>, Thrown> {
    let mut query = manager
        .get_repository(USER)?
        .create_query_builder("u", None)?;
    query
        .r#where(vec![Value::from("u.username = :username")])?
        .or_where(vec![Value::from("u.email = :username")])?
        .set_parameter("username", Value::from(identifier), None);
    match run_now(query.get_query()?.get_one_or_null_result(None))? {
        Value::Object(user) => Ok(Some(user)),
        _ => Ok(None),
    }
}

/// `getPagerfantaForQuery($query)`. A page after the last one becomes the
/// last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &UserQuery) -> Result<Page, Thrown> {
    let base = &query.base;
    let build = || query_builder(manager, query);
    details::page("u.id", build, base.page_size, base.page, |builder| {
        let users = objects(&builder)?;
        load_details(manager, &users)?;
        Ok(users)
    })
}

/// `countUser(true)`: the number of enabled users.
///
/// # Errors
///
/// What the database reports.
pub fn count_enabled(manager: &EntityManager) -> Result<i64, Thrown> {
    let enabled = php_array!["enabled" => true];
    run_now(manager.get_repository(USER)?.count(&enabled))
}

/// `countUsersForQuery(new UserQuery())`: how many enabled users this user can
/// see.
///
/// # Errors
///
/// What the database reports.
pub fn count_visible(manager: &EntityManager, viewer: &Viewer) -> Result<i64, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_enabled = builder.expr().eq("u.enabled", ":enabled");
    builder
        .select(vec![Value::from("u")])?
        .from(USER, "u", None)?;
    add_permissions(&mut builder, viewer)?;
    builder.and_where(vec![is_enabled.into()])?.set_parameter(
        "enabled",
        true,
        Some(BOOLEAN.into()),
    );
    details::count_distinct("u.id", builder)
}

/// `deleteUser($delete, $replace)`: the records and the invoices of the user
/// belong to the replacement, if there is one.
///
/// # Errors
///
/// What the database reports.
pub fn delete(
    database: &RequestDatabase,
    user: &Object,
    replacement: Option<&Object>,
) -> Result<(), Thrown> {
    let manager = database.manager()?;
    details::delete(manager, user, || {
        let Some(replacement) = replacement else {
            return Ok(());
        };
        details::move_to(manager, TIMESHEET, "user", user, replacement)?;
        // The invoices have no entity yet.
        let sql = "UPDATE kimai2_invoices SET user_id = ? WHERE user_id = ?";
        let ids = php_array![id(replacement)?, id(user)?];
        database.execute(sql, &ids).map(drop)
    })
}
