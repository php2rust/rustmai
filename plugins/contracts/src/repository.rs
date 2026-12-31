//! `Repository/ContractRepository.php` and `Repository/LicenseRepository.php`.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, read, related, text, write};
use kimai_rs::pagination::Page;
use kimai_rs::repository::choices::BOOLEAN;
use kimai_rs::repository::query::BaseQuery;
use kimai_rs::repository::search::{Configuration, add_search_term};
use kimai_rs::repository::{details, objects};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Key, Object, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::{CONTRACT, LICENSE, customer_label};
use crate::query::ContractQuery;

/// `ContractRepository::DUE_DATE`.
const DUE_DATE: &str = "DATE_ADD(c.lastInvoiceDate, c.termMonths, 'MONTH')";

/// Where the searches look.
const CONTRACT_SEARCH: Configuration = Configuration {
    fields: &["c.name", "c.comment", "c.customerName", "cu.name"],
    meta: None,
};
const LICENSE_SEARCH: Configuration = Configuration {
    fields: &["l.name", "l.vendor"],
    meta: None,
};

/// `ContractRepository::ORDER_FIELDS`.
fn contract_column(name: &str) -> &'static str {
    match name {
        "customer" => "customerLabel",
        "comment" => "c.comment",
        "start" => "c.start",
        "end" => "c.end",
        "price" => "c.price",
        "term_months" => "c.termMonths",
        "last_invoice_date" => "c.lastInvoiceDate",
        "due_date" => "dueDate",
        "created_at" => "c.createdAt",
        _ => "c.name",
    }
}

/// `LicenseRepository::ORDER_FIELDS`.
fn license_column(name: &str) -> &'static str {
    match name {
        "vendor" => "l.vendor",
        "purchase_price" => "l.purchasePrice",
        "term_months" => "l.termMonths",
        "renewal_date" => "l.renewalDate",
        _ => "l.name",
    }
}

/// The conditions for the date of the next invoice.
fn add_due_dates(builder: &mut QueryBuilder, query: &ContractQuery) -> Result<(), Thrown> {
    let expr = builder.expr();
    if let Some(until) = &query.due_until {
        builder
            .and_where(vec![expr.lte(DUE_DATE, ":dueUntil").into()])?
            .set_parameter("dueUntil", until.format("Y-m-d"), None);
    }
    let Some(due) = query.due else {
        return Ok(());
    };
    let before = DateTimeImmutable::new(due.end(), None).map_err(|error| thrown(&error))?;
    // Contracts without an invoice have no such date, but are open if they
    // have a price.
    let is_new = expr.and_x(vec![
        expr.is_null("c.lastInvoiceDate").into(),
        expr.gt("c.price", 0).into(),
    ])?;
    let is_due = expr.or_x(vec![expr.lt(DUE_DATE, ":dueBefore").into(), is_new.into()])?;
    builder
        .and_where(vec![is_due.into()])?
        .set_parameter("dueBefore", before.format("Y-m-d"), None)
        .add_order_by("dueDate", Some("ASC".into()))?;
    Ok(())
}

/// `getQueryBuilderForQuery($query)` of the contracts.
fn contracts_for(
    database: &RequestDatabase,
    query: &ContractQuery,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    let expr = builder.expr();
    let label = "COALESCE(c.customerName, cu.name) AS HIDDEN customerLabel";
    builder
        .from(CONTRACT, "c", None)?
        .select(vec!["c".into(), "cu".into(), "l".into()])?
        .add_select(vec![label.into()])?
        .add_select(vec![format!("{DUE_DATE} AS HIDDEN dueDate").into()])?
        .left_join("c.customer", "cu", None, None, None)?
        .left_join("c.license", "l", None, None, None)?;
    if let Some(is_visible) = query.visibility.condition() {
        builder
            .and_where(vec![expr.eq("c.visible", ":visible").into()])?
            .set_parameter("visible", is_visible, Some(BOOLEAN.into()));
    }
    for (field, name, value) in [
        ("c.customer", "customer", query.customer),
        ("c.license", "license", query.license),
        ("c.termMonths", "termMonths", query.term_months),
    ] {
        if let Some(value) = value {
            builder
                .and_where(vec![expr.eq(field, format!(":{name}")).into()])?
                .set_parameter(name, value, None);
        }
    }
    if let Some(external_id) = &query.external_id {
        builder
            .and_where(vec![expr.eq("c.externalId", ":externalId").into()])?
            .set_parameter("externalId", external_id.as_str(), None);
    }
    add_due_dates(&mut builder, query)?;
    if let Some(search) = &query.base.search_term {
        add_search_term(&mut builder, &CONTRACT_SEARCH, search)?;
    }
    let order = query.base.order.keyword();
    builder
        .add_order_by(contract_column(&query.base.order_by), Some(order.into()))?
        .add_order_by("c.name", Some("ASC".into()))?;
    Ok(builder)
}

