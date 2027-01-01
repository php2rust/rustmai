//! `Reconciliation/KimaiReconciliationInvoiceStore.php`: the invoices of the
//! program.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, read_text, write};
use kimai_rs::doctrine::mapping::INVOICE;
use kimai_rs::invoice::entity::{PAID, created_at, save};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, Thrown, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::configuration::InstanceId;
use crate::evidence::Candidate;
use crate::metadata::Metadata;
use crate::money::Money;
use crate::outcome::{Outcome, Report};

/// `ReconciliationInvoice`.
pub(crate) struct Invoice {
    entity: Object,
    pub(crate) metadata: Metadata,
    pub(crate) is_paid: bool,
}

/// `findEntity($invoiceNumber)`.
fn entity(database: &RequestDatabase, number: &str) -> Result<Option<Object>, Thrown> {
    let invoices = database.manager()?.get_repository(INVOICE)?;
    run_now(invoices.find_one_by(&php_array!["invoiceNumber" => number], None))
}

/// `findByInvoiceNumber($instanceId, $invoiceNumber)`.
fn read_invoice(
    database: &RequestDatabase,
    instance: &InstanceId,
    number: &str,
) -> Result<Result<Option<Invoice>, Report>, Thrown> {
    let Some(entity) = entity(database, number)? else {
        return Ok(Ok(None));
    };
    let number = read_text(&entity, "invoiceNumber")?;
    let currency = read_text(&entity, "currency")?;
    if number.trim().is_empty() || currency.trim().is_empty() {
        return Ok(Err(Report::review(
            "Kimai invoice identity or currency is incomplete.",
        )));
    }
    let total = to_float(&read(&entity, "total")?);
    let metadata = Money::from_float(total, &currency)
        .and_then(|money| Metadata::new(instance.clone(), &number, money));
    let Some(metadata) = metadata else {
        return Ok(Err(Report::review(
            "Kimai invoice total or currency cannot be represented exactly by the connector policy.",
        )));
    };
    let is_paid = read_text(&entity, "status")? == PAID;
    Ok(Ok(Some(Invoice {
        entity,
        metadata,
        is_paid,
    })))
}

/// `findByInvoiceNumber($instanceId, $invoiceNumber)`.
pub(crate) fn find(
    database: &RequestDatabase,
    instance: &InstanceId,
    number: &str,
) -> Result<Option<Invoice>, Report> {
    read_invoice(database, instance, number).unwrap_or_else(|error| {
        tracing::warn!("the search for an invoice failed: {error}");
        Err(Report::new(
            Outcome::Retryable,
            "Kimai invoice lookup failed.",
        ))
    })
}

/// Stores the day of the charge, in the time zone of the invoice.
fn store(database: &RequestDatabase, invoice: &Object, paid_at: i64) -> Result<(), Thrown> {
    let date = DateTimeImmutable::create_from_timestamp(paid_at);
    let mut date = date.map_err(|error| thrown(&error))?;
    if let Some(created) = created_at(invoice)? {
        date = date.set_timezone(&created.get_timezone());
    }
    write(invoice, "paymentDate", DateTime::object(date))?;
    write(invoice, "status", PAID.into())?;
    save(database, invoice, None)
}

/// `markPaid($invoice, $evidence)`: false, if the invoice is already paid.
pub(crate) fn mark_paid(
    database: &RequestDatabase,
    expected: &Metadata,
    evidence: &Candidate,
) -> Result<bool, Report> {
    let conflict = |reason: &str| Err(Report::new(Outcome::Conflict, reason));
    let Some(current) = find(database, &expected.instance, &expected.number)? else {
        return Err(Report::review(
            "Kimai invoice disappeared before the paid transition could be applied.",
        ));
    };
    if current.metadata != *expected {
        return conflict(
            "Kimai invoice identity, amount, or currency changed before paid-state persistence.",
        );
    }
    if evidence.link.metadata != *expected {
        return conflict(
            "Stripe evidence no longer matches the Kimai invoice selected for persistence.",
        );
    }
    if current.is_paid {
        return Ok(false);
    }
    let Some(charge) = &evidence.charge else {
        return Err(Report::new(
            Outcome::InternalError,
            "Proven Stripe Charge evidence is missing its payment timestamp.",
        ));
    };
    store(database, &current.entity, charge.created).map_err(|error| {
        tracing::warn!("an invoice is not stored as paid: {error}");
        Report::new(Outcome::Retryable, "Kimai paid-state persistence failed.")
    })?;
    Ok(true)
}
