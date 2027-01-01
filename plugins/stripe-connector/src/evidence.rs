//! `Reconciliation/StripeReconciliationGateway.php`: what Stripe says about
//! the links of this installation and their payments.

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use serde_json::Value;

use crate::configuration::{InstanceId, SPACES};
use crate::metadata::{Metadata, instance_of, is_ours};
use crate::outcome::Report;
use crate::payment_link::KIND as PAYMENT_LINKS;
use crate::stripe::{Failure, Stripe};

const SESSIONS: &str = "checkout/sessions";
const INTENTS: &str = "payment_intents";
const CHARGES: &str = "charges";

const MALFORMED: &str = "Stripe reconciliation evidence is malformed.";
const MALFORMED_LINK: &str = "Connector-managed Payment Link evidence is malformed.";

/// `ManagedPaymentLinkEvidence`: a link that this plugin made.
#[derive(Debug, Clone)]
pub(crate) struct ManagedLink {
    pub(crate) id: String,
    pub(crate) metadata: Metadata,
    /// A time in seconds.
    pub(crate) created: Option<i64>,
    pub(crate) is_active: Option<bool>,
}

/// `CheckoutSessionEvidence`: a customer opened the link.
#[derive(Debug)]
pub(crate) struct Session {
    pub(crate) status: String,
    pub(crate) payment_status: String,
    pub(crate) amount: i64,
    pub(crate) currency: String,
    pub(crate) link: String,
    pub(crate) intent: Option<String>,
    pub(crate) metadata: Metadata,
}

/// `PaymentIntentEvidence`.
#[derive(Debug)]
pub(crate) struct Intent {
    pub(crate) id: String,
    pub(crate) status: String,
    pub(crate) amount: i64,
    pub(crate) received: i64,
    pub(crate) currency: String,
    pub(crate) charge: Option<String>,
    pub(crate) metadata: Metadata,
}

/// What happened with the money of a charge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChargeState {
    /// Paid and captured.
    Captured,
    /// Not paid, or not captured.
    Open,
    /// A refund or a dispute.
    Contested,
}

/// `ChargeEvidence`.
#[derive(Debug)]
pub(crate) struct Charge {
    pub(crate) id: String,
    pub(crate) state: ChargeState,
    pub(crate) amount: i64,
    pub(crate) captured: i64,
    pub(crate) currency: String,
    pub(crate) intent: String,
    /// A time in seconds.
    pub(crate) created: i64,
}

/// `ReconciliationCandidate`: a link with one possible payment.
#[derive(Debug)]
pub(crate) struct Candidate {
    pub(crate) link: ManagedLink,
    pub(crate) session: Option<Session>,
    pub(crate) intent: Option<Intent>,
    pub(crate) charge: Option<Charge>,
}

/// An object of the API, and the name of its kind for the texts.
#[derive(Clone, Copy)]
pub(crate) struct Payload<'a> {
    pub(crate) data: &'a Value,
    pub(crate) kind: &'static str,
}

/// A text that is not blank.
fn filled(value: &Value) -> Option<&str> {
    let text = value.as_str()?;
    (!text.trim_matches(SPACES).is_empty()).then_some(text)
}

/// `objectId($value)`: an id, or the object itself.
fn object_id(value: &Value) -> Option<&str> {
    filled(value).or_else(|| filled(value.get("id")?))
}

