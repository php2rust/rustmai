//! `Payment/CorrectionManager.php`: an invoice with a negative total corrects
//! another one.

use std::collections::BTreeMap;

use kimai_rs::doctrine::entity::read;
use kimai_rs::doctrine::mapping::INVOICE;
use kimai_rs::invoice::entity::{CANCELED, NEW, PAID, PENDING, change_status, save};
use kimai_rs::own_field;
use kimai_rs::repository::{list, objects};
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{Key, Thrown, Value, numeric, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::account::sum;
use crate::field::{self, CREDIT, FORMER_ORIGINAL, ORIGINAL};
use crate::invoice::{Cents, Invoice, cents};
use crate::ledger::{Ledger, history, is_written_off, set_history, set_write_off_day};

/// The corrections by the id of the original.
pub(crate) type Links = BTreeMap<i64, Vec<Invoice>>;

/// `isCorrection($invoice)`.
pub(crate) fn is_correction(invoice: &Invoice) -> Result<bool, Thrown> {
    Ok(invoice.total()? < 0)
}

/// `isCredit($invoice)`.
pub(crate) fn is_credit(invoice: &Invoice) -> Result<bool, Thrown> {
    Ok(is_correction(invoice)? && invoice.field(CREDIT)?.as_deref() == Some("1"))
}

/// `getOriginalId($correction)`.
pub(crate) fn original_id(correction: &Invoice) -> Result<Option<i64>, Thrown> {
    let id = correction.field(ORIGINAL)?;
    let id = id.filter(|id| numeric::is_numeric(id.as_bytes()));
    Ok(id.and_then(|id| id.parse().ok()))
}

/// `getRest($original, $corrections)`: the total without the corrections. Many
/// corrections can have a difference of some cents, because each one has its
/// own rounded tax.
pub(crate) fn rest(original: &Invoice, corrections: &[Invoice]) -> Result<Cents, Thrown> {
    let mut rest = original.exact_total()?;
    for correction in corrections {
        rest += correction.exact_total()?;
    }
    let rest = cents(rest);
    let tolerance = i64::try_from(corrections.len().saturating_sub(1)).unwrap_or(Cents::MAX);
    Ok(if rest > tolerance { rest } else { 0 })
}

/// Changes a field, if the invoice has it or if there is a value.
fn write(
    invoice: &Invoice,
    field: &own_field::OwnField,
    value: Option<&str>,
) -> Result<(), Thrown> {
    if value.is_none() && !invoice.has_field(field.name)? {
        return Ok(());
    }
    invoice.set_field(field, value)
}

/// A new link of a correction, with the former original.
struct Change {
    former: Option<i64>,
}

/// The change that [`Ledger::set_original`] left in the field, one time.
fn take_change(correction: &Invoice) -> Result<Option<Change>, Thrown> {
    let Some(stored) = own_field::field(&correction.0, ORIGINAL)? else {
        return Ok(None);
    };
    let options = read(&stored, "options")?;
    let options = options.as_array();
    let former = options.and_then(|options| options.get(&Key::from(FORMER_ORIGINAL)).cloned());
    let Some(former) = former else {
        return Ok(None);
    };
    own_field::add(&correction.0, &field::hidden(ORIGINAL))?;
    let former = match former {
        Value::Int(id) => Some(id),
        _ => None,
    };
    Ok(Some(Change { former }))
}

impl Ledger<'_> {
    /// `changeInvoiceStatus($invoice, $status)`.
    pub(crate) fn change(&self, invoice: &Invoice, status: &str) -> Result<(), Thrown> {
        let before = invoice.status()?;
        change_status(&invoice.0, status)?;
        save(self.database, &invoice.0, Some(&before))
    }

    fn find(&self, id: i64) -> Result<Option<Invoice>, Thrown> {
        let found = run_now(self.database.manager()?.find(INVOICE, Value::Int(id)))?;
        Ok(found.map(Invoice))
    }

    /// `findOriginal($correction)`.
    pub(crate) fn original(&self, correction: &Invoice) -> Result<Option<Invoice>, Thrown> {
        original_id(correction)?.map_or(Ok(None), |id| self.find(id))
    }

    /// `findCorrections($originalId)`.
    pub(crate) fn corrections(&self, original: &Invoice) -> Result<Vec<Invoice>, Thrown> {
        let id = original.id()?;
        if id == 0 {
            return Ok(Vec::new());
        }
        self.corrections_of(id)
    }

    fn corrections_of(&self, id: i64) -> Result<Vec<Invoice>, Thrown> {
        Ok(self.links(Some(id))?.remove(&id).unwrap_or_default())
    }

    /// `findLinks($originalId)`: the corrections whose original exists.
    pub(crate) fn links(&self, original: Option<i64>) -> Result<Links, Thrown> {
        let manager = self.database.manager()?;
        let mut builder = manager.create_query_builder();
        builder
            .select(vec!["i".into(), "m".into()])?
            .from(INVOICE, "i", None)?
            .left_join("i.meta", "m", None, None, None)?
            .join("i.meta", "link", None, None, None)?
            .and_where(vec!["link.name = :name".into()])?
            .and_where(vec!["link.value IS NOT NULL".into()])?
            .set_parameter("name", ORIGINAL, None)
            .order_by("i.id", None)?;
        if let Some(original) = original {
            builder
                .and_where(vec!["link.value = :original".into()])?
                .set_parameter("original", original.to_string(), None);
        }
        let mut links = Links::new();
        for correction in objects(&builder)?.into_iter().map(Invoice) {
            if let Some(id) = original_id(&correction)? {
                links.entry(id).or_default().push(correction);
            }
        }
        if links.is_empty() {
            return Ok(links);
        }
        let ids: Vec<_> = links.keys().copied().collect();
        let mut builder = manager.create_query_builder();
        builder
            .select(vec!["i".into()])?
            .from(INVOICE, "i", None)?
            .and_where(vec!["i.id IN (:ids)".into()])?
            .set_parameter("ids", list(&ids), None);
        let mut existing = Vec::new();
        for original in objects(&builder)?.into_iter().map(Invoice) {
            existing.push(original.id()?);
        }
        links.retain(|id, _| existing.contains(id));
        Ok(links)
    }

    /// `findPossibleOriginals($correction)`: the invoices of the same customer
    /// in the same currency, the newest first.
    pub(crate) fn possible_originals(&self, correction: &Invoice) -> Result<Vec<Invoice>, Thrown> {
        let mut builder = self.database.manager()?.create_query_builder();
        builder
            .select(vec!["i".into(), "m".into()])?
            .from(INVOICE, "i", None)?
            .left_join("i.meta", "m", None, None, None)?
            .and_where(vec!["i.customer = :customer".into()])?
            .and_where(vec!["i.currency = :currency".into()])?
            .and_where(vec!["i.total > 0".into()])?
            .set_parameter("customer", read(&correction.0, "customer")?, None)
            .set_parameter("currency", correction.currency()?, None)
            .order_by("i.createdAt", Some("DESC".into()))?
            .add_order_by("i.id", Some("DESC".into()))?;
        Ok(objects(&builder)?.into_iter().map(Invoice).collect())
    }

    /// `translate($key, $number)`: a text that is the same for all users.
    fn text(&self, key: &str, number: &str) -> Result<String, Thrown> {
        let translator = RequestTranslator::new(self.language.clone());
        let number = php_array!["%number%" => number];
        let text = translator.trans(Some(key.as_bytes()), &number, Some("messages"), None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    /// `updateRefunds($invoice, $payments)`: what goes back with a correction
    /// depends on the original and on all its corrections.
    pub(crate) fn update_refunds(&self, invoice: &Invoice) -> Result<(), Thrown> {
        let id = if is_correction(invoice)? {
            original_id(invoice)?
        } else {
            Some(invoice.id()?)
        };
        let Some(id) = id else {
            return Ok(());
        };
        for correction in self.corrections_of(id)? {
            let amounts = || {
                let paid = correction.field_amount(field::PAID)?;
                Ok::<_, Thrown>((paid, correction.field_amount(field::OPEN)?))
            };
            let before = amounts()?;
            self.synchronize(&correction)?;
            if before != amounts()? {
                self.database.store(&correction.0)?;
            }
        }
        Ok(())
    }

    /// `setCredit($invoice, $isCredit)`.
    pub(crate) fn set_credit(&self, invoice: &Invoice, is_new: bool) -> Result<(), Thrown> {
        if is_credit(invoice)? == is_new {
            return Ok(());
        }
        let note = is_new.then(|| self.text("invoice_payment.credit_badge", ""));
        write(invoice, &field::hidden(CREDIT), is_new.then_some("1"))?;
        write(invoice, &field::note(true), note.transpose()?.as_deref())
    }

    /// `setOriginal($correction, $original)`. The original changes after the
    /// database has the correction.
    pub(crate) fn set_original(
        &self,
        correction: &Invoice,
        original: Option<&Invoice>,
    ) -> Result<(), Thrown> {
        let old = original_id(correction)?;
        let new = original.map(Invoice::id).transpose()?;
        if old == new {
            return Ok(());
        }
        let note = original
            .map(|original| self.text("invoice_payment.note.corrects", &original.number()?));
        let id = new.map(|id| id.to_string());
        write(correction, &field::original(old), id.as_deref())?;
        write(correction, &field::note(true), note.transpose()?.as_deref())
    }

    /// `applyChanges($correction)`: the former and the new original get their
    /// notes and their amounts.
    pub(crate) fn apply_changes(&self, correction: &Invoice) -> Result<(), Thrown> {
        let Some(Change { former }) = take_change(correction)? else {
            return Ok(());
        };
        let refreshed = |id: Option<i64>| id.map_or(Ok(None), |id| self.refresh_original(id));
        if let Some(original) = refreshed(former)? {
            self.update_original(&original)?;
        }
        let Some(original) = refreshed(original_id(correction)?)? else {
            return Ok(());
        };
        let corrections = self.corrections(&original)?;
        if rest(&original, &corrections)? <= 0 {
            return self.settle(&original, &corrections);
        }
        self.update_original(&original)?;
        if correction.is(&[NEW])? && sum(&self.payments(&original)?) > 0 {
            self.change(correction, PENDING)?;
        }
        Ok(())
    }

    /// `settle($original, $corrections)`: nothing is left of the original. If
    /// the customer paid something, it is paid, and the correction is pending
    /// until the money goes back. Else both are canceled.
    fn settle(&self, original: &Invoice, corrections: &[Invoice]) -> Result<(), Thrown> {
        let received = self.payments(original)?;
        let has_payments = sum(&received) > 0;
        if !original.is(&[CANCELED])? || is_written_off(original)? {
            let mut status = if has_payments { PAID } else { CANCELED };
            if has_payments && !original.is(&[PAID])? && history(original)?.is_empty() {
                // The list cannot have an old payment without a day.
                if received
                    .first()
                    .is_some_and(|payment| payment.day.is_some())
                {
                    set_history(original, &received)?;
                } else {
                    status = CANCELED;
                }
            }
            set_write_off_day(original, None)?;
            self.change(original, status)?;
        }
        for correction in corrections {
            if !has_payments && correction.is(&[NEW, PENDING])? {
                self.change(correction, CANCELED)?;
            } else if has_payments && correction.is(&[NEW])? {
                self.change(correction, PENDING)?;
            }
        }
        Ok(())
    }

    /// `updateOriginal($original)`: a correction lowers what the customer owes.
    /// The payments can be enough then, or not enough without the link.
    fn update_original(&self, original: &Invoice) -> Result<(), Thrown> {
        let mut status = original.status()?;
        let claim = self.claim(original)?;
        let received = sum(&history(original)?);
        if is_written_off(original)? {
            if claim <= 0 {
                set_write_off_day(original, None)?;
                CANCELED.clone_into(&mut status);
            } else if received > 0 && received >= claim {
                set_write_off_day(original, None)?;
                PAID.clone_into(&mut status);
            }
        } else if status == CANCELED {
            return Ok(());
        } else if status == PAID && received > 0 && received < claim {
            PENDING.clone_into(&mut status);
        } else if status == PENDING && claim > 0 && received >= claim {
            PAID.clone_into(&mut status);
        }
        // This also calculates the amounts.
        self.change(original, &status)
    }

    /// `removeLinks($invoice)`, before the invoice is deleted.
    pub(crate) fn remove_links(&self, invoice: &Invoice) -> Result<(), Thrown> {
        let id = invoice.id()?;
        if let Some(original) = original_id(invoice)? {
            write(invoice, &field::hidden(ORIGINAL), None)?;
            self.database.store(&invoice.0)?;
            if let Some(original) = self.refresh_original(original)? {
                self.update_original(&original)?;
                self.update_refunds(&original)?;
            }
        }
        for correction in self.corrections_of(id)? {
            write(&correction, &field::hidden(ORIGINAL), None)?;
            write(&correction, &field::note(true), None)?;
            self.synchronize(&correction)?;
            self.database.store(&correction.0)?;
        }
        Ok(())
    }

    /// `refreshOriginal($id)`: the note with the numbers of the corrections.
    fn refresh_original(&self, id: i64) -> Result<Option<Invoice>, Thrown> {
        let Some(original) = self.find(id)? else {
            return Ok(None);
        };
        let corrections = self.corrections_of(id)?;
        let numbers = corrections.iter().map(Invoice::number);
        let numbers = numbers.collect::<Result<Vec<_>, _>>()?.join(", ");
        let note = (!corrections.is_empty())
            .then(|| self.text("invoice_payment.note.corrected_by", &numbers));
        write(&original, &field::note(true), note.transpose()?.as_deref())?;
        self.database.store(&original.0)?;
        Ok(Some(original))
    }
}
