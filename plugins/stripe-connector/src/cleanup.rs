//! `Cleanup`: switches a link off when its invoice was never stored, for
//! example because the document had an error, and nobody paid.

use kimai_rs::doctrine::RequestDatabase;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::php_array;

use crate::configuration::InstanceId;
use crate::evidence::{Candidate, ManagedLink, Payload, candidates, managed_links};
use crate::metadata::Metadata;
use crate::outcome::{Outcome, Report};
use crate::payment_link::KIND;
use crate::reconciliation::{Change, Plan, by_number, plan as reconciliation_plan};
use crate::store;
use crate::stripe::{Failure, Stripe};

const SECONDS_PER_DAY: i64 = 86_400;
/// The states of a payment that has no money.
const UNPAID: [&str; 2] = ["canceled", "requires_payment_method"];

/// The line of the command for one invoice.
pub(crate) struct Item {
    pub(crate) number: String,
    /// The link, if there is only one.
    pub(crate) link: Option<String>,
    pub(crate) report: Report,
    pub(crate) change: Change,
}

fn no_change(reason: &str) -> Report {
    Report::new(Outcome::NoChange, reason)
}

/// The id of the link, if there is only one.
fn only(links: &[ManagedLink]) -> Option<String> {
    match links {
        [link] => Some(link.id.clone()),
        _ => None,
    }
}

/// `isConclusiveUnpaidEvidence($expected, $candidate)`.
fn is_unpaid(expected: &Metadata, candidate: &Candidate) -> bool {
    if candidate.link.metadata != *expected {
        return false;
    }
    let Some(session) = &candidate.session else {
        return candidate.intent.is_none() && candidate.charge.is_none();
    };
    let money = &expected.money;
    let is_expired = session.metadata == *expected
        && session.link == candidate.link.id
        && session.amount == money.units
        && session.currency == money.currency
        && session.status == "expired"
        && session.payment_status == "unpaid";
    is_expired
        && candidate.charge.is_none()
        && candidate.intent.as_ref().is_none_or(|intent| {
            intent.metadata == *expected
                && intent.amount == money.units
                && intent.currency == money.currency
                && intent.received == 0
                && intent.charge.is_none()
                && UNPAID.contains(&intent.status.as_str())
        })
}

/// `deactivatePaymentLink($expected)`: false, if the link is already off.
fn deactivate(stripe: &Stripe, expected: &ManagedLink) -> Result<bool, Report> {
    let refused = |failure: Failure| {
        failure.report(
            "Stripe Payment Link deactivation failed.",
            "Stripe cleanup returned an unusable SDK response.",
        )
    };
    let internal = |reason: &str| Err(Report::new(Outcome::InternalError, reason));
    let conflict = |reason: &str| Err(Report::new(Outcome::Conflict, reason));
    let Some(created) = expected.created else {
        return Err(Report::review(
            "Cleanup cannot mutate a Payment Link without proven creation-time evidence.",
        ));
    };
    let data = stripe.get(KIND, &expected.id).map_err(refused)?;
    let current = Payload {
        data: &data,
        kind: "Payment Link",
    };
    if current.text("id")? != expected.id {
        return internal("Stripe returned a different Payment Link than the cleanup target.");
    }
    let metadata = data.get("metadata");
    let metadata = metadata.filter(|values| values.is_object() || values.is_array());
    let missing = || Report::review("Stripe Payment Link metadata is missing or malformed.");
    let metadata = current.parse_metadata(metadata.ok_or_else(missing)?)?;
    if metadata != expected.metadata {
        return conflict("Stripe Payment Link metadata changed before cleanup deactivation.");
    }
    if current.number("created")? != created {
        return conflict(
            "Stripe Payment Link creation evidence changed before cleanup deactivation.",
        );
    }
    if !current.flag("active")? {
        return Ok(false);
    }
    let data = stripe.update(KIND, &expected.id, php_array!["active" => "false"]);
    let data = data.map_err(refused)?;
    let updated = Payload {
        data: &data,
        kind: "Payment Link",
    };
    if updated.text("id")? != expected.id {
        return internal("Stripe cleanup response did not identify the requested Payment Link.");
    }
    if updated.flag("active")? {
        return internal("Stripe cleanup response did not confirm Payment Link deactivation.");
    }
    Ok(true)
}

/// The work of the command `kimai:stripe:cleanup`.
pub(crate) struct Service<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) stripe: &'a Stripe,
    pub(crate) instance: &'a InstanceId,
    pub(crate) grace_days: i64,
    /// `--dry-run`.
    pub(crate) is_dry: bool,
}