impl Payload<'_> {
    fn missing(self, field: &str) -> Report {
        let kind = self.kind;
        Report::review(format!("{kind} field \"{field}\" is missing or malformed."))
    }

    fn get<'a, T>(&'a self, field: &str, read: fn(&'a Value) -> Option<T>) -> Result<T, Report> {
        let value = self.data.get(field).and_then(read);
        value.ok_or_else(|| self.missing(field))
    }

    pub(crate) fn text(&self, field: &str) -> Result<String, Report> {
        self.get(field, filled).map(str::to_owned)
    }

    pub(crate) fn number(&self, field: &str) -> Result<i64, Report> {
        self.get(field, Value::as_i64)
    }

    pub(crate) fn flag(&self, field: &str) -> Result<bool, Report> {
        self.get(field, Value::as_bool)
    }

    /// A value that can be missing, but that has no other type.
    fn optional<T>(&self, field: &str, read: fn(&Value) -> Option<T>) -> Result<Option<T>, Report> {
        let Some(value) = self.data.get(field) else {
            return Ok(None);
        };
        let kind = self.kind;
        let malformed = || Report::review(format!("{kind} field \"{field}\" is malformed."));
        read(value).ok_or_else(malformed).map(Some)
    }

    fn no_id(&self, field: &str) -> Report {
        let kind = self.kind;
        Report::review(format!("{kind} field \"{field}\" has no usable object ID."))
    }

    fn id(&self, field: &str) -> Result<String, Report> {
        let id = self.data.get(field).and_then(object_id);
        id.map(str::to_owned).ok_or_else(|| self.no_id(field))
    }

    fn optional_id(&self, field: &str) -> Result<Option<String>, Report> {
        match self.data.get(field) {
            None | Some(Value::Null) => Ok(None),
            Some(_) => self.id(field).map(Some),
        }
    }

    /// The metadata of a link, which has other texts for its errors.
    pub(crate) fn parse_metadata(&self, metadata: &Value) -> Result<Metadata, Report> {
        let kind = self.kind;
        let invalid = || Report::review(format!("{kind} connector metadata is invalid."));
        Metadata::parse(metadata).ok_or_else(invalid)
    }

    fn metadata(&self) -> Result<Metadata, Report> {
        let metadata = self.data.get("metadata");
        let metadata = metadata.filter(|values| values.is_object() || values.is_array());
        let kind = self.kind;
        let missing = || Report::review(format!("{kind} metadata is missing or malformed."));
        self.parse_metadata(metadata.ok_or_else(missing)?)
    }

    fn session(&self) -> Result<Session, Report> {
        self.text("id")?;
        let session = Session {
            status: self.text("status")?,
            payment_status: self.text("payment_status")?,
            amount: self.number("amount_total")?,
            currency: self.text("currency")?,
            link: self.id("payment_link")?,
            intent: self.optional_id("payment_intent")?,
            metadata: self.metadata()?,
        };
        positive([session.amount])?;
        Ok(session)
    }

    fn intent(&self) -> Result<Intent, Report> {
        let intent = Intent {
            id: self.text("id")?,
            status: self.text("status")?,
            amount: self.number("amount")?,
            received: self.number("amount_received")?,
            currency: self.text("currency")?,
            charge: self.optional_id("latest_charge")?,
            metadata: self.metadata()?,
        };
        positive([intent.amount, intent.received])?;
        Ok(intent)
    }

    fn charge(&self) -> Result<Charge, Report> {
        let id = self.text("id")?;
        let is_paid = self.flag("paid")?;
        let is_captured = self.flag("captured")?;
        let is_refunded = self.flag("refunded")?;
        let is_disputed = self.flag("disputed")?;
        let amount = self.number("amount")?;
        let captured = self.number("amount_captured")?;
        let refunded = self.number("amount_refunded")?;
        let charge = Charge {
            id,
            state: if is_refunded || is_disputed || refunded > 0 {
                ChargeState::Contested
            } else if is_paid && is_captured {
                ChargeState::Captured
            } else {
                ChargeState::Open
            },
            amount,
            captured,
            currency: self.text("currency")?,
            intent: self.id("payment_intent")?,
            created: self.number("created")?,
        };
        positive([amount, captured, refunded, charge.created - 1])?;
        Ok(charge)
    }
}

