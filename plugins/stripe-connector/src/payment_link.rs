//! `PaymentLink`: each new invoice gets one address at Stripe where its
//! customer can pay.

use kimai_rs::invoice::model::Model;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_URL, filter_var};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value as PhpValue, php_array};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::configuration::{Access, InstanceId, SPACES};
use crate::metadata::{Metadata, instance_of, is_ours, number_of};
use crate::money::Money;
use crate::outcome::{Outcome, Report};
use crate::stripe::Stripe;

/// The kind of object at Stripe.
pub(crate) const KIND: &str = "payment_links";
const KEY_PREFIX: &str = "kimai-stripe-connector:payment-link:v1:";

/// `PaymentLinkGenerationException`, which stops the invoice.
pub(crate) fn failure(message: &str) -> Thrown {
    let class =
        "KimaiPlugin\\KimaiStripeConnectorBundle\\PaymentLink\\PaymentLinkGenerationException";
    Thrown::new(class, message, 0)
}

/// `PaymentLinkCandidate`: a link at Stripe.
struct Link {
    url: String,
    is_active: bool,
    metadata: Value,
}

/// If PHP makes a number of a key.
fn is_numeric(key: &str) -> bool {
    key.parse::<i64>()
        .is_ok_and(|number| number.to_string() == key)
}

impl Link {
    /// `fromStripePayload($payload)`: nothing, if a value is missing.
    fn parse(data: &Value) -> Option<Self> {
        let id = data.get("id")?.as_str()?;
        let url = data.get("url")?.as_str()?;
        let is_active = data.get("active")?.as_bool()?;
        let metadata = data.get("metadata")?;
        let has_names = match metadata {
            Value::Object(values) => !values.keys().any(|key| is_numeric(key)),
            Value::Array(values) => values.is_empty(),
            _ => false,
        };
        let checked = filter_var(&url.into(), FILTER_VALIDATE_URL, &PhpValue::Null).ok()?;
        let is_valid = !id.trim_matches(SPACES).is_empty()
            && has_names
            && url.starts_with("https://")
            && !matches!(checked, PhpValue::Bool(false));
        is_valid.then(|| Self {
            url: url.to_owned(),
            is_active,
            metadata: metadata.clone(),
        })
    }
}

/// `PaymentLinkPlanner::plan()`: the address of the link for an invoice, or
/// nothing if Stripe has none.
fn find(expected: &Metadata, links: &[Link]) -> Result<Option<String>, Report> {
    let (mut exact, mut conflicts) = (Vec::new(), 0);
    for link in links {
        let metadata = &link.metadata;
        if !is_ours(metadata)
            || instance_of(metadata) != Some(&expected.instance.0)
            || number_of(metadata) != Some(&expected.number)
        {
            continue;
        }
        let Some(known) = Metadata::parse(metadata) else {
            return Err(Report::review(
                "A connector-managed Payment Link for this invoice has malformed or unknown metadata.",
            ));
        };
        if known.money != expected.money {
            conflicts += 1;
            continue;
        }
        if !link.is_active {
            return Err(Report::review(
                "An exact connector-managed Payment Link exists for this invoice but is inactive.",
            ));
        }
        exact.push(link);
    }
    match (conflicts, exact.as_slice()) {
        (0, []) => Ok(None),
        (0, [link]) => Ok(Some(link.url.clone())),
        (0, _) => Err(Report::review(
            "Multiple exact compatible Payment Links exist for this invoice.",
        )),
        (_, []) => Err(Report::new(
            Outcome::Conflict,
            "A connector-managed Payment Link for this invoice conflicts on amount or currency.",
        )),
        _ => Err(Report::review(
            "Exact and financially conflicting Payment Links both exist for this invoice.",
        )),
    }
}

/// `listAll()`. One link with an unknown form hides all of them.
fn list(stripe: &Stripe) -> Option<Vec<Link>> {
    let links = stripe.all(KIND, PhpArray::new()).ok()?;
    links.iter().map(Link::parse).collect()
}

