//! `Repository/PersonalTaskRepository.php`.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::repository::objects;
use kimai_rs::repository::statistic::Row;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::task::{STATUSES, TASK};

/// The tasks that are not done are first.
const ORDER: &str = "CASE t.status WHEN 'in_progress' THEN 1 WHEN 'todo' THEN 2 \
                     WHEN 'backlog' THEN 3 ELSE 4 END";

/// A query for the tasks of a user.
fn tasks(database: &RequestDatabase, user: i64, value: &str) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec![value.into()])?
        .from(TASK, "t", None)?
        .and_where(vec!["t.user = :user".into()])?
        .set_parameter("user", user, None);
    Ok(builder)
}

/// `findForUser($user, $status, $projectId)`.
pub(crate) fn find_all(
    database: &RequestDatabase,
    user: i64,
    status: &str,
    project: i64,
) -> Result<PhpArray, Thrown> {
    let mut builder = tasks(database, user, "t")?;
    builder
        .left_join("t.project", "p", None, None, None)?
        .add_select(vec!["p".into()])?
        .left_join("t.activity", "a", None, None, None)?
        .add_select(vec!["a".into()])?
        .add_order_by(ORDER, Some("ASC".into()))?
        .add_order_by("t.dueDate", Some("ASC".into()))?
        .add_order_by("t.createdAt", Some("DESC".into()))?;
    if STATUSES.iter().any(|(key, _)| *key == status) {
        builder
            .and_where(vec!["t.status = :status".into()])?
            .set_parameter("status", status, None);
    }
    if project > 0 {
        builder
            .and_where(vec!["p.id = :projectId".into()])?
            .set_parameter("projectId", project, None);
    }
    let tasks = objects(&builder)?.into_iter().map(Value::Object);
    Ok(PhpArray::list(tasks))
}

/// `countByStatusForUser($user)`.
pub(crate) fn counts(database: &RequestDatabase, user: i64) -> Result<PhpArray, Thrown> {
    let mut builder = tasks(database, user, "t.status AS status, COUNT(t.id) AS total")?;
    builder.group_by(&["t.status"])?;
    let none = STATUSES.iter().map(|(key, _)| (Key::from(*key), 0.into()));
    let mut counts: PhpArray = none.collect();
    for row in Row::all(&builder)? {
        counts.insert(row.text("status").as_str(), row.number("total").into());
    }
    Ok(counts)
}

/// `findOneForUser($id, $user)`.
pub(crate) fn find(
    database: &RequestDatabase,
    id: i64,
    user: i64,
) -> Result<Option<Object>, Thrown> {
    let mut builder = tasks(database, user, "t")?;
    builder
        .and_where(vec!["t.id = :id".into()])?
        .set_parameter("id", id, None);
    Ok(objects(&builder)?.into_iter().next())
}

/// The visible projects by name.
pub(crate) fn projects(database: &RequestDatabase) -> Result<PhpArray, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["p".into()])?
        .from(PROJECT, "p", None)?
        .and_where(vec!["p.visible = true".into()])?
        .order_by("p.name", Some("ASC".into()))?;
    let projects = objects(&builder)?.into_iter().map(Value::Object);
    Ok(PhpArray::list(projects))
}

/// `save($task)`.
pub(crate) fn save(database: &RequestDatabase, task: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    manager.persist(task)?;
    run_now(manager.flush())
}

/// `remove($task)`.
pub(crate) fn remove(database: &RequestDatabase, task: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    run_now(manager.remove(task))?;
    run_now(manager.flush())
}
