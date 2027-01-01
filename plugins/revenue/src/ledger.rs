//! `Payment/PaymentManager.php`: the payments of an invoice and its amounts.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::invoice::entity::{CANCELED, NEW, PAID, PENDING};
use php2rs_compatibility_tools::value::{Key, Thrown};
use serde::{Deserialize, Serialize};

use crate::account::{Account, Payment, sum};
use crate::field::{self, HISTORY, OPEN, WRITE_OFF, WRITE_OFF_DATE};
use crate::invoice::{Cents, DAY, Invoice, cents, date, plain};

/// The states that only the form and the page have. An invoice with payments
/// that are not complete:
pub(crate) const PARTIAL: &str = "partial";
/// The customer will not pay the rest, and there is no correction.
pub(crate) const WRITTEN_OFF: &str = "written_off";
/// `new` and `pending`, if new invoices become `pending`.
pub(crate) const UNPAID: &str = "unpaid";

/// A payment in the field [`HISTORY`].
#[derive(Serialize, Deserialize)]
struct Row {
    date: String,
    amount: String,
}

/// An error of `json_decode()` or `json_encode()`.
fn json_error(error: &serde_json::Error) -> Thrown {
    Thrown::new("JsonException", error.to_string(), 0)
}

/// `PaymentManager` and `CorrectionManager`, which need each other.
pub(crate) struct Ledger<'a> {
    pub(crate) database: &'a RequestDatabase,
    /// The language of the texts that the database keeps.
    pub(crate) language: String,
}

impl<'a> Ledger<'a> {
    pub(crate) fn new(database: &'a RequestDatabase, configuration: &SystemConfiguration) -> Self {
        let language = text(&configuration.find("defaults.user.language"));
        Self {
            database,
            language: language.unwrap_or_else(|| "en".to_owned()),
        }
    }

    /// `getOriginalEntityData($invoice)['status']`: the status in the
    /// database. "Mark as paid" changes that of the invoice before the form.
    fn stored_status(&self, invoice: &Invoice) -> Result<Option<String>, Thrown> {
        let manager = self.database.manager()?;
        let stored = manager.get_unit_of_work();
        let stored = stored.get_original_entity_data(&invoice.0);
        Ok(stored.get(&Key::from("status")).and_then(text))
    }

    fn was_paid(&self, invoice: &Invoice) -> Result<bool, Thrown> {
        Ok(self.stored_status(invoice)?.as_deref() == Some(PAID))
    }

    /// `getClaim($invoice)`: the total without the corrections.
    pub(crate) fn claim(&self, invoice: &Invoice) -> Result<Cents, Thrown> {
        crate::correction::rest(invoice, &self.corrections(invoice)?)
    }

    /// `getRefund($correction)`: what goes back with a correction. Without an
    /// original, this is all of it.
    fn refund(&self, correction: &Invoice) -> Result<Cents, Thrown> {
        let Some(original) = self.original(correction)? else {
            return correction.total();
        };
        let mut corrections = self.corrections(&original)?;
        let id = correction.id()?;
        // The database does not have a new link yet.
        let mut is_known = false;
        for known in &corrections {
            is_known |= known.id()? == id;
        }
        if !is_known {
            corrections.push(correction.clone());
        }
        let payments = payments_with(&original, &corrections)?;
        let account = Account::new(&original, payments, &corrections)?;
        let shares = account.refund_shares(&corrections)?;
        Ok(shares.get(&id).copied().unwrap_or_default())
    }

    /// `getRequired($invoice)`: the sum from which the invoice is paid.
    pub(crate) fn required(&self, invoice: &Invoice) -> Result<Cents, Thrown> {
        required_with(invoice, &self.corrections(invoice)?)
    }

    /// `calculateOpen($invoice, $paid)`.
    pub(crate) fn calculate_open(&self, invoice: &Invoice, paid: Cents) -> Result<Cents, Thrown> {
        Ok(if invoice.exact_total()? > 0.0 {
            (self.claim(invoice)? - paid).max(0)
        } else {
            invoice.total()? - paid
        })
    }

    /// `getEditablePayments($invoice)`: the rows of the form.
    pub(crate) fn editable_payments(&self, invoice: &Invoice) -> Result<Vec<Payment>, Thrown> {
        if invoice.exact_total()? <= 0.0 {
            return Ok(Vec::new());
        }
        if !invoice.is(&[PAID])? || self.was_paid(invoice)? {
            return self.payments(invoice);
        }
        // "Mark as paid": the day of today is for the rest.
        let mut payments = history(invoice)?;
        if payments.is_empty()
            && let Some(paid) = partial_amount(invoice)?
        {
            payments.push(Payment {
                day: None,
                amount: paid,
            });
        }
        let rest = self.required(invoice)? - sum(&payments);
        if rest > 0 {
            payments.push(Payment {
                day: invoice.payment_day()?,
                amount: rest,
            });
        }
        Ok(payments)
    }

    /// `getPayments($invoice)`.
    pub(crate) fn payments(&self, invoice: &Invoice) -> Result<Vec<Payment>, Thrown> {
        payments_with(invoice, &self.corrections(invoice)?)
    }

