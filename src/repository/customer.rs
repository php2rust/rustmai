//! `src/Repository/CustomerRepository.php`: the query of the list with the
//! customers.

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use super::choices::{BOOLEAN, add_permissions};
use super::query::CustomerQuery;
use super::search::{self, MetaFields, add_search_term};
use super::{details, load_teams, objects};
use crate::doctrine::entity::text;
use crate::doctrine::mapping::{CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_META, CUSTOMER_RATE, PROJECT};
use crate::pagination::Page;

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
    meta: Some(MetaFields {
        class: CUSTOMER_META,
        property: "meta",
        owner: "customer",
    }),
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

/// Loads the customers with their teams (`CustomerLoader`).
fn load(manager: &EntityManager, builder: &QueryBuilder) -> Result<Vec<Object>, Thrown> {
    let customers = objects(builder)?;
    load_teams(manager, CUSTOMER, &customers)?;
    Ok(customers)
}

/// `countCustomersForQuery($query)`.
///
/// # Errors
///
/// What the database reports.
pub fn count_for_query(manager: &EntityManager, query: &CustomerQuery) -> Result<i64, Thrown> {
    details::count_distinct("c.id", query_builder(manager, query)?)
}

/// `getPagerfantaForQuery($query)`. A page after the last one becomes the
/// last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &CustomerQuery) -> Result<Page, Thrown> {
    let base = &query.base;
    let build = || query_builder(manager, query);
    details::page("c.id", build, base.page_size, base.page, |builder| {
        load(manager, &builder)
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
    details::count(manager, CUSTOMER)
}

/// The ids of the customers that have a number.
///
/// # Errors
///
/// What the database reports.
pub fn ids_with_number(manager: &EntityManager, number: &str) -> Result<Vec<i64>, Thrown> {
    details::ids_with_number(manager, CUSTOMER, number)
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
    details::delete(manager, customer, || {
        move_projects(manager, customer, replacement)
    })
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
    details::move_to(manager, PROJECT, "customer", customer, replacement)
}

/// `getComments($customer)`: the pinned comments come first.
///
/// # Errors
///
/// What the database reports.
pub fn comments(manager: &EntityManager, customer: &Object) -> Result<Vec<Object>, Thrown> {
    details::comments(manager, CUSTOMER_COMMENT, "customer", customer)
}

/// `CustomerRateRepository::getRatesForCustomer($customer)`.
///
/// # Errors
///
/// What the database reports.
pub fn rates(manager: &EntityManager, customer: &Object) -> Result<Vec<Object>, Thrown> {
    details::rates(manager, CUSTOMER_RATE, "customer", customer)
}

/// `TeamRepository::getTeamsForQuery($query)` for one customer, with the
/// members of the teams.
///
/// # Errors
///
/// What the database reports.
pub fn teams(manager: &EntityManager, customer: &Object) -> Result<Vec<Object>, Thrown> {
    details::teams(manager, "customers", customer)
}
