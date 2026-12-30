//! `src/Repository/CustomerRepository.php`: the query of the list with the
//! customers.

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::choices::{BOOLEAN, add_permissions};
use super::query::CustomerQuery;
use super::search::{self, add_search_term};
use super::{load_members, load_teams, objects};
use crate::doctrine::entity::{id, text};
use crate::doctrine::mapping::{
    CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_META, CUSTOMER_RATE, PROJECT, TEAM,
};
use crate::pagination::Pagination;

/// Where a search looks.
const SEARCH: search::Configuration = search::Configuration {
    fields: &[
        "c.name",
        "c.comment",
        "c.company",
        "c.vatId",
        "c.number",
        "c.contact",
        "c.phone",
        "c.email",
        "c.address",
        "c.invoiceEmail",
    ],
    meta_class: CUSTOMER_META,
    meta_owner: "customer",
};

/// `getQueryBuilderForQuery($query)`.
///
/// # Errors
///
/// The query is not valid.
pub fn query_builder(
    manager: &EntityManager,
    query: &CustomerQuery,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("c")])?
        .from(CUSTOMER, "c", None)?;
    if let Some(country) = &query.country {
        builder
            .and_where(vec![expr.eq("c.country", ":country").into()])?
            .set_parameter("country", country.as_str(), None);
    }
    let column = match query.base.order_by.as_str() {
        "vat_id" => "vatId",
        "invoice_email" => "invoiceEmail",
        column => column,
    };
    let order = query.base.order.keyword();
    builder.add_order_by(format!("c.{column}"), Some(order.into()))?;
    if let Some(is_visible) = query.visibility.condition() {
        builder
            .and_where(vec![expr.eq("c.visible", ":visible").into()])?
            .set_parameter("visible", is_visible, Some(BOOLEAN.into()));
    }
    add_permissions(&mut builder, &query.viewer, &["c"])?;
    if let Some(search) = &query.base.search_term {
        add_search_term(&mut builder, &SEARCH, search)?;
    }
    Ok(builder)
}

/// The customers of one page.
pub struct CustomerResult {
    /// The number of all customers that match, and the page.
    pub pagination: Pagination,
    pub customers: Vec<Object>,
}

/// `getPagerfantaForQuery($query)`. A page after the last one becomes the
/// last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &CustomerQuery) -> Result<CustomerResult, Thrown> {
    let mut counter = query_builder(manager, query)?;
    counter.reset_dql_part("orderBy");
    let count = counter.expr().count_distinct(&["c.id".into()])?;
    counter.select(vec![count.into()])?;
    let count = run_now(counter.get_query()?.get_single_scalar_result())?;

    let base = &query.base;
    let pagination = Pagination::new(to_int(&count), base.page_size, base.page);
    let mut page = query_builder(manager, query)?;
    page.set_first_result(Some(pagination.offset()))
        .set_max_results(Some(base.page_size))?;
    let customers = objects(&page)?;
    load_teams(manager, CUSTOMER, &customers)?;
    Ok(CustomerResult {
        pagination,
        customers,
    })
}

/// `getCustomersForQuery($query)`: all customers, not only those of a page.
///
/// # Errors
///
/// What the database reports.
pub fn find_all(manager: &EntityManager, query: &CustomerQuery) -> Result<Vec<Object>, Thrown> {
    let customers = objects(&query_builder(manager, query)?)?;
    load_teams(manager, CUSTOMER, &customers)?;
    Ok(customers)
}

/// The codes of the countries that customers have.
///
/// # Errors
///
/// What the database reports.
pub fn countries(manager: &EntityManager) -> Result<Vec<String>, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("c.country")])?
        .distinct(true)
        .from(CUSTOMER, "c", None)?;
    let Value::Array(codes) = run_now(builder.get_query()?.get_single_column_result())? else {
        return Ok(Vec::new());
    };
    let codes = codes.values().filter_map(text);
    Ok(codes.filter(|code| !code.is_empty()).collect())
}

