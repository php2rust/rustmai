//! `Common/Metadata/InvoiceMetadata.php`: how the objects at Stripe name an
//! invoice of this program.

use serde_json::Value;

use crate::configuration::{InstanceId, SPACES};
use crate::money::Money;

pub(crate) const INTEGRATION: &str = "kimai-stripe-connector";
const VERSION: &str = "1";
/// The longest text that Stripe stores.
const MAX_LENGTH: usize = 500;

/// The names of the values.
const INTEGRATION_KEY: &str = "integration";
const VERSION_KEY: &str = "integration_version";
const INSTANCE_KEY: &str = "kimai_instance";
const NUMBER_KEY: &str = "invoice_number";
const AMOUNT_KEY: &str = "invoice_amount";
const CURRENCY_KEY: &str = "invoice_currency";

/// An invoice of one installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Metadata {
    pub(crate) instance: InstanceId,
    pub(crate) number: String,
    pub(crate) money: Money,
}

/// A text in the metadata of an object.
fn text<'a>(metadata: &'a Value, name: &str) -> Option<&'a str> {
    metadata.get(name)?.as_str()
}

/// If this plugin made an object at Stripe.
pub(crate) fn is_ours(metadata: &Value) -> bool {
    text(metadata, INTEGRATION_KEY) == Some(INTEGRATION)
}

/// The installation that made an object at Stripe.
pub(crate) fn instance_of(metadata: &Value) -> Option<&str> {
    text(metadata, INSTANCE_KEY)
}

/// The number of the invoice for an object at Stripe.
pub(crate) fn number_of(metadata: &Value) -> Option<&str> {
    text(metadata, NUMBER_KEY)
}

impl Metadata {
    /// Nothing, if the number is blank or too long for Stripe.
    pub(crate) fn new(instance: InstanceId, number: &str, money: Money) -> Option<Self> {
        let is_blank = number.trim_matches(SPACES).is_empty();
        (!is_blank && number.chars().count() <= MAX_LENGTH).then(|| Self {
            instance,
            number: number.to_owned(),
            money,
        })
    }

    /// `fromStripeMetadata($metadata)`: nothing, if a value is not as this
    /// plugin writes it.
    pub(crate) fn parse(metadata: &Value) -> Option<Self> {
        let instance = InstanceId::new(instance_of(metadata)?)?;
        let amount = text(metadata, AMOUNT_KEY)?;
        let currency = text(metadata, CURRENCY_KEY)?;
        let is_known = is_ours(metadata) && text(metadata, VERSION_KEY) == Some(VERSION);
        let is_normal = !currency.contains(|letter: char| letter.is_ascii_uppercase())
            && amount.starts_with(|digit: char| matches!(digit, '1'..='9'));
        if !is_known || !is_normal {
            return None;
        }
        let money = Money::from_units(amount.parse().ok()?, currency)?;
        Self::new(instance, number_of(metadata)?, money)
    }

    /// `toStripeMetadata()`, in the order of the key for the request.
    pub(crate) fn values(&self) -> [(&'static str, String); 6] {
        [
            (INTEGRATION_KEY, INTEGRATION.to_owned()),
            (VERSION_KEY, VERSION.to_owned()),
            (INSTANCE_KEY, self.instance.0.clone()),
            (NUMBER_KEY, self.number.clone()),
            (AMOUNT_KEY, self.money.units.to_string()),
            (CURRENCY_KEY, self.money.currency.clone()),
        ]
    }
}
