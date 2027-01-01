//! `Reconciliation/ReconciliationPlanner.php` and
//! `Reconciliation/ReconciliationService.php`: an invoice becomes paid only
//! when all objects at Stripe agree.

use std::collections::{BTreeMap, HashSet};

use kimai_rs::doctrine::RequestDatabase;

use crate::configuration::InstanceId;
use crate::evidence::{Candidate, ChargeState, ManagedLink, candidates, managed_links};
use crate::metadata::Metadata;
use crate::money::Money;
use crate::outcome::{Outcome, Report};
use crate::store::{self, Invoice};
use crate::stripe::Stripe;

/// What a command did, or would do without `--dry-run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    None,
    Planned,
    Done,
}

/// The line of a command for one invoice.
pub(crate) struct Item {
    pub(crate) number: String,
    pub(crate) report: Report,
    pub(crate) change: Change,
}

/// `ReconciliationPlan`.
pub(crate) enum Plan<'a> {
    /// This payment is proven.
    MarkPaid(&'a Candidate),
    Keep(Report),
}

/// The links of each invoice, in the order of the numbers.
pub(crate) fn by_number(links: Vec<ManagedLink>) -> BTreeMap<String, Vec<ManagedLink>> {
    let mut groups: BTreeMap<String, Vec<ManagedLink>> = BTreeMap::new();
    for link in links {
        let number = link.metadata.number.clone();
        groups.entry(number).or_default().push(link);
    }
    groups
}

/// `hasFinancialConflict($expected, $candidate)`.
fn has_other_amount(money: &Money, candidate: &Candidate) -> bool {
    let is_other =
        |amount: i64, currency: &str| amount != money.units || currency != money.currency;
    // Nothing received or captured is no conflict.
    let is_other_part = |amount: i64| amount > 0 && amount != money.units;
    let session = candidate.session.as_ref();
    let intent = candidate.intent.as_ref();
    let charge = candidate.charge.as_ref();
    session.is_some_and(|session| is_other(session.amount, &session.currency))
        || intent.is_some_and(|intent| {
            is_other(intent.amount, &intent.currency) || is_other_part(intent.received)
        })
        || charge.is_some_and(|charge| {
            is_other(charge.amount, &charge.currency) || is_other_part(charge.captured)
        })
}

/// `relationshipsAreConsistent($candidate)`.
fn is_connected(candidate: &Candidate) -> bool {
    let session = candidate.session.as_ref();
    let Some(intent) = &candidate.intent else {
        return session.is_none_or(|session| session.link == candidate.link.id);
    };
    let has_session = session.is_some_and(|session| {
        session.link == candidate.link.id && session.intent.as_ref() == Some(&intent.id)
    });
    let charge = candidate.charge.as_ref();
    has_session
        && charge.is_none_or(|charge| {
            intent.charge.as_ref() == Some(&charge.id) && charge.intent == intent.id
        })
}

/// `childMetadataMatches($expected, $candidate)`.
fn has_same_metadata(expected: &Metadata, candidate: &Candidate) -> bool {
    let session = candidate.session.as_ref().map(|session| &session.metadata);
    let intent = candidate.intent.as_ref().map(|intent| &intent.metadata);
    let mut known = session.into_iter().chain(intent);
    known.all(|metadata| metadata == expected)
}

/// `hasCompleteSuccessfulEvidence($expected, $candidate)`.
fn is_paid(money: &Money, candidate: &Candidate) -> bool {
    let (Some(session), Some(intent), Some(charge)) =
        (&candidate.session, &candidate.intent, &candidate.charge)
    else {
        return false;
    };
    session.status == "complete"
        && session.payment_status == "paid"
        && intent.status == "succeeded"
        && intent.received == money.units
        && charge.state == ChargeState::Captured
        && charge.captured == money.units
}

/// The first doubt about one payment.
fn doubt(expected: &Metadata, candidate: &Candidate) -> Option<Report> {
    if !has_same_metadata(expected, candidate) {
        return Some(Report::review(
            "Stripe child-object metadata is inconsistent with the Payment Link identity.",
        ));
    }
    if has_other_amount(&expected.money, candidate) {
        return Some(Report::new(
            Outcome::Conflict,
            "Stripe payment evidence conflicts with the exact Kimai invoice amount or currency.",
        ));
    }
    if !is_connected(candidate) {
        return Some(Report::review(
            "Stripe object relationships are incomplete or contradictory for automatic reconciliation.",
        ));
    }
    let charge = candidate.charge.as_ref();
    charge
        .is_some_and(|charge| charge.state == ChargeState::Contested)
        .then(|| {
            Report::review("Stripe reports a refund or dispute that requires accounting review.")
        })
}

