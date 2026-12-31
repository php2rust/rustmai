//! `src/Entity/Invoice.php`: an invoice that is stored.

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::object::{method, register_method, void_method};

use super::Getter;
use crate::date_time_factory::modify;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{read, read_text, write};
use crate::doctrine::getters::{change_zone, visible_meta_fields};
use crate::doctrine::mapping::INVOICE;
use crate::doctrine::methods::{getter, setter};
use crate::plugin::{Kind, Moment, Subject};

/// `Invoice::STATUS_*`.
pub const NEW: &str = "new";
pub const PENDING: &str = "pending";
pub const PAID: &str = "paid";
pub const CANCELED: &str = "canceled";
/// The states of an invoice.
pub const STATES: [&str; 4] = [NEW, PENDING, PAID, CANCELED];

/// `getCreatedAt()`: the date of the invoice, in the time zone in which it
/// was made.
///
/// # Errors
///
/// The object is no invoice, or its time zone does not exist.
pub fn created_at(invoice: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    let date = read(invoice, "createdAt")?;
    if !read(invoice, "localized")?.is_truthy() {
        let zone = read_text(invoice, "timezone")?;
        if let Value::Object(date) = &date
            && !zone.is_empty()
        {
            let zone = DateTimeZone::new(&zone).map_err(|error| thrown(&error))?;
            change_zone(date, &zone);
        }
        write(invoice, "localized", Value::Bool(true))?;
    }
    Ok(date_of(&date))
}

/// `getDueDate()`: the last day to pay.
///
/// # Errors
///
/// See [`created_at`].
pub fn due_date(invoice: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    let Some(date) = created_at(invoice)? else {
        return Ok(None);
    };
    let days = to_int(&read(invoice, "dueDays")?);
    modify(&date, &format!("+ {days}days")).map(Some)
}

/// `isOverdue()`.
///
/// # Errors
///
/// See [`created_at`].
pub fn is_overdue(invoice: &Object) -> Result<bool, Thrown> {
    let Some(date) = due_date(invoice)? else {
        return Ok(false);
    };
    let status = read_text(invoice, "status")?;
    let is_closed = [PAID, CANCELED].contains(&status.as_str());
    Ok(!is_closed && date.get_timestamp() < DateTimeImmutable::now().get_timestamp())
}

/// `getSubtotal()`: the amount without the tax.
///
/// # Errors
///
/// The object is no invoice.
pub fn subtotal(invoice: &Object) -> Result<f64, Thrown> {
    let amount = |name| read(invoice, name).map(|amount| to_float(&amount));
    Ok(amount("total")? - amount("tax")?)
}

/// `changeInvoiceStatus($invoice, $status)`, without the change in the
/// database. An invoice that is open again has no date of the payment.
///
/// # Errors
///
/// The status is not known.
pub fn change_status(invoice: &Object, status: &str) -> Result<(), Thrown> {
    if !STATES.contains(&status) {
        let message = "Unknown invoice status";
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    }
    if [NEW, PENDING].contains(&status) {
        write(invoice, "paymentDate", Value::Null)?;
    }
    write(invoice, "status", status.into())
}

/// `saveInvoice($invoice, $statusBefore)`.
///
/// # Errors
///
/// What a plugin or the database reports.
pub fn save(
    database: &RequestDatabase,
    invoice: &Object,
    previous_status: Option<&str>,
) -> Result<(), Thrown> {
    let subject = Subject::new(database, Kind::Invoice, invoice);
    // A new invoice has the same two events as a changed one.
    subject.around([Moment::UpdatePre, Moment::UpdatePost], || {
        database.store(invoice)
    })?;
    match previous_status {
        Some(previous) if read_text(invoice, "status")? != previous => {
            subject.notify_status(previous)
        }
        _ => Ok(()),
    }
}

/// `setPaymentDate($paymentDate)`.
fn set_payment_date(invoice: &Object, date: &Value) -> Result<(), Thrown> {
    let date = date_of(date).map_or(Value::Null, DateTime::object);
    write(invoice, "paymentDate", date)
}

/// `setStatus($status)`.
fn set_status(invoice: &Object, status: &Value) -> Result<(), Thrown> {
    let status = crate::doctrine::entity::text(status).unwrap_or_default();
    if !STATES.contains(&status.as_str()) {
        let message = "Unknown invoice status";
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    }
    write(invoice, "status", status.into())
}

/// Declares the methods of the entity.
pub fn register() {
    let constructor = void_method(|this, _| {
        let empty = ArrayCollectionObject::new(PhpArray::new());
        write(this, "meta", Value::Object(empty))
    });
    register_method(INVOICE, "__construct", constructor);
    for (name, property) in [
        ("getId", "id"),
        ("getCustomer", "customer"),
        ("getUser", "user"),
        ("getInvoiceNumber", "invoiceNumber"),
        ("getTotal", "total"),
        ("getStatus", "status"),
        ("getDueDays", "dueDays"),
        ("getVat", "vat"),
        ("getTax", "tax"),
        ("getCurrency", "currency"),
        ("getInvoiceFilename", "invoiceFilename"),
        ("getPaymentDate", "paymentDate"),
        ("getComment", "comment"),
        ("getMetaFields", "meta"),
    ] {
        getter(INVOICE, name, property);
    }
    let dates: [(_, Getter<DateTimeImmutable>); 2] =
        [("getCreatedAt", created_at), ("getDueDate", due_date)];
    for (name, date) in dates {
        let body = method(move |this, _| Ok(date(this)?.map_or(Value::Null, DateTime::object)));
        register_method(INVOICE, name, body);
    }
    let overdue = method(|this, _| is_overdue(this).map(Value::Bool));
    register_method(INVOICE, "isOverdue", overdue);
    let amount = method(|this, _| subtotal(this).map(Value::Float));
    register_method(INVOICE, "getSubtotal", amount);
    for (name, status) in [
        ("isNew", NEW),
        ("isPending", PENDING),
        ("isPaid", PAID),
        ("isCanceled", CANCELED),
    ] {
        let body = method(move |this, _| Ok(Value::Bool(read_text(this, "status")? == status)));
        register_method(INVOICE, name, body);
    }
    let fields = method(|this, _| visible_meta_fields(this));
    register_method(INVOICE, "getVisibleMetaFields", fields);
    setter(INVOICE, "setComment", "comment");
    let set = void_method(|this, call| set_payment_date(this, &call.argument(0)));
    register_method(INVOICE, "setPaymentDate", set);
    let set = void_method(|this, call| set_status(this, &call.argument(0)));
    register_method(INVOICE, "setStatus", set);
}
