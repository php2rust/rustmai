//! `Payment/Revenue.php`: an invoice with its payments and its corrections,
//! and when the customer got money back.

use std::collections::BTreeMap;

use kimai_rs::invoice::entity::{CANCELED, NEW, PAID, PENDING};
use php2rs_compatibility_tools::value::Thrown;

use crate::correction::rest;
use crate::field::WRITE_OFF_DATE;
use crate::invoice::{Cents, Invoice};

/// `Payment`. An old one can have no day.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Payment {
    pub(crate) day: Option<String>,
    pub(crate) amount: Cents,
}

/// The sum of payments.
pub(crate) fn sum(payments: &[Payment]) -> Cents {
    payments.iter().map(|payment| payment.amount).sum()
}

/// The part of a correction that the customer got back on a day.
pub(crate) struct Refund {
    pub(crate) correction: Invoice,
    pub(crate) day: String,
    /// It is negative.
    pub(crate) amount: Cents,
}

/// What happens on a day: a payment, or a correction that is settled.
struct Entry<'a> {
    day: String,
    paid: Cents,
    correction: Option<&'a Invoice>,
}

/// `Revenue`.
pub(crate) struct Account {
    original: Invoice,
    pub(crate) payments: Vec<Payment>,
    /// The payments are all that the customer owes.
    pub(crate) is_complete: bool,
    pub(crate) refunds: Vec<Refund>,
    /// The paid corrections of a paid invoice that have no day.
    pub(crate) undated: Vec<Invoice>,
    total: Cents,
    paid: Cents,
    /// What the customer owes after all corrections.
    claim: Cents,
}

impl Account {
    pub(crate) fn new(
        original: &Invoice,
        payments: Vec<Payment>,
        corrections: &[Invoice],
    ) -> Result<Self, Thrown> {
        let total = original.total()?;
        let paid = sum(&payments);
        let mut entries = Vec::new();
        for payment in &payments {
            if let Some(day) = &payment.day {
                entries.push(Entry {
                    day: day.clone(),
                    paid: payment.amount,
                    correction: None,
                });
            }
        }
        let mut undated = Vec::new();
        for correction in corrections {
            if !correction.is(&[PAID, CANCELED])? {
                continue;
            }
            match correction.payment_day()? {
                Some(day) => entries.push(Entry {
                    day,
                    paid: 0,
                    correction: Some(correction),
                }),
                None => undated.push(correction.clone()),
            }
        }
        entries.sort_by(|one, other| {
            let key = |entry: &Entry<'_>| entry.correction.is_some();
            one.day.cmp(&other.day).then(key(one).cmp(&key(other)))
        });
        let mut account = Self {
            original: original.clone(),
            is_complete: original.is(&[PAID])? || paid >= total,
            refunds: refunds(&entries, total)?,
            claim: rest(original, corrections)?,
            payments,
            undated,
            total,
            paid,
        };
        // The customer paid only the lower amount, so nothing goes back.
        if account.refundable()? <= 0 {
            account.undated.clear();
        }
        Ok(account)
    }

    /// `getRequired()`: the sum from which the invoice is paid.
    pub(crate) fn required(&self) -> Result<Cents, Thrown> {
        // The rest of a paid invoice is written off.
        let is_short = self.paid > 0 && self.paid < self.total;
        if is_short && self.original.is(&[PAID])? {
            return Ok(self.paid);
        }
        Ok(if self.paid >= self.total || self.claim <= 0 {
            self.total
        } else {
            self.claim
        })
    }

    /// `getOpen()`.
    pub(crate) fn open(&self) -> Cents {
        if self.claim < self.total {
            (self.claim - self.paid).max(0)
        } else {
            self.total - self.paid
        }
    }

    /// `getRefundable()`: what the customer paid too much and did not get back.
    /// Nothing is owed for a canceled invoice, except for one that is written
    /// off.
    fn refundable(&self) -> Result<Cents, Thrown> {
        let is_written_off = self.original.field(WRITE_OFF_DATE)?.is_some();
        let is_canceled = self.original.is(&[CANCELED])? && !is_written_off;
        let owed = if is_canceled { 0 } else { self.claim };
        let refunded: Cents = self.refunds.iter().map(|refund| refund.amount).sum();
        Ok((self.paid - owed + refunded).max(0))
    }

    /// `getOpenCorrections($corrections)`: what goes back with a correction
    /// that is not paid, by the id of the correction.
    pub(crate) fn open_corrections(
        &self,
        corrections: &[Invoice],
    ) -> Result<BTreeMap<i64, Cents>, Thrown> {
        let mut refundable = self.refundable()?;
        let mut open = BTreeMap::new();
        for correction in corrections {
            if !correction.is(&[PENDING, NEW])? {
                continue;
            }
            let amount = refundable.min(-correction.total()?).max(0);
            refundable -= amount;
            if amount > 0 {
                open.insert(correction.id()?, -amount);
            }
        }
        Ok(open)
    }

    /// `getRefundShares($corrections)`: the part of each correction that goes
    /// back or went back to the customer.
    pub(crate) fn refund_shares(
        &self,
        corrections: &[Invoice],
    ) -> Result<BTreeMap<i64, Cents>, Thrown> {
        let mut shares = BTreeMap::new();
        for correction in corrections {
            shares.insert(correction.id()?, 0);
        }
        for refund in &self.refunds {
            *shares.entry(refund.correction.id()?).or_default() += refund.amount;
        }
        // First those without a day, then the open ones, then the others.
        let mut groups = [const { Vec::new() }; 3];
        for correction in corrections {
            if correction.is(&[PENDING, NEW])? {
                groups[1].push(correction);
            } else if correction.payment_day()?.is_some() {
                groups[2].push(correction);
            } else if correction.is(&[PAID])? {
                groups[0].push(correction);
            }
        }
        let mut refundable = self.refundable()?;
        for correction in groups.into_iter().flatten() {
            let share = shares.entry(correction.id()?).or_default();
            let amount = refundable.min(*share - correction.total()?).max(0);
            refundable -= amount;
            *share -= amount;
        }
        Ok(shares)
    }
}

/// `run($events)`: a correction gives money back from the day on which the
/// customer has paid more than the rest.
fn refunds(entries: &[Entry<'_>], total: Cents) -> Result<Vec<Refund>, Thrown> {
    let (mut received, mut corrected, mut refunded) = (0, 0, 0);
    let mut available: Vec<(&Invoice, Cents)> = Vec::new();
    let mut refunds = Vec::new();
    for entry in entries {
        received += entry.paid;
        if let Some(correction) = entry.correction {
            let value = -correction.total()?;
            corrected += value;
            available.push((correction, value));
        }
        let owed = (total - corrected).max(0);
        let mut due = received - owed - refunded;
        for (correction, rest) in &mut available {
            let part = due.min(*rest);
            if part <= 0 {
                continue;
            }
            refunds.push(Refund {
                correction: correction.clone(),
                day: entry.day.clone(),
                amount: -part,
            });
            *rest -= part;
            due -= part;
            refunded += part;
        }
    }
    Ok(refunds)
}
