//! `src/Utils/MoneyRounding.php` and `src/Timesheet/RateCalculator/*.php`:
//! the amount for some time.

use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_intl::currencies::Currencies;

use crate::configuration::SystemConfiguration;

/// `MoneyRounding::DEFAULT_FRACTION_DIGITS`.
const DEFAULT_FRACTION_DIGITS: i64 = 2;
/// The decimal digits that a float always has.
const SIGNIFICANT_DIGITS: i64 = 15;

/// `RateCalculatorMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateCalculator {
    /// The exact time, and an amount with four digits.
    Classic,
    /// The time as hours with two digits, and an amount as the currency has.
    Decimal,
}

/// `MoneyRounding::roundToDecimals($amount, $decimals)`.
pub fn round_to_decimals(amount: f64, decimals: i64) -> f64 {
    let mut amount = amount;
    if amount != 0.0 && amount.is_finite() {
        // The result of a multiplication can be a little below the half.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the logarithm of a float is below 400"
        )]
        let precision = SIGNIFICANT_DIGITS - 1 - amount.abs().log10().floor() as i64;
        if precision > decimals {
            amount = round(amount, precision);
        }
    }
    let rounded = round(amount, decimals);
    // No "-0".
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// `MoneyRounding::getFractionDigits($currency)`.
fn fraction_digits(currency: Option<&str>) -> Result<i64, Thrown> {
    let Some(currency) = currency.filter(|currency| !currency.is_empty()) else {
        return Ok(DEFAULT_FRACTION_DIGITS);
    };
    Currencies::get_fraction_digits(&currency.to_uppercase())
        .map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))
}

/// `MoneyRounding::round($amount, $currency)`.
///
/// # Errors
///
/// The currency is not known.
pub fn round_money(amount: f64, currency: Option<&str>) -> Result<f64, Thrown> {
    Ok(round_to_decimals(amount, fraction_digits(currency)?))
}

impl RateCalculator {
    /// `RateCalculatorFactory`: the calculator of the settings.
    pub fn new(configuration: &SystemConfiguration) -> Self {
        match configuration.find("invoice.rounding_mode") {
            Value::String(mode) if mode.as_bytes() == b"decimal" => Self::Decimal,
            _ => Self::Classic,
        }
    }

    /// `calculateRate($hourlyRate, $seconds, $currency)`.
    ///
    /// # Errors
    ///
    /// The currency is not known.
    pub fn rate(
        self,
        hourly_rate: f64,
        seconds: i64,
        currency: Option<&str>,
    ) -> Result<f64, Thrown> {
        #[expect(
            clippy::cast_precision_loss,
            reason = "PHP divides two integers in the same way"
        )]
        let hours = seconds as f64 / 3600.0;
        Ok(match self {
            Self::Classic => round_to_decimals(hourly_rate * hours, 4),
            Self::Decimal => {
                round_to_decimals(hourly_rate * round(hours, 2), fraction_digits(currency)?)
            }
        })
    }

    /// `roundDuration($seconds)`.
    pub fn round_duration(self, seconds: i64) -> i64 {
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "PHP converts the numbers in the same way"
        )]
        match self {
            Self::Classic => seconds,
            Self::Decimal => round(round(seconds as f64 / 3600.0, 2) * 3600.0, 0) as i64,
        }
    }
}