/// `PaymentLinkCreateRequest::parameters()`: one card payment of the total.
fn parameters(metadata: &Metadata) -> PhpArray {
    let mut values = PhpArray::new();
    for (name, value) in metadata.values() {
        values.insert(name, value.into());
    }
    let price = php_array![
        "currency" => metadata.money.currency.as_str(),
        "product_data" => php_array!["name" => "Kimai invoice payment"],
        "unit_amount" => metadata.money.units,
    ];
    php_array![
        "line_items" => php_array![php_array!["price_data" => price, "quantity" => 1]],
        "metadata" => values.clone(),
        "payment_intent_data" => php_array!["metadata" => values],
        "payment_method_types" => php_array!["card"],
        "restrictions" => php_array!["completed_sessions" => php_array!["limit" => 1]],
    ]
}

/// `idempotencyKey($metadata)`: Stripe makes only one link for the same key.
fn idempotency_key(metadata: &Metadata) -> String {
    let mut hash = Sha256::new();
    for (name, value) in metadata.values() {
        for part in [name, &value] {
            hash.update(part);
            hash.update([0]);
        }
    }
    let digest = hash.finalize();
    let digits = digest.iter().map(|byte| format!("{byte:02x}"));
    format!("{KEY_PREFIX}{}", digits.collect::<String>())
}

/// `PaymentLinkService::ensure()`: the address of the link for an invoice, which
/// is a new one if Stripe has none.
fn ensure(stripe: &Stripe, expected: &Metadata) -> Result<String, Report> {
    let retry = |reason: &str| Report::new(Outcome::Retryable, reason);
    let links = list(stripe).ok_or_else(|| retry("Unable to inspect Stripe Payment Links."))?;
    if let Some(url) = find(expected, &links)? {
        return Ok(url);
    }
    let key = idempotency_key(expected);
    let created = match stripe.post(KIND, parameters(expected), Some(&key)) {
        Ok(data) => Link::parse(&data),
        Err(failure) if failure.is_uncertain() => None,
        Err(_) => return Err(retry("Stripe Payment Link creation failed.")),
    };
    if let Some(link) = created {
        return match find(expected, &[link]) {
            Ok(Some(url)) => Ok(url),
            _ => Err(Report::review(
                "Stripe returned a created Payment Link that does not match the requested invoice contract.",
            )),
        };
    }
    // `recoverAfterUncertainCommit($expected)`.
    let links = list(stripe).ok_or_else(|| {
        retry("Stripe Payment Link creation outcome is uncertain and rediscovery failed.")
    })?;
    find(expected, &links)?.ok_or_else(|| {
        retry("Stripe Payment Link creation outcome remains uncertain; no duplicate create was attempted.")
    })
}

/// `KimaiInvoiceMetadataFactory::create()`.
fn metadata(model: &Model<'_>, instance: InstanceId) -> Result<Metadata, Thrown> {
    let unknown = || failure("Kimai invoice identity could not be prepared for Stripe.");
    let number = model.number().map_err(|_| unknown())?;
    let currency = model.currency().map_err(|_| unknown())?;
    let money = Money::from_float(model.sums.total, &currency).ok_or_else(|| {
        failure("Kimai invoice total cannot be represented exactly by the connector money policy.")
    })?;
    Metadata::new(instance, number, money).ok_or_else(unknown)
}

/// The address where the customer pays the invoice.
pub(crate) fn url(model: &Model<'_>, access: Access) -> Result<String, Thrown> {
    let metadata = metadata(model, access.instance)?;
    ensure(&Stripe::new(access.key), &metadata).map_err(|report| {
        failure(&format!(
            "Automatic Stripe Payment Link generation stopped invoice rendering ({}): {}",
            report.outcome, report.reason
        ))
    })
}
