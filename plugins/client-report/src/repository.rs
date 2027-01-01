//! `Repository/SharedReportRepository.php`, and the lists of the work report.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::repository::{find_by_ids, objects};
use php2rs_compatibility_tools::value::{Object, Thrown};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::REPORT;

fn all(database: &RequestDatabase, class: &str) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder.select(vec!["s".into()])?.from(class, "s", None)?;
    Ok(builder)
}

/// `findByToken($token)`.
pub(crate) fn find_by_token(
    database: &RequestDatabase,
    token: &str,
) -> Result<Option<Object>, Thrown> {
    let mut builder = all(database, REPORT)?;
    builder
        .and_where(vec!["s.token = :token".into()])?
        .set_parameter("token", token, None);
    Ok(objects(&builder)?.into_iter().next())
}

/// `findAllForList()`.
pub(crate) fn find_all(database: &RequestDatabase) -> Result<Vec<Object>, Thrown> {
    let mut builder = all(database, REPORT)?;
    builder.order_by("s.createdAt", Some("DESC".into()))?;
    objects(&builder)
}

/// `find($id)`.
pub(crate) fn find(
    database: &RequestDatabase,
    class: &str,
    id: i64,
) -> Result<Option<Object>, Thrown> {
    let found = find_by_ids(database.manager()?, class, &[id], &[])?;
    Ok(found.into_iter().next())
}

/// The order of a list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    Id,
    Name,
}

/// `findBy(['visible' => true], $order)`.
pub(crate) fn find_visible(
    database: &RequestDatabase,
    class: &str,
    order: Order,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = all(database, class)?;
    builder
        .and_where(vec!["s.visible = :visible".into()])?
        .set_parameter("visible", true, None);
    if order == Order::Name {
        builder.order_by("s.name", Some("ASC".into()))?;
    }
    objects(&builder)
}

/// `findBy([], ['name' => 'ASC'])`.
pub(crate) fn find_named(database: &RequestDatabase, class: &str) -> Result<Vec<Object>, Thrown> {
    let mut builder = all(database, class)?;
    builder.order_by("s.name", Some("ASC".into()))?;
    objects(&builder)
}

/// `findAll()`.
pub(crate) fn find_each(database: &RequestDatabase, class: &str) -> Result<Vec<Object>, Thrown> {
    objects(&all(database, class)?)
}

/// `save($report)`.
pub(crate) fn save(database: &RequestDatabase, report: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    manager.persist(report)?;
    run_now(manager.flush())
}

/// `remove($report)`.
pub(crate) fn remove(database: &RequestDatabase, report: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    run_now(manager.remove(report))?;
    run_now(manager.flush())
}
