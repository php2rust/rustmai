//! `src/Repository/InvoiceRepository.php` and
//! `src/Repository/InvoiceTemplateRepository.php`.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;

use super::choices::{add_permissions, invoice_templates};
use super::query::{BaseQuery, Order, Viewer};
use super::search::{self, MetaFields, add_search_term};
use super::{details, list, loader, objects};
use crate::doctrine::mapping::{INVOICE, INVOICE_META, INVOICE_TEMPLATE};
use crate::pagination::Page;

/// Where a search looks.
const SEARCH: search::Configuration = search::Configuration {
    fields: &[
        "i.invoiceNumber",
        "i.comment",
        "customer.name",
        "customer.company",
    ],
    meta: Some(MetaFields {
        class: INVOICE_META,
        property: "meta",
        owner: "invoice",
    }),
};

/// `InvoiceArchiveQuery`: the invoices of a list.
#[derive(Debug, Clone)]
pub struct InvoiceArchiveQuery {
    pub base: BaseQuery,
    /// The user who sees the list.
    pub viewer: Viewer,
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
    pub customers: Vec<i64>,
    pub statuses: Vec<String>,
    /// Who made the invoices.
    pub users: Vec<i64>,
}

impl InvoiceArchiveQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("date", Order::Descending)
    }

    /// `new InvoiceArchiveQuery()` with `setCurrentUser()`.
    pub fn new(viewer: Viewer) -> Self {
        Self {
            base: Self::default_base(),
            viewer,
            begin: None,
            end: None,
            customers: Vec::new(),
            statuses: Vec::new(),
            users: Vec::new(),
        }
    }

    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one.
    pub fn count_filter(&self) -> i64 {
        let changes = [
            self.begin.is_some() || self.end.is_some(),
            !self.customers.is_empty(),
            !self.statuses.is_empty(),
            !self.users.is_empty(),
        ];
        let changes: i64 = changes.into_iter().map(i64::from).sum();
        self.base.count_filter(&Self::default_base()) + changes
    }
}

/// The property for the name of a column.
fn column(name: &str) -> &str {
    match name {
        "invoice.number" => "i.invoiceNumber",
        "payed" => "i.paymentDate",
        "total_rate" => "i.total",
        "status" => "i.status",
        "tax" => "i.tax",
        _ => "i.createdAt",
    }
}

/// `getQueryBuilderForQuery($query)`.
fn query_builder(
    manager: &EntityManager,
    query: &InvoiceArchiveQuery,
) -> Result<QueryBuilder, Thrown> {
    let mut builder = manager.create_query_builder();
    let expr = builder.expr();
    builder
        .select(vec![Value::from("i")])?
        .from(INVOICE, "i", None)?;
    if let Some(begin) = &query.begin {
        builder
            .and_where(vec![expr.gte("i.createdAt", ":begin").into()])?
            .set_parameter("begin", DateTime::object(begin.clone()), None);
    }
    if let Some(end) = &query.end {
        builder
            .and_where(vec![expr.lte("i.createdAt", ":end").into()])?
            .set_parameter("end", DateTime::object(end.clone()), None);
    }
    let statuses = query.statuses.iter().map(String::as_str);
    let statuses = PhpArray::list(statuses.map(Value::from));
    for (field, name, values) in [
        ("i.customer", "customer", list(&query.customers)),
        ("i.status", "status", statuses.into()),
        ("i.user", "users", list(&query.users)),
    ] {
        if values.is_truthy() {
            let is_wanted = expr.r#in(field, Value::from(format!(":{name}")))?;
            builder
                .and_where(vec![is_wanted.into()])?
                .set_parameter(name, values, None);
        }
    }
    let order = query.base.order.keyword();
    builder.add_order_by(column(&query.base.order_by), Some(order.into()))?;
    if !query.viewer.sees_all_data {
        builder.left_join("i.customer", "c", None, None, None)?;
        add_permissions(&mut builder, &query.viewer, &["c"])?;
    }
    if let Some(search) = &query.base.search_term {
        builder.left_join("i.customer", "customer", None, None, None)?;
        add_search_term(&mut builder, &SEARCH, search)?;
    }
    Ok(builder)
}

/// `getPagerfantaForQuery($query)`. A page after the last one becomes the
/// last one.
///
/// # Errors
///
/// What the database reports.
pub fn find(manager: &EntityManager, query: &InvoiceArchiveQuery) -> Result<Page, Thrown> {
    let base = &query.base;
    let build = || query_builder(manager, query);
    details::page("i.id", build, base.page_size, base.page, |builder| {
        load(manager, &builder)
    })
}

/// The invoices that a query finds, with what the lists show of them.
fn load(manager: &EntityManager, builder: &QueryBuilder) -> Result<Vec<Object>, Thrown> {
    let invoices = objects(builder)?;
    loader::invoices(manager, &invoices)?;
    Ok(invoices)
}

/// `getInvoicesForQuery($query)`: all invoices, not only those of a page.
///
/// # Errors
///
/// What the database reports.
pub fn find_all(
    manager: &EntityManager,
    query: &InvoiceArchiveQuery,
) -> Result<Vec<Object>, Thrown> {
    load(manager, &query_builder(manager, query)?)
}

/// `InvoiceTemplateRepository::hasTemplate()`.
///
/// # Errors
///
/// What the database reports.
pub fn has_template(manager: &EntityManager) -> Result<bool, Thrown> {
    Ok(details::count(manager, INVOICE_TEMPLATE)? > 0)
}

/// `InvoiceTemplateRepository::getPagerfantaForQuery($query)`.
///
/// # Errors
///
/// What the database reports.
pub fn templates(manager: &EntityManager, query: &BaseQuery) -> Result<Page, Thrown> {
    let build = || invoice_templates(manager);
    details::page("t.id", build, query.page_size, query.page, |builder| {
        objects(&builder)
    })
}

/// All templates, by their names.
///
/// # Errors
///
/// What the database reports.
pub fn all_templates(manager: &EntityManager) -> Result<Vec<Object>, Thrown> {
    objects(&invoice_templates(manager)?)
}
