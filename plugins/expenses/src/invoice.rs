//! `Invoice/ExpenseInvoiceItemRepository.php` and
//! `Invoice/ExpenseInvoiceItem.php`: the expenses on invoices.
//!
//! Without an expense for an invoice, the original stops with an error,
//! because it returns a variable that has no value. This port returns an empty
//! list, so that invoices without expenses are possible.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, id_of, read, read_text, related};
use kimai_rs::invoice::entry::{Entry, Source};
use kimai_rs::repository::query::TimesheetQuery;
use kimai_rs::repository::{list, objects};
use kimai_rs::twig::object::view_object;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::{EXPENSE, date, number, total};
use crate::repository::expenses;

/// `ExpenseInvoiceItem::class`.
const ITEM: &str = "KimaiPlugin\\KimaiExpensesCommunityBundle\\Invoice\\ExpenseInvoiceItem";
/// `getType()`.
const KIND: &str = "expense";

fn add_filters(builder: &mut QueryBuilder, query: &TimesheetQuery) -> Result<(), Thrown> {
    builder
        .and_where(vec!["expense.billable = :billable".into()])?
        .set_parameter("billable", true, None)
        .and_where(vec!["expense.project IS NOT NULL".into()])?;
    for (name, condition, time) in [
        ("begin", "expense.date >= :begin", &query.begin),
        ("end", "expense.date <= :end", &query.end),
    ] {
        if let Some(time) = time {
            let time = DateTime::object(time.clone());
            builder
                .and_where(vec![condition.into()])?
                .set_parameter(name, time, None);
        }
    }
    if let Some(is_exported) = query.is_exported {
        builder
            .and_where(vec!["expense.exported = :exported".into()])?
            .set_parameter("exported", is_exported, None);
    }
    for (name, condition, ids) in [
        (
            "customers",
            "project.customer IN (:customers)",
            &query.customers,
        ),
        ("projects", "project.id IN (:projects)", &query.projects),
        (
            "activities",
            "activity.id IN (:activities)",
            &query.activities,
        ),
        ("users", "owner.id IN (:users)", &query.users),
    ] {
        if !ids.is_empty() {
            builder
                .and_where(vec![condition.into()])?
                .set_parameter(name, list(ids), None);
        }
    }
    Ok(())
}

/// The expense belongs to another customer than its project.
fn has_other_customer(expense: &Object, project: &Object) -> Result<bool, Thrown> {
    let Some(customer) = related(expense, "customer")? else {
        return Ok(false);
    };
    let of_project = related(project, "customer")?;
    let of_project = of_project.map(|customer| id_of(&customer)).transpose()?;
    Ok(of_project.flatten() != id_of(&customer)?)
}

/// `new ExpenseInvoiceItem($expense)` for the templates.
fn item(expense: &Object) -> Result<Value, Thrown> {
    let quantity = Value::Float(number(expense, "quantity")?);
    let date = date(expense)?.map_or(Value::Null, DateTime::object);
    let category = related(expense, "category")?;
    let category = category.map(|category| read(&category, "name"));
    Ok(view_object(
        ITEM,
        [
            ("getExpense", Value::Object(expense.clone())),
            ("getId", read(expense, "id")?),
            ("isExported", read(expense, "exported")?),
            ("isBillable", read(expense, "billable")?),
            ("getAmount", quantity),
            ("getActivity", read(expense, "activity")?),
            ("getProject", read(expense, "project")?),
            ("getFixedRate", number(expense, "cost")?.into()),
            ("getHourlyRate", Value::Null),
            ("getRate", total(expense)?.into()),
            ("getInternalRate", Value::Null),
            ("getUser", read(expense, "user")?),
            ("getBegin", date.clone()),
            ("getEnd", date),
            ("getDuration", 0.into()),
            ("getDescription", read(expense, "description")?),
            ("getType", KIND.into()),
            ("getCategory", category.transpose()?.unwrap_or_default()),
            ("getMetaField", Value::Null),
            ("getVisibleMetaFields", PhpArray::new().into()),
            ("getMetaFields", PhpArray::new().into()),
            ("getTagsAsArray", PhpArray::new().into()),
        ],
    ))
}

fn entry(expense: &Object) -> Result<Entry, Thrown> {
    let date = date(expense)?;
    let category = related(expense, "category")?;
    let category = category.map(|category| read_text(&category, "name"));
    Ok(Entry {
        id: id(expense)?,
        source: Source::Plugin {
            value: item(expense)?,
            fields: Vec::new(),
        },
        kind: KIND,
        category: category.transpose()?.unwrap_or_default(),
        amount: number(expense, "quantity")?,
        fixed_rate: Some(number(expense, "cost")?),
        hourly_rate: None,
        rate: total(expense)?,
        internal_rate: None,
        duration: 0,
        begin: date.clone(),
        end: date,
        user: related(expense, "user")?,
        activity: related(expense, "activity")?,
        project: related(expense, "project")?,
        description: read_text(expense, "description")?,
    })
}

/// `getInvoiceItemsForQuery($query)`.
pub(crate) fn entries(
    database: &RequestDatabase,
    query: &TimesheetQuery,
) -> Result<Vec<Entry>, Thrown> {
    let mut builder = expenses(database)?;
    add_filters(&mut builder, query)?;
    let order = query.base.order.keyword();
    builder
        .order_by("expense.date", Some(order.into()))?
        .add_order_by("expense.id", Some(order.into()))?;
    let mut entries = Vec::new();
    for expense in objects(&builder)? {
        if let Some(project) = related(&expense, "project")?
            && !has_other_customer(&expense, &project)?
        {
            entries.push(entry(&expense)?);
        }
    }
    Ok(entries)
}

/// `setExported($invoiceItems)`.
pub(crate) fn set_exported(database: &RequestDatabase, entries: &[Entry]) -> Result<(), Thrown> {
    let own = entries.iter().filter(|entry| {
        matches!(&entry.source, Source::Plugin { value: Value::Object(item), .. } if item.class() == ITEM)
    });
    let ids: Vec<_> = own.map(|entry| entry.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let mut builder = database.manager()?.create_query_builder();
    builder
        .update(Some(EXPENSE), Some("expense"))?
        .set("expense.exported", ":exported")?
        .and_where(vec!["expense.id IN (:ids)".into()])?
        .set_parameter("exported", true, None)
        .set_parameter("ids", list(&ids), None);
    run_now(builder.get_query()?.execute(None, None)).map(drop)
}