/// `getPagerfantaForQuery($query)` of the contracts.
pub(crate) fn contract_page(
    database: &RequestDatabase,
    query: &ContractQuery,
) -> Result<Page, Thrown> {
    let build = || contracts_for(database, query);
    let base = &query.base;
    details::page("c.id", build, base.page_size, base.page, |builder| {
        objects(&builder)
    })
}

/// `getContractsForQuery($query)`.
pub(crate) fn contracts(
    database: &RequestDatabase,
    query: &ContractQuery,
) -> Result<Vec<Object>, Thrown> {
    objects(&contracts_for(database, query)?)
}

/// `sumPriceForQuery($query)`.
pub(crate) fn price_sum(database: &RequestDatabase, query: &ContractQuery) -> Result<f64, Thrown> {
    let mut builder = contracts_for(database, query)?;
    builder
        .reset_dql_part("orderBy")
        .select(vec!["SUM(c.price)".into()])?;
    let sum = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(to_float(&sum))
}

/// `getQueryBuilderForQuery($query)` of the licences.
fn licenses_for(database: &RequestDatabase, query: &BaseQuery) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder.select(vec!["l".into()])?.from(LICENSE, "l", None)?;
    if let Some(search) = &query.search_term {
        add_search_term(&mut builder, &LICENSE_SEARCH, search)?;
    }
    let order = query.order.keyword();
    builder
        .add_order_by(license_column(&query.order_by), Some(order.into()))?
        .add_order_by("l.name", Some("ASC".into()))?;
    Ok(builder)
}

/// `getPagerfantaForQuery($query)` of the licences.
pub(crate) fn license_page(database: &RequestDatabase, query: &BaseQuery) -> Result<Page, Thrown> {
    let build = || licenses_for(database, query);
    details::page("l.id", build, query.page_size, query.page, |builder| {
        objects(&builder)
    })
}

/// `getLicensesForQuery($query)`.
pub(crate) fn licenses(
    database: &RequestDatabase,
    query: &BaseQuery,
) -> Result<Vec<Object>, Thrown> {
    objects(&licenses_for(database, query)?)
}

/// `saveContract($contract)`: it keeps the name of the customer, who can be
/// deleted later.
pub(crate) fn save_contract(database: &RequestDatabase, contract: &Object) -> Result<(), Thrown> {
    if read(contract, "customerName")?.is_null()
        && let Some(customer) = related(contract, "customer")?
    {
        write(contract, "customerName", read(&customer, "name")?)?;
    }
    database.store(contract)
}

/// `mb_strtolower(trim($value))`.
fn normalized(value: &Value) -> String {
    let text = text(value).unwrap_or_default();
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}'])
        .to_lowercase()
}

/// If the three texts that tell a duplicate are those of the stored contract.
fn is_unchanged(
    database: &RequestDatabase,
    contract: &Object,
    [customer, name, comment]: [&str; 3],
) -> Result<bool, Thrown> {
    let unit_of_work = database.manager()?.get_unit_of_work();
    let original = unit_of_work.get_original_entity_data(contract);
    let value = |name: &str| {
        let value = original.get(&Key::from(name));
        value.cloned().unwrap_or_default()
    };
    let old_customer = match (value("customerName"), value("customer")) {
        (Value::Null, Value::Object(customer)) => read(&customer, "name")?,
        (name, _) => name,
    };
    Ok(normalized(&value("name")) == name
        && normalized(&value("comment")) == comment
        && normalized(&old_customer) == customer)
}

/// `findDuplicates($contract)`: the other contracts with the same customer,
/// name and comment.
pub(crate) fn duplicates(
    database: &RequestDatabase,
    contract: &Object,
) -> Result<Vec<Object>, Thrown> {
    let customer = normalized(&customer_label(contract)?);
    let name = normalized(&read(contract, "name")?);
    let comment = normalized(&read(contract, "comment")?);
    let id = id_of(contract)?;
    if id.is_some() && is_unchanged(database, contract, [&customer, &name, &comment])? {
        return Ok(Vec::new());
    }
    let mut builder = database.manager()?.create_query_builder();
    let expr = builder.expr();
    let customer_of = "LOWER(TRIM(COALESCE(c.customerName, cu.name, '')))";
    let comment_of = "LOWER(TRIM(COALESCE(c.comment, '')))";
    builder
        .select(vec!["c".into()])?
        .from(CONTRACT, "c", None)?
        .left_join("c.customer", "cu", None, None, None)?
        .and_where(vec![expr.eq(customer_of, ":customer").into()])?
        .and_where(vec![expr.eq("LOWER(TRIM(c.name))", ":name").into()])?
        .and_where(vec![expr.eq(comment_of, ":comment").into()])?
        .set_parameter("customer", customer, None)
        .set_parameter("name", name, None)
        .set_parameter("comment", comment, None);
    if let Some(id) = id {
        builder
            .and_where(vec![expr.neq("c.id", ":id").into()])?
            .set_parameter("id", id, None);
    }
    objects(&builder)
}
