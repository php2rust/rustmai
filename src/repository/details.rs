//! What `src/Repository/CustomerRepository.php`, `ProjectRepository.php`,
//! `ActivityRepository.php` and the repositories of their rates have in
//! common.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::{load_members, objects};
use crate::doctrine::entity::id;
use crate::doctrine::mapping::TEAM;
use crate::pagination::{Page, Pagination};

/// `count...ForQuery($query)`: how many entities a query finds.
///
/// # Errors
///
/// What the database reports.
pub fn count_distinct(id: &str, mut builder: QueryBuilder) -> Result<i64, Thrown> {
    builder.reset_dql_part("orderBy");
    let count = builder.expr().count_distinct(&[id.into()])?;
    builder.select(vec![count.into()])?;
    let count = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(to_int(&count))
}

/// `getPagerfantaForQuery($query)`: one page of the entities that a query
/// finds. A page after the last one becomes the last one.
///
/// # Errors
///
/// What the database reports.
pub fn page(
    id: &str,
    build: impl Fn() -> Result<QueryBuilder, Thrown>,
    size: i64,
    page: i64,
    load: impl FnOnce(QueryBuilder) -> Result<Vec<Object>, Thrown>,
) -> Result<Page, Thrown> {
    let pagination = Pagination::new(count_distinct(id, build()?)?, size, page);
    let mut builder = build()?;
    builder
        .set_first_result(Some(pagination.offset()))
        .set_max_results(Some(size))?;
    Ok(Page {
        pagination,
        records: load(builder)?,
    })
}

/// How many entities of a class there are.
pub(super) fn count(manager: &EntityManager, class: &str) -> Result<i64, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("COUNT(entity.id)")])?
        .from(class, "entity", None)?;
    let count = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(to_int(&count))
}

/// The ids of the entities that have a number.
pub(super) fn ids_with_number(
    manager: &EntityManager,
    class: &str,
    number: &str,
) -> Result<Vec<i64>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_same = builder.expr().eq("entity.number", ":number");
    builder
        .select(vec![Value::from("entity.id")])?
        .from(class, "entity", None)?
        .and_where(vec![is_same.into()])?
        .set_parameter("number", number, None);
    let ids = run_now(builder.get_query()?.get_single_column_result())?;
    Ok(match ids {
        Value::Array(ids) => ids.values().map(to_int).collect(),
        _ => Vec::new(),
    })
}

/// Deletes an entity after `prepare`, in one transaction.
pub(super) fn delete(
    manager: &EntityManager,
    entity: &Object,
    prepare: impl FnOnce() -> Result<(), Thrown>,
) -> Result<(), Thrown> {
    in_transaction(manager, || {
        prepare()?;
        run_now(manager.remove(entity))
    })
}

/// Makes changes and writes them in one transaction.
pub(super) fn in_transaction(
    manager: &EntityManager,
    change: impl FnOnce() -> Result<(), Thrown>,
) -> Result<(), Thrown> {
    run_now(manager.begin_transaction())?;
    let result = change()
        .and_then(|()| run_now(manager.flush()))
        .and_then(|()| run_now(manager.commit()));
    if result.is_err() {
        run_now(manager.rollback())?;
    }
    result
}

/// Gives the entities of a class another owner. `property` names the owner.
pub(super) fn move_to(
    manager: &EntityManager,
    class: &str,
    property: &str,
    owner: &Object,
    replacement: &Object,
) -> Result<(), Thrown> {
    let mut builder = manager.create_query_builder();
    let owner_of = format!("entity.{property}");
    builder
        .update(Some(class), Some("entity"))?
        .set(&owner_of, Value::from(":replace"))?
        .and_where(vec![format!("{owner_of} = :delete").into()])?
        .set_parameter("delete", id(owner)?, None)
        .set_parameter("replace", id(replacement)?, None);
    run_now(builder.get_query()?.execute(None, None)).map(drop)
}

/// The comments on an entity, which is in the property `property`: the pinned
/// comments come first.
pub(super) fn comments(
    manager: &EntityManager,
    class: &str,
    property: &str,
    owner: &Object,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_owner = builder.expr().eq(format!("comments.{property}"), ":owner");
    builder
        .select(vec!["comments".into()])?
        .from(class, "comments", None)?
        .and_where(vec![is_owner.into()])?
        .add_order_by("comments.pinned", Some("DESC".into()))?
        .add_order_by("comments.createdAt", Some("DESC".into()))?
        .set_parameter("owner", id(owner)?, None);
    objects(&builder)
}

/// The rates for an entity, which is in the property `property`.
pub(super) fn rates(
    manager: &EntityManager,
    class: &str,
    property: &str,
    owner: &Object,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let owner_of = format!("r.{property}");
    let is_owner = builder.expr().eq(owner_of.as_str(), ":owner");
    builder
        .select(vec!["r, u, o".into()])?
        .from(class, "r", None)?
        .left_join("r.user", "u", None, None, None)?
        .left_join(&owner_of, "o", None, None, None)?
        .and_where(vec![is_owner.into()])?
        .add_order_by("u.alias", None)?
        .set_parameter("owner", id(owner)?, None);
    objects(&builder)
}

/// The teams of an entity, with their members. `property` is the collection
/// of a team that has the entity.
pub(super) fn teams(
    manager: &EntityManager,
    property: &str,
    owner: &Object,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_for_owner = builder.expr().r#in("owners.id", ":owner")?;
    builder
        .select(vec!["t".into()])?
        .from(TEAM, "t", None)?
        .left_join(&format!("t.{property}"), "owners", None, None, None)?
        .and_where(vec![is_for_owner.into()])?
        .order_by("t.name", Some("ASC".into()))?
        .set_parameter("owner", id(owner)?, None);
    let teams = objects(&builder)?;
    load_members(manager, &teams)?;
    Ok(teams)
}