/// `countCustomer()`.
///
/// # Errors
///
/// What the database reports.
pub fn count(manager: &EntityManager) -> Result<i64, Thrown> {
    let mut builder = manager.create_query_builder();
    builder
        .select(vec![Value::from("COUNT(c.id)")])?
        .from(CUSTOMER, "c", None)?;
    let count = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(to_int(&count))
}

/// The ids of the customers that have a number.
///
/// # Errors
///
/// What the database reports.
pub fn ids_with_number(manager: &EntityManager, number: &str) -> Result<Vec<i64>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_same = builder.expr().eq("c.number", ":number");
    builder
        .select(vec![Value::from("c.id")])?
        .from(CUSTOMER, "c", None)?
        .and_where(vec![is_same.into()])?
        .set_parameter("number", number, None);
    let ids = run_now(builder.get_query()?.get_single_column_result())?;
    Ok(match ids {
        Value::Array(ids) => ids.values().map(to_int).collect(),
        _ => Vec::new(),
    })
}

/// `deleteCustomer($delete, $replace)`.
///
/// # Errors
///
/// What the database reports.
pub fn delete(
    manager: &EntityManager,
    customer: &Object,
    replacement: Option<&Object>,
) -> Result<(), Thrown> {
    run_now(manager.begin_transaction())?;
    let result = move_projects(manager, customer, replacement)
        .and_then(|()| run_now(manager.remove(customer)))
        .and_then(|()| run_now(manager.flush()))
        .and_then(|()| run_now(manager.commit()));
    if result.is_err() {
        run_now(manager.rollback())?;
    }
    result
}

/// Gives the projects of a customer to another one, if there is one.
fn move_projects(
    manager: &EntityManager,
    customer: &Object,
    replacement: Option<&Object>,
) -> Result<(), Thrown> {
    let Some(replacement) = replacement else {
        return Ok(());
    };
    let mut builder = manager.create_query_builder();
    builder
        .update(Some(PROJECT), Some("p"))?
        .set("p.customer", Value::from(":replace"))?
        .and_where(vec!["p.customer = :delete".into()])?
        .set_parameter("delete", id(customer)?, None)
        .set_parameter("replace", id(replacement)?, None);
    run_now(builder.get_query()?.execute(None, None)).map(drop)
}

/// `getComments($customer)`: the pinned comments come first.
///
/// # Errors
///
/// What the database reports.
pub fn comments(manager: &EntityManager, customer: &Object) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_owner = builder.expr().eq("comments.customer", ":customer");
    builder
        .select(vec!["comments".into()])?
        .from(CUSTOMER_COMMENT, "comments", None)?
        .and_where(vec![is_owner.into()])?
        .add_order_by("comments.pinned", Some("DESC".into()))?
        .add_order_by("comments.createdAt", Some("DESC".into()))?
        .set_parameter("customer", id(customer)?, None);
    objects(&builder)
}

/// `CustomerRateRepository::getRatesForCustomer($customer)`.
///
/// # Errors
///
/// What the database reports.
pub fn rates(manager: &EntityManager, customer: &Object) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_owner = builder.expr().eq("r.customer", ":customer");
    builder
        .select(vec!["r, u, c".into()])?
        .from(CUSTOMER_RATE, "r", None)?
        .left_join("r.user", "u", None, None, None)?
        .left_join("r.customer", "c", None, None, None)?
        .and_where(vec![is_owner.into()])?
        .add_order_by("u.alias", None)?
        .set_parameter("customer", id(customer)?, None);
    objects(&builder)
}

/// `TeamRepository::getTeamsForQuery($query)` for one customer, with the
/// members of the teams.
///
/// # Errors
///
/// What the database reports.
pub fn teams(manager: &EntityManager, customer: &Object) -> Result<Vec<Object>, Thrown> {
    let mut builder = manager.create_query_builder();
    let is_for_customer = builder.expr().r#in("customers.id", ":customer")?;
    builder
        .select(vec!["t".into()])?
        .from(TEAM, "t", None)?
        .left_join("t.customers", "customers", None, None, None)?
        .and_where(vec![is_for_customer.into()])?
        .order_by("t.name", Some("ASC".into()))?
        .set_parameter("customer", id(customer)?, None);
    let teams = objects(&builder)?;
    load_members(manager, &teams)?;
    Ok(teams)
}
