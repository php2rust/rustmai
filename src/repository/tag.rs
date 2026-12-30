//! `src/Repository/TagRepository.php`.

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::choices::BOOLEAN;
use super::details::in_transaction;
use super::objects;
use super::query::TagQuery;
use super::search::{Configuration, add_search_term};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::write;
use crate::doctrine::mapping::{TAG, TIMESHEET};
use crate::pagination::{Page, Pagination};

/// The most tags that a select box shows (`TagsType::MAX_AMOUNT_SELECT`).
const MOST_IN_A_SELECT_BOX: i64 = 500;

/// Where the search of the list looks.
const SEARCH: Configuration = Configuration {
    fields: &["tag.name"],
    meta: None,
};

/// The column of the first row, if there is one.
fn first(rows: &[PhpArray], column: &str) -> Option<Value> {
    rows.first()?.get(&Key::from(column)).cloned()
}

/// Returns whether there are more visible tags than a select box can show.
///
/// # Errors
///
/// The database does not answer.
pub fn are_many(database: &RequestDatabase) -> Result<bool, Thrown> {
    let sql = "SELECT COUNT(*) AS amount FROM kimai2_tags WHERE visible = 1";
    let rows = database.rows(sql, &php_array![])?;
    let amount = first(&rows, "amount");
    Ok(amount.is_some_and(|amount| to_int(&amount) > MOST_IN_A_SELECT_BOX))
}

/// `find($id)`, only the id.
///
/// # Errors
///
/// The database does not answer.
pub fn known_id(database: &RequestDatabase, id: &Value) -> Result<Option<Value>, Thrown> {
    let sql = "SELECT id FROM kimai2_tags WHERE id = ?";
    let rows = database.rows(sql, &php_array![id.clone()])?;
    Ok(first(&rows, "id"))
}

/// `findTagByName($name)`, only the id.
///
/// # Errors
///
/// The database does not answer.
pub fn id_by_name(database: &RequestDatabase, name: &Value) -> Result<Option<Value>, Thrown> {
    let sql = "SELECT id FROM kimai2_tags WHERE name = ?";
    let rows = database.rows(sql, &php_array![name.clone()])?;
    Ok(first(&rows, "id"))
}

/// `findTagsByName($names, true)`: the ids of the visible tags with these
/// names.
///
/// # Errors
///
/// What the database reports.
pub fn visible_ids(database: &RequestDatabase, names: &[String]) -> Result<Vec<i64>, Thrown> {
    let mut ids = Vec::new();
    for name in names {
        let sql = "SELECT id FROM kimai2_tags WHERE name = ? AND visible = 1";
        let rows = database.rows(sql, &php_array![name.as_str()])?;
        ids.extend(first(&rows, "id").as_ref().map(to_int));
    }
    Ok(ids)
}

/// `findAllTags($filter)`: the visible tags, by their names. In a filter, `%`
/// and `_` are wildcards, as in the original.
///
/// # Errors
///
/// What the database reports.
pub fn visible(manager: &EntityManager, filter: Option<&str>) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_visible = builder.expr().eq("t.visible", ":visible");
    builder
        .select(vec![Value::from("t")])?
        .from(TAG, "t", None)?
        .add_order_by("t.name", Some("ASC".into()))?
        .and_where(vec![is_visible.into()])?
        .set_parameter("visible", true, Some(BOOLEAN.into()));
    if let Some(filter) = filter {
        builder
            .and_where(vec!["t.name LIKE :filter".into()])?
            .set_parameter("filter", format!("%{filter}%"), None);
    }
    objects(&builder)
}

/// Stores a new tag.
///
/// # Errors
///
/// The database does not take the tag.
pub fn create(database: &RequestDatabase, name: &str) -> Result<Object, Thrown> {
    let tag = construct(TAG, &[])?;
    write(&tag, "name", Value::from(name.trim()))?;
    let manager = database.manager()?;
    manager.persist(&tag)?;
    run_now(manager.flush())?;
    Ok(tag)
}

/// `getQueryBuilderForQuery($query)`: some columns of the tags, and how many
/// time records have the tag.
///
/// # Errors
///
/// The query is not valid.
pub fn query_builder(manager: &EntityManager, query: &TagQuery) -> Result<QueryBuilder, Thrown> {
    let mut records = manager.create_query_builder();
    records
        .from(TIMESHEET, "t", None)?
        .select(vec![Value::from("COUNT(tags)")])?
        .inner_join("t.tags", "tags", None, None, None)?
        .r#where(vec!["tags.id = tag.id".into()])?;
    let amount = format!("({}) as amount", records.get_dql()?);

    let mut builder = manager.create_query_builder();
    builder
        .from(TAG, "tag", None)?
        .select(vec!["tag.id, tag.name, tag.color, tag.visible".into()])?
        .add_select(vec![amount.into()])?;
    if let Some(is_visible) = query.visibility.condition() {
        let condition = builder.expr().eq("tag.visible", ":visible");
        builder.and_where(vec![condition.into()])?.set_parameter(
            "visible",
            is_visible,
            Some(BOOLEAN.into()),
        );
    }
    let column = match query.base.order_by.as_str() {
        "amount" => "amount".to_owned(),
        column => format!("tag.{column}"),
    };
    let order = query.base.order.keyword();
    builder.add_order_by(column, Some(order.into()))?;
    if let Some(search) = &query.base.search_term {
        add_search_term(&mut builder, &SEARCH, search)?;
    }
    Ok(builder)
}

/// `getTagCount($query)`: one page of the rows of [`query_builder`]. A page
/// after the last one becomes the last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &TagQuery) -> Result<Page, Thrown> {
    let mut counter = query_builder(manager, query)?;
    counter.reset_dql_part("orderBy");
    let count = counter.expr().count("tag");
    counter.select(vec![count.into()])?;
    let count = run_now(counter.get_query()?.get_single_scalar_result())?;

    let pagination = Pagination::new(to_int(&count), query.base.page_size, query.base.page);
    let mut builder = query_builder(manager, query)?;
    builder
        .set_first_result(Some(pagination.offset()))
        .set_max_results(Some(query.base.page_size))?;
    let rows = match run_now(builder.get_query()?.get_result(HYDRATE_OBJECT))? {
        Value::Array(rows) => rows,
        _ => PhpArray::new(),
    };
    let rows = rows.values().filter_map(|row| match row {
        Value::Array(row) => StdClass::object(row.clone()).as_object().cloned(),
        _ => None,
    });
    Ok(Page {
        pagination,
        records: rows.collect(),
    })
}

/// `multiDelete($tags)`.
///
/// # Errors
///
/// What the database reports.
pub fn delete_all(manager: &EntityManager, tags: &[Object]) -> Result<(), Thrown> {
    in_transaction(manager, || {
        tags.iter().try_for_each(|tag| run_now(manager.remove(tag)))
    })
}

/// `multiUpdate($tags)`.
///
/// # Errors
///
/// What the database reports.
pub fn store_all(manager: &EntityManager, tags: &[Object]) -> Result<(), Thrown> {
    in_transaction(manager, || {
        tags.iter().try_for_each(|tag| manager.persist(tag))
    })
}