    /// `reset($invoice)`: nothing is paid.
    pub(crate) fn reset(&self, invoice: &Invoice) -> Result<(), Thrown> {
        set_history(invoice, &[])?;
        write(invoice, 0, self.calculate_open(invoice, 0)?)
    }

    /// `synchronize($invoice)`: calculates the amounts from the status and the
    /// payments. It runs before the database gets an invoice.
    pub(crate) fn synchronize(&self, invoice: &Invoice) -> Result<(), Thrown> {
        if invoice.exact_total()? < 0.0 {
            return self.synchronize_correction(invoice);
        }
        let history = history(invoice)?;
        // A new payment of all ends the write-off.
        let is_paid = invoice.is(&[PAID])?;
        if is_written_off(invoice)? && !(is_paid && history.is_empty()) {
            let paid = sum(&self.payments(invoice)?);
            let last = history.last().filter(|_| is_paid);
            invoice.set_payment_day(last.and_then(|payment| payment.day.as_deref()))?;
            write(invoice, paid, 0)?;
            let rest = (self.claim(invoice)? - paid).max(0);
            return write_amount(invoice, WRITE_OFF, rest);
        }
        set_write_off_day(invoice, None)?;
        if invoice.has_field(WRITE_OFF)? {
            invoice.set_field(&field::amount(WRITE_OFF, &invoice.currency()?), None)?;
        }
        if is_paid {
            return self.synchronize_paid(invoice, history);
        }
        if invoice.is(&[CANCELED])? {
            return write(invoice, sum(&self.payments(invoice)?), 0);
        }
        self.synchronize_open(invoice, history)
    }

    /// Only the part that goes back to the customer counts.
    fn synchronize_correction(&self, invoice: &Invoice) -> Result<(), Thrown> {
        let refund = self.refund(invoice)?;
        if !invoice.is(&[PAID, CANCELED])? {
            return write(invoice, 0, refund);
        }
        // A canceled correction with a day gave money back.
        let is_settled = invoice.is(&[PAID])? || invoice.payment_day()?.is_some();
        write(invoice, if is_settled { refund } else { 0 }, 0)
    }

    fn synchronize_paid(
        &self,
        invoice: &Invoice,
        mut payments: Vec<Payment>,
    ) -> Result<(), Thrown> {
        let (total, required) = (invoice.total()?, self.required(invoice)?);
        let day = invoice.payment_day()?;
        // The customer paid only what the corrections left. For an invoice that
        // was paid before the correction, the rest goes back.
        if payments.is_empty()
            && required < total
            && !self.was_paid(invoice)?
            && invoice.field_amount(field::PAID)? != Some(total)
            && day.is_some()
        {
            payments.push(Payment {
                day: day.clone(),
                amount: required,
            });
            set_history(invoice, &payments)?;
        }
        if payments.is_empty() {
            return write(invoice, total, 0);
        }
        let mut rest = required - sum(&payments);
        if rest > 0 && day.is_some() {
            payments.push(Payment { day, amount: rest });
            set_history(invoice, &payments)?;
            payments = history(invoice)?;
            rest = 0;
        }
        if rest <= 0 {
            let last = payments.last().and_then(|payment| payment.day.as_deref());
            invoice.set_payment_day(last)?;
        }
        write(invoice, required.max(sum(&payments)), 0)
    }

    /// An invoice that is new or pending.
    fn synchronize_open(
        &self,
        invoice: &Invoice,
        mut payments: Vec<Payment>,
    ) -> Result<(), Thrown> {
        let total = invoice.total()?;
        let was_paid = self.was_paid(invoice)?;
        if !payments.is_empty() {
            // It was paid by mistake: the last payment was wrong.
            let limit = if was_paid {
                self.required(invoice)?
            } else {
                total
            };
            while !payments.is_empty() && sum(&payments) >= limit {
                payments.pop();
            }
            set_history(invoice, &payments)?;
            invoice.set_payment_day(None)?;
            let paid = sum(&payments);
            return write(invoice, paid, self.calculate_open(invoice, paid)?);
        }
        let paid = invoice.field_amount(field::PAID)?;
        let open = invoice.field_amount(OPEN)?;
        let (Some(paid), Some(open)) = (paid, open) else {
            return self.reset(invoice);
        };
        if !was_paid && partial_amount(invoice)?.is_some() {
            return write(invoice, paid, self.calculate_open(invoice, paid)?);
        }
        if total > 0 && (open != self.calculate_open(invoice, paid)? || open <= 0) {
            return self.reset(invoice);
        }
        Ok(())
    }
}

/// `getRequired($invoice, $corrections)`.
fn required_with(invoice: &Invoice, corrections: &[Invoice]) -> Result<Cents, Thrown> {
    if invoice.exact_total()? > 0.0 {
        let claim = crate::correction::rest(invoice, corrections)?;
        if claim > 0 {
            return Ok(claim);
        }
    }
    let total = invoice.total()?;
    let received = if total > 0 {
        sum(&history(invoice)?)
    } else {
        0
    };
    Ok(if received > 0 {
        received.min(total)
    } else {
        total
    })
}