impl Service<'_> {
    /// `CleanupPlanner::plan()` for links without an invoice: nothing, if the
    /// link can go.
    fn objection(&self, links: &[ManagedLink], now: i64) -> Result<Option<Report>, Report> {
        let candidates = candidates(self.stripe, links)?;
        let [link, others @ ..] = links else {
            return Ok(None);
        };
        let expected = &link.metadata;
        match reconciliation_plan(false, expected, &candidates) {
            Plan::MarkPaid(_) => {
                return Ok(Some(Report::review(
                    "Successful Stripe payment evidence has no matching Kimai invoice; retain the paid orphan.",
                )));
            }
            Plan::Keep(report) if report.outcome != Outcome::NoChange => return Ok(Some(report)),
            Plan::Keep(_) => {}
        }
        if !others.is_empty() {
            return Ok(Some(Report::new(
                Outcome::Conflict,
                "Multiple connector-managed Payment Links represent the same Kimai invoice number.",
            )));
        }
        if !candidates.iter().all(|known| is_unpaid(expected, known)) {
            return Ok(Some(Report::review(
                "Stripe payment state is not conclusively unpaid enough for automatic orphan cleanup.",
            )));
        }
        let Some(created) = link.created else {
            return Ok(Some(Report::review(
                "Stripe Payment Link creation time is unavailable; cleanup age cannot be proven.",
            )));
        };
        if created > now {
            return Ok(Some(Report::review(
                "Stripe Payment Link creation time is in the future relative to the cleanup clock.",
            )));
        }
        Ok(match link.is_active {
            None => Some(Report::review(
                "Stripe Payment Link active state is unavailable; deactivation state cannot be proven.",
            )),
            Some(false) => Some(no_change(
                "The proven unpaid orphan Payment Link is already inactive.",
            )),
            Some(true) if now - created < self.grace_days * SECONDS_PER_DAY => Some(no_change(
                "The proven unpaid orphan is still inside the configured cleanup grace period.",
            )),
            Some(true) => None,
        })
    }

    /// The last look at Stripe, and then the change. The first value is the
    /// link of the line.
    fn switch_off(
        &self,
        number: &str,
        link: Option<String>,
        now: i64,
    ) -> (Option<String>, Report, Change) {
        let links = managed_links(self.stripe, self.instance);
        let links = links.map(|links| by_number(links).remove(number));
        let links = match links {
            Ok(Some(links)) => links,
            Ok(None) => {
                let reason = "Managed Payment Link evidence changed before cleanup; no Stripe mutation was attempted.";
                return (link, no_change(reason), Change::None);
            }
            Err(report) => return (link, report, Change::Planned),
        };
        match self.objection(&links, now) {
            Ok(None) => {}
            Ok(Some(report)) => {
                let reason = &report.reason;
                let reason = format!("Cleanup revalidation retained the Payment Link: {reason}");
                let report = Report::new(report.outcome, reason);
                return (only(&links), report, Change::None);
            }
            Err(report) => return (link, report, Change::Planned),
        }
        let link = only(&links);
        match deactivate(self.stripe, &links[0]) {
            Ok(true) => {
                let reason = "The proven stale unpaid orphan Payment Link was deactivated.";
                (link, Report::new(Outcome::Success, reason), Change::Done)
            }
            Ok(false) => {
                let reason = "The Payment Link was already inactive at final Stripe revalidation.";
                (link, no_change(reason), Change::Planned)
            }
            Err(report) => (link, report, Change::Planned),
        }
    }

    fn item(&self, number: &str, links: &[ManagedLink], now: i64) -> Item {
        let link = only(links);
        let item = |link, report, change| Item {
            number: number.to_owned(),
            link,
            report,
            change,
        };
        let find = || store::find(self.database, self.instance, number);
        match find() {
            Ok(None) => {}
            Ok(Some(_)) => {
                let reason = "A matching Kimai invoice exists; cleanup retained the Payment Link.";
                return item(link, no_change(reason), Change::None);
            }
            Err(report) => return item(link, report, Change::None),
        }
        match self.objection(links, now) {
            Ok(None) => {}
            Ok(Some(report)) | Err(report) => return item(link, report, Change::None),
        }
        if self.is_dry {
            let reason =
                "Dry run: the proven stale unpaid orphan Payment Link would be deactivated.";
            return item(link, Report::new(Outcome::Success, reason), Change::Planned);
        }
        match find() {
            Ok(None) => {}
            Ok(Some(_)) => {
                let reason = "Kimai acquired a matching invoice before cleanup; the Payment Link was retained.";
                return item(link, no_change(reason), Change::None);
            }
            Err(report) => return item(link, report, Change::Planned),
        }
        let (link, report, change) = self.switch_off(number, link, now);
        item(link, report, change)
    }

    /// `cleanup($instanceId, $graceDays, $dryRun)`.
    pub(crate) fn run(&self) -> Result<Vec<Item>, Report> {
        let now = DateTimeImmutable::now().get_timestamp();
        let groups = by_number(managed_links(self.stripe, self.instance)?);
        let items = groups.into_iter();
        Ok(items
            .map(|(number, links)| self.item(&number, &links, now))
            .collect())
    }
}
