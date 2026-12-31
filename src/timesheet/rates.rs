//! `src/Timesheet/RateService.php`: what a customer pays for a record.

use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, Thrown, Value, php_array};
use php2rs_doctrine_dbal::Connection;

use super::money::RateCalculator;
use super::record::Timesheet;
use crate::doctrine::entity::{id_of, read, text};
use crate::doctrine::rows;
use crate::settings::{self, RateFactor};
use crate::user;

/// `UserPreference::HOURLY_RATE`.
const HOURLY_RATE: &str = "hourly_rate";
/// `UserPreference::INTERNAL_RATE`.
const INTERNAL_RATE: &str = "internal_rate";

/// The rates of an activity, a project and a customer. The first one that
/// exists counts, and in each table the rate for the user.
const STORED_RATES: [&str; 3] = [
    "SELECT rate, internal_rate, fixed FROM kimai2_activities_rates \
     WHERE activity_id = ? AND (user_id = ? OR user_id IS NULL) ORDER BY user_id IS NULL",
    "SELECT rate, internal_rate, fixed FROM kimai2_projects_rates \
     WHERE project_id = ? AND (user_id = ? OR user_id IS NULL) ORDER BY user_id IS NULL",
    "SELECT rate, internal_rate, fixed FROM kimai2_customers_rates \
     WHERE customer_id = ? AND (user_id = ? OR user_id IS NULL) ORDER BY user_id IS NULL",
];

/// `Rate`: the amounts of a record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rate {
    pub total: f64,
    pub internal: f64,
    pub hourly: Option<f64>,
    pub fixed: Option<f64>,
}

/// A rate that an administrator stored for an entity.
struct StoredRate {
    amount: f64,
    internal: Option<f64>,
    is_fixed: bool,
}

/// `getBestFittingRate($timesheet)`.
fn best_rate(connection: &Connection, record: &Timesheet) -> Result<Option<StoredRate>, Thrown> {
    let user = record.user()?.map_or(Ok(None), |user| id_of(&user))?;
    let entities = [record.activity()?, record.project()?, record.customer()?];
    for (sql, entity) in STORED_RATES.into_iter().zip(entities) {
        let Some(id) = entity.map_or(Ok(None), |entity| id_of(&entity))? else {
            continue;
        };
        let user = user.map_or(Value::Null, Value::Int);
        let found = rows(connection, sql, &php_array![id, user])?;
        let Some(row) = found.first() else {
            continue;
        };
        let field = |name: &str| row.get(&Key::from(name)).cloned().unwrap_or_default();
        let internal = field("internal_rate");
        return Ok(Some(StoredRate {
            amount: to_float(&field("rate")),
            internal: (!internal.is_null()).then(|| to_float(&internal)),
            is_fixed: to_int(&field("fixed")) != 0,
        }));
    }
    Ok(None)
}

/// A rate in the preferences of a user.
fn preferred_rate(user: Option<&Object>, name: &str) -> Result<Option<f64>, Thrown> {
    let value = user.map_or(Ok(None), |user| user::preference_of(user, name))?;
    Ok(value.map(|value| to_float(&Value::from(value))))
}

/// `getRateFactor($record)`: the sum of the factors for the day on which the
/// record ends.
fn factor(factors: &[RateFactor], record: &Timesheet) -> Result<f64, Thrown> {
    let Some(end) = record.end()? else {
        return Ok(1.0);
    };
    let day = end.format("l").to_lowercase();
    let factors = factors.iter().filter(|factor| factor.days.contains(&day));
    let factor: f64 = factors.map(|factor| factor.factor).sum();
    Ok(if factor > 0.0 { factor } else { 1.0 })
}

/// `calculate($record)`.
///
/// # Errors
///
/// What the database reports.
pub fn calculate(
    connection: &Connection,
    calculator: RateCalculator,
    record: &Timesheet,
) -> Result<Rate, Thrown> {
    if record.is_running()? {
        return Ok(Rate {
            total: 0.0,
            internal: 0.0,
            hourly: None,
            fixed: None,
        });
    }
    let customer = record.customer()?;
    let currency = customer.map_or(Ok(Value::Null), |customer| read(&customer, "currency"))?;
    let currency = text(&currency);
    let user = record.user()?;
    let duration = record.duration()?.unwrap_or(0);
    let amount = |hourly_rate| calculator.rate(hourly_rate, duration, currency.as_deref());

    let stored = best_rate(connection, record)?;
    let (stored_fixed, stored_hourly) = match stored {
        Some(stored) if stored.is_fixed => (Some(stored), None),
        stored => (None, stored),
    };

    let fixed = record.fixed_rate()?;
    if let Some(fixed) = fixed.or_else(|| stored_fixed.as_ref().map(|stored| stored.amount)) {
        let internal = match stored_fixed.and_then(|stored| stored.internal) {
            Some(internal) => internal,
            // The internal rate of a user is for one hour.
            None => match preferred_rate(user.as_ref(), INTERNAL_RATE)? {
                Some(hourly_rate) => amount(hourly_rate)?,
                None => fixed,
            },
        };
        return Ok(Rate {
            total: fixed,
            internal,
            hourly: None,
            fixed: Some(fixed),
        });
    }

    let own_hourly = record.hourly_rate()?;
    let hourly = match own_hourly.or_else(|| stored_hourly.as_ref().map(|stored| stored.amount)) {
        Some(hourly) => hourly,
        None => preferred_rate(user.as_ref(), HOURLY_RATE)?.unwrap_or(0.0),
    };
    let internal = match stored_hourly.and_then(|stored| stored.internal) {
        Some(internal) => internal,
        None => preferred_rate(user.as_ref(), INTERNAL_RATE)?.unwrap_or(hourly),
    };
    // A record that has its rate already must not get the factor again.
    let factor = if own_hourly.is_none() {
        let settings = settings::current().map_err(|error| Thrown::new("Error", error, 0))?;
        factor(&settings.rates, record)?
    } else {
        1.0
    };
    let (hourly, internal) = (hourly * factor, internal * factor);
    Ok(Rate {
        total: amount(hourly)?,
        internal: amount(internal)?,
        hourly: Some(hourly),
        fixed: None,
    })
}