/// `getPayments($invoice, $corrections)`.
fn payments_with(invoice: &Invoice, corrections: &[Invoice]) -> Result<Vec<Payment>, Thrown> {
    if invoice.is(&[NEW])? {
        return Ok(Vec::new());
    }
    let mut payments = history(invoice)?;
    // The customer did not pay the rest that is written off.
    if !payments.is_empty() && is_written_off(invoice)? {
        return Ok(payments);
    }
    let at_once = |amount| {
        let day = invoice.payment_day()?;
        Ok::<_, Thrown>(Payment { day, amount })
    };
    if invoice.is(&[PAID])? {
        if payments.is_empty() {
            return Ok(vec![at_once(invoice.total()?)?]);
        }
        let received = sum(&payments);
        if received < invoice.total()? {
            let rest = required_with(invoice, corrections)? - received;
            if rest > 0 {
                payments.push(at_once(rest)?);
            }
        }
        return Ok(payments);
    }
    if !payments.is_empty() {
        return Ok(payments);
    }
    if let Some(paid) = partial_amount(invoice)? {
        return Ok(vec![at_once(paid)?]);
    }
    // The customer paid before the cancellation if there is a day or an
    // amount.
    if invoice.is(&[CANCELED])?
        && !is_written_off(invoice)?
        && invoice.exact_total()? > 0.0
        && (invoice.payment_day()?.is_some()
            || invoice
                .field_amount(field::PAID)?
                .is_some_and(|paid| paid > 0))
    {
        return Ok(vec![at_once(invoice.total()?)?]);
    }
    Ok(Vec::new())
}

/// `isPartiallyPaid($invoice)`.
pub(crate) fn is_partial(invoice: &Invoice) -> Result<bool, Thrown> {
    Ok(invoice.is(&[PENDING])? && partial_amount(invoice)?.is_some())
}

/// `hasPartialAmount($invoice)`: the paid amount, if it is not all.
fn partial_amount(invoice: &Invoice) -> Result<Option<Cents>, Thrown> {
    let (paid, total) = (invoice.field_amount(field::PAID)?, invoice.total()?);
    Ok(paid.filter(|paid| *paid > 0 && *paid < total))
}

/// `isWrittenOff($invoice)`.
pub(crate) fn is_written_off(invoice: &Invoice) -> Result<bool, Thrown> {
    Ok(invoice.is(&[CANCELED, PAID])? && invoice.field(WRITE_OFF_DATE)?.is_some())
}

/// `getFormStatus($invoice)`.
pub(crate) fn form_status(invoice: &Invoice) -> Result<String, Thrown> {
    if is_written_off(invoice)? {
        return Ok(WRITTEN_OFF.to_owned());
    }
    if is_partial(invoice)? {
        return Ok(PARTIAL.to_owned());
    }
    invoice.status()
}

/// `setWriteOffDate($invoice, $date)`.
pub(crate) fn set_write_off_day(invoice: &Invoice, day: Option<&str>) -> Result<(), Thrown> {
    if day.is_none() && !invoice.has_field(WRITE_OFF_DATE)? {
        return Ok(());
    }
    invoice.set_field(&field::hidden(WRITE_OFF_DATE), day)
}

/// `getHistory($invoice)`: the stored payments by day. An invoice that was paid
/// at once has none.
pub(crate) fn history(invoice: &Invoice) -> Result<Vec<Payment>, Thrown> {
    let Some(text) = invoice.field(HISTORY)? else {
        return Ok(Vec::new());
    };
    let rows: Vec<Row> = serde_json::from_str(&text).map_err(|error| json_error(&error))?;
    let payments = rows.iter().map(|row| {
        Ok(Payment {
            day: Some(date(&row.date)?.format(DAY)),
            amount: cents(row.amount.parse().unwrap_or_default()),
        })
    });
    payments.collect()
}

/// `setHistory($invoice, $payments)`.
pub(crate) fn set_history(invoice: &Invoice, payments: &[Payment]) -> Result<(), Thrown> {
    if payments.is_empty() && !invoice.has_field(HISTORY)? {
        return Ok(());
    }
    let mut rows = Vec::new();
    for payment in payments {
        let Some(date) = payment.day.clone() else {
            let message = "A payment needs a date";
            return Err(Thrown::new("InvalidArgumentException", message, 0));
        };
        rows.push(Row {
            date,
            amount: plain(payment.amount),
        });
    }
    rows.sort_by(|one, other| one.date.cmp(&other.date));
    let text = (!rows.is_empty()).then(|| serde_json::to_string(&rows));
    let text = text.transpose().map_err(|error| json_error(&error))?;
    invoice.set_field(&field::hidden(HISTORY), text.as_deref())
}

fn write(invoice: &Invoice, paid: Cents, open: Cents) -> Result<(), Thrown> {
    write_amount(invoice, field::PAID, paid)?;
    write_amount(invoice, OPEN, open)
}

fn write_amount(invoice: &Invoice, name: &'static str, value: Cents) -> Result<(), Thrown> {
    let field = field::amount(name, &invoice.currency()?);
    invoice.set_field(&field, Some(&plain(value)))
}
