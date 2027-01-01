//! `Repository/ExpenseRepository.php` and
//! `Repository/ExpenseCategoryRepository.php`.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::repository::statistic::Row;
use kimai_rs::repository::{find_by_ids, objects};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::{CATEGORY, EXPENSE};

/// The expenses with everything that a page shows of them.
pub(crate) fn expenses(database: &RequestDatabase) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["expense".into()])?
        .from(EXPENSE, "expense", None)?;
    for name in ["category", "customer", "project", "activity"] {
        builder
            .left_join(&format!("expense.{name}"), name, None, None, None)?
            .add_select(vec![name.into()])?;
    }
    builder
        .left_join("expense.user", "owner", None, None, None)?
        .add_select(vec!["owner".into()])?;
    Ok(builder)
}

/// `findVisibleForUser($user, $canSeeOtherUsers)`: the expenses of a user, or
/// those of all users.
pub(crate) fn find_visible(
    database: &RequestDatabase,
    user: Option<i64>,
) -> Result<PhpArray, Thrown> {
    let mut builder = expenses(database)?;
    builder
        .order_by("expense.date", Some("DESC".into()))?
        .add_order_by("expense.id", Some("DESC".into()))?;
    if let Some(user) = user {
        builder
            .and_where(vec!["expense.user = :user".into()])?
            .set_parameter("user", user, None);
    }
    let expenses = objects(&builder)?.into_iter().map(Value::Object);
    Ok(PhpArray::list(expenses))
}

/// All categories by name.
pub(crate) fn categories(database: &RequestDatabase) -> Result<PhpArray, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["category".into()])?
        .from(CATEGORY, "category", None)?
        .order_by("category.name", Some("ASC".into()))?;
    let categories = objects(&builder)?.into_iter().map(Value::Object);
    Ok(PhpArray::list(categories))
}

/// `countByCategory($category) > 0`.
pub(crate) fn is_used(database: &RequestDatabase, category: i64) -> Result<bool, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["COUNT(expense.id) AS total".into()])?
        .from(EXPENSE, "expense", None)?
        .and_where(vec!["expense.category = :category".into()])?
        .set_parameter("category", category, None);
    let rows = Row::all(&builder)?;
    Ok(rows.first().is_some_and(|row| row.number("total") > 0))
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

/// `persist($entity)` and `flush()`.
pub(crate) fn save(database: &RequestDatabase, entity: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    manager.persist(entity)?;
    run_now(manager.flush())
}

/// `remove($entity)` and `flush()`.
pub(crate) fn remove(database: &RequestDatabase, entity: &Object) -> Result<(), Thrown> {
    let manager = database.manager()?;
    run_now(manager.remove(entity))?;
    run_now(manager.flush())
}
