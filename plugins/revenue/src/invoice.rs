//! `src/Entity/Invoice.php` for this plugin: an invoice, its amounts in cents
//! and the values of its own fields.

use kimai_rs::doctrine::entity::{id_of, read, read_text, text, write};
use kimai_rs::own_field::{self, OwnField};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, numeric};

/// The format of a day. Only the day of a payment counts, not the time.
pub(crate) const DAY: &str = "Y-m-d";

/// An amount in hundredths. The original rounds each sum to two digits.
pub(crate) type Cents = i64;

/// `round($value, 2)`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "`as` keeps the largest number for an amount that is too large"
)]
pub(crate) fn cents(amount: f64) -> Cents {
    (numeric::round(amount, 2) * 100.0).round() as Cents
}

/// The amount as a number with two digits.
#[expect(
    clippy::cast_precision_loss,
    reason = "no invoice has an amount of more than 2^53 cents"
)]
pub(crate) fn amount(cents: Cents) -> f64 {
    cents as f64 / 100.0
}

/// `format($value)`: an amount for the database.
pub(crate) fn plain(cents: Cents) -> String {
    format!("{:.2}", amount(cents))
}

/// The start of a day.
pub(crate) fn date(day: &str) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new(day, None).map_err(|error| thrown(&error))
}

/// A stored invoice.
#[derive(Clone)]
pub(crate) struct Invoice(pub(crate) Object);

impl Invoice {
    pub(crate) fn of(value: &Value) -> Option<Self> {
        value.as_object().cloned().map(Self)
    }

    /// The id, or zero for an invoice that is not stored.
    pub(crate) fn id(&self) -> Result<i64, Thrown> {
        Ok(id_of(&self.0)?.unwrap_or_default())
    }

    pub(crate) fn value(&self) -> Value {
        Value::Object(self.0.clone())
    }

    pub(crate) fn number(&self) -> Result<String, Thrown> {
        read_text(&self.0, "invoiceNumber")
    }

    pub(crate) fn currency(&self) -> Result<String, Thrown> {
        read_text(&self.0, "currency")
    }

    pub(crate) fn comment(&self) -> Result<String, Thrown> {
        let comment = text(&read(&self.0, "comment")?).unwrap_or_default();
        Ok(comment
            .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
            .to_owned())
    }

    /// `getTotal()` without rounding.
    pub(crate) fn exact_total(&self) -> Result<f64, Thrown> {
        Ok(to_float(&read(&self.0, "total")?))
    }

    pub(crate) fn total(&self) -> Result<Cents, Thrown> {
        self.exact_total().map(cents)
    }

    /// `getTaxFor($invoice, $amount)`: the part of the tax in a part of the
    /// total. It is not more than the tax of the invoice.
    pub(crate) fn tax_for(&self, part: Cents) -> Result<Cents, Thrown> {
        let total = self.total()?;
        let tax = to_float(&read(&self.0, "tax")?);
        Ok(if part == total || (total > 0 && part > total) {
            cents(tax)
        } else if total == 0 {
            0
        } else {
            cents(tax * amount(part) / amount(total))
        })
    }

    pub(crate) fn status(&self) -> Result<String, Thrown> {
        read_text(&self.0, "status")
    }

    /// `setStatus($status)`.
    pub(crate) fn set_status(&self, status: &str) -> Result<(), Thrown> {
        write(&self.0, "status", status.into())
    }

    pub(crate) fn is(&self, statuses: &[&str]) -> Result<bool, Thrown> {
        Ok(statuses.contains(&self.status()?.as_str()))
    }

    /// `getPaymentDate()`.
    pub(crate) fn payment_day(&self) -> Result<Option<String>, Thrown> {
        let date = date_of(&read(&self.0, "paymentDate")?);
        Ok(date.map(|date| date.format(DAY)))
    }

    /// `setPaymentDate($date)`.
    pub(crate) fn set_payment_day(&self, day: Option<&str>) -> Result<(), Thrown> {
        let date = day.map(date).transpose()?;
        let date = date.map_or(Value::Null, DateTime::object);
        write(&self.0, "paymentDate", date)
    }

    /// The text of an own field, if it is not empty.
    pub(crate) fn field(&self, name: &str) -> Result<Option<String>, Thrown> {
        let Some(field) = own_field::field(&self.0, name)? else {
            return Ok(None);
        };
        Ok(text(&own_field::value(&field)?).filter(|text| !text.is_empty()))
    }

    /// `readAmount($invoice, $name)`.
    pub(crate) fn field_amount(&self, name: &str) -> Result<Option<Cents>, Thrown> {
        let text = self.field(name)?;
        let number = text.filter(|text| numeric::is_numeric(text.as_bytes()));
        Ok(number.map(|number| cents(to_float(&number.into()))))
    }

    pub(crate) fn has_field(&self, name: &str) -> Result<bool, Thrown> {
        Ok(own_field::field(&self.0, name)?.is_some())
    }

    /// `writeMeta($invoice, $definition, $value)`.
    pub(crate) fn set_field(&self, field: &OwnField, value: Option<&str>) -> Result<(), Thrown> {
        own_field::add(&self.0, field)?;
        let stored = own_field::field(&self.0, field.name)?;
        stored.map_or(Ok(()), |stored| {
            own_field::set_value(&stored, value.map_or(Value::Null, Value::from))
        })
    }
}