/// `plan($kimaiPaid, $expected, $candidates)`. `is_known_paid` is the state of
/// the invoice in this program.
pub(crate) fn plan<'a>(
    is_known_paid: bool,
    expected: &Metadata,
    candidates: &'a [Candidate],
) -> Plan<'a> {
    let keep = |outcome, reason: &str| Plan::Keep(Report::new(outcome, reason));
    let is_same = |candidate: &&Candidate| {
        let metadata = &candidate.link.metadata;
        metadata.instance == expected.instance && metadata.number == expected.number
    };
    let candidates: Vec<_> = candidates.iter().filter(is_same).collect();
    if candidates.is_empty() {
        let reason = "No Stripe Payment Link matches the exact Kimai invoice identity.";
        return keep(Outcome::NoChange, reason);
    }
    let has_other_money = |candidate: &&Candidate| candidate.link.metadata.money != expected.money;
    if candidates.iter().any(has_other_money) {
        let reason =
            "A Payment Link for the same Kimai invoice has conflicting amount or currency.";
        return keep(Outcome::Conflict, reason);
    }
    let links: HashSet<_> = candidates.iter().map(|known| &known.link.id).collect();
    if links.len() > 1 {
        let reason = "Multiple Payment Links match the same exact Kimai invoice identity.";
        return keep(Outcome::Conflict, reason);
    }
    let mut doubts = candidates.iter().filter_map(|known| doubt(expected, known));
    if let Some(report) = doubts.next() {
        return Plan::Keep(report);
    }
    if is_known_paid {
        let reason = "Kimai already records the invoice as paid.";
        return keep(Outcome::NoChange, reason);
    }
    let is_paid = |candidate: &&Candidate| is_paid(&expected.money, candidate);
    let paid: Vec<_> = candidates.into_iter().filter(is_paid).collect();
    match paid.as_slice() {
        [] => keep(
            Outcome::NoChange,
            "Stripe evidence does not yet prove a complete successful captured payment.",
        ),
        [candidate] => Plan::MarkPaid(candidate),
        _ => keep(
            Outcome::ManualReviewRequired,
            "Multiple successful Stripe payments match the same Kimai invoice.",
        ),
    }
}

/// `orphanOutcome(...)`: there is no invoice for a link.
fn orphan(link: &ManagedLink, candidates: &[Candidate]) -> Report {
    match plan(false, &link.metadata, candidates) {
        Plan::MarkPaid(_) => {
            Report::review("Successful Stripe payment evidence has no matching Kimai invoice.")
        }
        Plan::Keep(report) if report.outcome == Outcome::NoChange => Report::new(
            Outcome::NoChange,
            "Connector-managed Stripe evidence has no matching Kimai invoice and proves no payment.",
        ),
        Plan::Keep(report) => report,
    }
}

/// The work of the command `kimai:stripe:reconcile`.
pub(crate) struct Service<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) stripe: &'a Stripe,
    pub(crate) instance: &'a InstanceId,
    /// `--dry-run`.
    pub(crate) is_dry: bool,
}

impl Service<'_> {
    fn settle(&self, invoice: &Invoice, candidates: &[Candidate]) -> (Report, Change) {
        let evidence = match plan(invoice.is_paid, &invoice.metadata, candidates) {
            Plan::MarkPaid(evidence) => evidence,
            Plan::Keep(report) => return (report, Change::None),
        };
        if self.is_dry {
            let reason = "Dry run: exact Stripe evidence would mark the Kimai invoice paid.";
            return (Report::new(Outcome::Success, reason), Change::Planned);
        }
        match store::mark_paid(self.database, &invoice.metadata, evidence) {
            Ok(true) => {
                let reason =
                    "Exact Stripe evidence was proven and the Kimai invoice was marked paid.";
                (Report::new(Outcome::Success, reason), Change::Done)
            }
            Ok(false) => {
                let reason = "Kimai was already paid when the idempotent transition was applied.";
                (Report::new(Outcome::NoChange, reason), Change::Planned)
            }
            Err(report) => (report, Change::Planned),
        }
    }

    fn item(&self, number: &str, links: &[ManagedLink]) -> Result<(Report, Change), Report> {
        let candidates = candidates(self.stripe, links)?;
        Ok(match store::find(self.database, self.instance, number)? {
            Some(invoice) => self.settle(&invoice, &candidates),
            None => (orphan(&links[0], &candidates), Change::None),
        })
    }

    /// `reconcile($instanceId, $dryRun)`.
    pub(crate) fn run(&self) -> Result<Vec<Item>, Report> {
        let groups = by_number(managed_links(self.stripe, self.instance)?);
        let items = groups.into_iter().map(|(number, links)| {
            let item = self.item(&number, &links);
            let (report, change) = item.unwrap_or_else(|report| (report, Change::None));
            Item {
                number,
                report,
                change,
            }
        });
        Ok(items.collect())
    }
}