/// The amounts cannot be negative.
fn positive<const N: usize>(amounts: [i64; N]) -> Result<(), Report> {
    if amounts.iter().all(|amount| *amount >= 0) {
        return Ok(());
    }
    Err(Report::review(MALFORMED))
}

/// A link of this installation, or nothing for another one.
fn managed_link(data: &Value, instance: &InstanceId) -> Result<Option<ManagedLink>, Report> {
    let payload = Payload {
        data,
        kind: "Payment Link",
    };
    let metadata = match data.get("metadata") {
        None => return Ok(None),
        Some(metadata) if metadata.is_object() || metadata.is_array() => metadata,
        Some(_) => return Err(Report::review("Stripe metadata has an unexpected shape.")),
    };
    if !is_ours(metadata) {
        return Ok(None);
    }
    let owner = instance_of(metadata).filter(|owner| !owner.trim_matches(SPACES).is_empty());
    let owner = owner.ok_or_else(|| {
        Report::review(
            "Connector-managed Payment Link metadata cannot be scoped to a Kimai instance.",
        )
    })?;
    if owner != instance.0 {
        return Ok(None);
    }
    let link = ManagedLink {
        id: payload.text("id")?,
        metadata: payload.parse_metadata(metadata)?,
        created: payload.optional("created", Value::as_i64)?,
        is_active: payload.optional("active", Value::as_bool)?,
    };
    if link.created.is_some_and(|time| time <= 0) {
        return Err(Report::review(MALFORMED_LINK));
    }
    Ok(Some(link))
}

/// `listManagedPaymentLinks($instanceId)`.
pub(crate) fn managed_links(
    stripe: &Stripe,
    instance: &InstanceId,
) -> Result<Vec<ManagedLink>, Report> {
    let links = stripe.all(PAYMENT_LINKS, PhpArray::new());
    let links = links.map_err(|failure| {
        failure.report(
            "Stripe Payment Link discovery failed.",
            "Stripe Payment Link discovery returned an unusable SDK response.",
        )
    })?;
    let links = links.iter().map(|data| managed_link(data, instance));
    links.filter_map(Result::transpose).collect()
}

fn undiscovered(failure: Failure) -> Report {
    failure.report(
        "Stripe reconciliation evidence discovery failed.",
        "Stripe reconciliation evidence returned an unusable SDK response.",
    )
}

/// The payment in a session, and the charge in it.
fn payment(stripe: &Stripe, session: &Session) -> Result<(Option<Intent>, Option<Charge>), Report> {
    let Some(id) = &session.intent else {
        return Ok((None, None));
    };
    let data = stripe.get(INTENTS, id).map_err(undiscovered)?;
    let payload = Payload {
        data: &data,
        kind: "PaymentIntent",
    };
    let intent = payload.intent()?;
    let Some(id) = &intent.charge else {
        return Ok((Some(intent), None));
    };
    let data = stripe.get(CHARGES, id).map_err(undiscovered)?;
    let payload = Payload {
        data: &data,
        kind: "Charge",
    };
    let charge = payload.charge()?;
    Ok((Some(intent), Some(charge)))
}

/// `listCandidates($paymentLink)` for some links.
pub(crate) fn candidates(stripe: &Stripe, links: &[ManagedLink]) -> Result<Vec<Candidate>, Report> {
    let mut found = Vec::new();
    for link in links {
        let filters = php_array!["payment_link" => link.id.as_str()];
        let sessions = stripe.all(SESSIONS, filters).map_err(undiscovered)?;
        for data in &sessions {
            let payload = Payload {
                data,
                kind: "Checkout Session",
            };
            let session = payload.session()?;
            let (intent, charge) = payment(stripe, &session)?;
            found.push(Candidate {
                link: link.clone(),
                session: Some(session),
                intent,
                charge,
            });
        }
        if sessions.is_empty() {
            found.push(Candidate {
                link: link.clone(),
                session: None,
                intent: None,
                charge: None,
            });
        }
    }
    Ok(found)
}
