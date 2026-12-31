//! `src/Invoice/InvoiceModel.php`, `src/Invoice/CalculatorInterface.php` and
//! `src/Invoice/TaxRow.php`, as the templates of an invoice read them. New
//! templates use the texts in `invoice`, but many older ones use `model`.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

use super::item::Item;
use super::model::{Model, Query, TaxRow, optional};
use crate::doctrine::entity::read;
use crate::twig::object::view_object;

fn date(date: Option<&DateTimeImmutable>) -> Value {
    date.map_or(Value::Null, |date| DateTime::object(date.clone()))
}

fn entity(entity: Option<&Object>) -> Value {
    entity.map_or(Value::Null, |entity| Value::Object(entity.clone()))
}

fn entities(objects: &[Object]) -> Value {
    PhpArray::list(objects.iter().cloned().map(Value::Object)).into()
}

/// `InvoiceQuery`.
fn query(query: &Query) -> Value {
    view_object(
        "App\\Repository\\Query\\InvoiceQuery",
        [
            ("getBegin", date(query.records.begin.as_ref())),
            ("getEnd", date(query.records.end.as_ref())),
            ("getProject", entity(query.project())),
            ("getProjects", entities(&query.projects)),
            ("getActivity", entity(query.activity())),
            ("getActivities", entities(&query.activities)),
            ("getInvoiceDate", date(query.date.as_ref())),
        ],
    )
}

/// `TaxRow`.
fn tax_row(row: &TaxRow) -> Value {
    let tax = view_object(
        "App\\Entity\\Tax",
        [
            ("getName", row.tax.name.as_str().into()),
            ("getRate", row.tax.rate.into()),
            ("isShow", row.tax.is_shown.into()),
            ("getNote", optional(row.tax.note.clone())),
        ],
    );
    view_object(
        "App\\Invoice\\TaxRow",
        [
            ("getTax", tax),
            ("getBasePrice", row.base.into()),
            ("getAmount", row.amount.into()),
        ],
    )
}

/// `CalculatorInterface`.
fn calculator(model: &Model<'_>) -> Result<Value, Thrown> {
    let sums = &model.sums;
    let items = model.items.iter().map(Item::value);
    let rows = sums.taxes.iter().map(tax_row);
    Ok(view_object(
        "App\\Invoice\\CalculatorInterface",
        [
            ("getId", read(&model.template, "calculator")?),
            ("getEntries", PhpArray::list(items).into()),
            ("getSubtotal", sums.subtotal.into()),
            ("getVat", to_float(&read(&model.template, "vat")?).into()),
            ("getTaxRows", PhpArray::list(rows).into()),
            ("getTax", sums.tax.into()),
            ("getTotal", sums.total.into()),
            ("getTimeWorked", sums.time_worked.into()),
        ],
    ))
}

/// `InvoiceModel`.
///
/// # Errors
///
/// What the generator of the number or the database reports.
pub fn view(model: &Model<'_>) -> Result<Value, Thrown> {
    let [start, end] = model.period()?;
    let period = view_object(
        "App\\Invoice\\InvoicePeriod",
        [
            ("getStart", date(Some(&start))),
            ("getEnd", date(Some(&end))),
        ],
    );
    let records = model.records.iter().map(|record| record.object().clone());
    Ok(view_object(
        "App\\Invoice\\InvoiceModel",
        [
            ("getQuery", query(&model.query)),
            ("getEntries", entities(&records.collect::<Vec<_>>())),
            ("getInvoicePeriod", period),
            ("getTemplate", Value::Object(model.template.clone())),
            ("getCustomer", Value::Object(model.customer.clone())),
            ("getDueDate", date(Some(&model.due_date()?))),
            ("getInvoiceDate", date(Some(&model.date))),
            ("getInvoiceNumber", model.number()?.into()),
            ("getCalculator", calculator(model)?),
            ("getUser", entity(model.user.as_ref())),
            ("getCurrency", model.currency()?.into()),
            ("isHideZeroTax", model.hides_zero_tax.into()),
        ],
    ))
}
