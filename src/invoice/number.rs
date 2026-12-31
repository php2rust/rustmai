//! `src/Invoice/NumberGenerator/*.php` and the counters of
//! `src/Repository/InvoiceRepository.php`: the number of a new invoice.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::configuration::SystemConfiguration;
use crate::date_time_factory::{
    end_of_day, end_of_month, in_utc, start_of_day, start_of_month, year_of,
};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, read, text};
use crate::number_generator;
use crate::plugin::plugins;

/// The format without a setting.
const DEFAULT_FORMAT: &str = "{Y}/{cy,3}";
/// How many numbers that exist a generator skips.
const SKIPPED_NUMBERS: i64 = 99;

/// What a number can show.
pub struct Context<'a> {
    pub database: &'a RequestDatabase,
    pub configuration: &'a SystemConfiguration,
    /// The date of the invoice.
    pub date: &'a DateTimeImmutable,
    pub customer: &'a Object,
    /// Who makes the invoice.
    pub user: Option<&'a Object>,
}

/// `NumberGeneratorInterface`. A plugin adds its own with
/// `invoice_number_generators()`.
pub trait NumberGenerator: Send + Sync {
    /// The name in the invoice template.
    fn id(&self) -> &'static str;

    /// `getInvoiceNumber()`.
    ///
    /// # Errors
    ///
    /// What the database reports, or a format that is not valid.
    fn number(&self, context: &Context<'_>) -> Result<String, Thrown>;
}

/// `hasInvoice($invoiceNumber)`.
///
/// # Errors
///
/// What the database reports.
pub fn exists(database: &RequestDatabase, number: &str) -> Result<bool, Thrown> {
    let sql = "SELECT COUNT(i.id) FROM kimai2_invoices i WHERE i.invoice_number = ?";
    Ok(count(database, sql, &php_array![number])? > 0)
}

fn count(database: &RequestDatabase, sql: &str, parameters: &PhpArray) -> Result<i64, Thrown> {
    let rows = database.rows(sql, parameters)?;
    let count = rows.first().and_then(|row| row.values().next());
    Ok(count.map_or(0, to_int))
}

/// The owner of the invoices that a counter counts.
#[derive(Debug, Clone, Copy)]
enum Owner {
    Anybody,
    Customer,
    User,
}

/// The period of the invoices that a counter counts.
#[derive(Debug, Clone, Copy)]
enum Period {
    Always,
    Year,
    Month,
    Day,
}

/// The parts of the format that count the invoices.
const COUNTERS: [(&str, Owner, Period); 12] = [
    ("cc", Owner::Customer, Period::Always),
    ("ccy", Owner::Customer, Period::Year),
    ("ccm", Owner::Customer, Period::Month),
    ("ccd", Owner::Customer, Period::Day),
    ("cu", Owner::User, Period::Always),
    ("cuy", Owner::User, Period::Year),
    ("cum", Owner::User, Period::Month),
    ("cud", Owner::User, Period::Day),
    ("c", Owner::Anybody, Period::Always),
    ("cy", Owner::Anybody, Period::Year),
    ("cm", Owner::Anybody, Period::Month),
    ("cd", Owner::Anybody, Period::Day),
];

impl Context<'_> {
    /// `getCounterFor...()`: how many invoices there are.
    fn count(&self, owner: Owner, period: Period) -> Result<i64, Thrown> {
        let mut conditions = Vec::new();
        let mut parameters = Vec::new();
        let owner = match owner {
            Owner::Anybody => None,
            Owner::Customer => Some(("i.customer_id = ?", self.customer)),
            // Without a user, the original counts the invoices of all users.
            Owner::User => self.user.map(|user| ("i.user_id = ?", user)),
        };
        if let Some((condition, owner)) = owner {
            conditions.push(condition);
            parameters.push(Value::Int(id(owner)?));
        }
        let period = match period {
            Period::Always => None,
            Period::Year => Some(year_of(self.date)?),
            Period::Month => Some([start_of_month(self.date)?, end_of_month(self.date)?]),
            Period::Day => Some([start_of_day(self.date)?, end_of_day(self.date)?]),
        };
        if let Some([begin, end]) = period {
            conditions.push("i.created_at >= ? AND i.created_at <= ?");
            parameters.extend([in_utc(&begin)?, in_utc(&end)?]);
        }
        let mut sql = "SELECT COUNT(i.id) FROM kimai2_invoices i".to_owned();
        if !conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conditions.join(" AND "));
        }
        count(self.database, &sql, &PhpArray::list(parameters))
    }

    /// A text of the customer that the number needs.
    fn of_customer(&self, property: &str) -> Result<String, Thrown> {
        let message =
            format!("Customer has no {property}, replacer {{c{property}}} failed evaluation");
        let missing = || Thrown::new("InvalidArgumentException", message, 0);
        text(&read(self.customer, property)?).ok_or_else(missing)
    }

    /// The text for a part of the format; `None` for one that is not known.
    fn part(&self, name: &str, increase: i64) -> Result<Option<String>, Thrown> {
        let date = |format: &str| self.date.format(format);
        let sum = |format: &str| {
            let number: i64 = date(format).parse().unwrap_or_default();
            number.saturating_add(increase).to_string()
        };
        if let Some((_, owner, period)) = COUNTERS.iter().find(|(known, ..)| *known == name) {
            let count = self.count(*owner, *period)?;
            return Ok(Some(count.saturating_add(increase).to_string()));
        }
        let of_user = |property: &str| -> Result<_, Thrown> {
            let value = self.user.map(|user| read(user, property)).transpose()?;
            Ok(value.as_ref().and_then(text).unwrap_or_default())
        };
        Ok(Some(match name {
            "Y" => date("Y"),
            "y" => date("y"),
            "M" => date("m"),
            "m" => date("n"),
            "D" => date("d"),
            "d" => date("j"),
            "YY" => sum("Y"),
            "yy" => sum("y"),
            "MM" => sum("m"),
            "DD" => sum("d"),
            "date" => date("ymd"),
            "ustaff" => of_user("accountNumber")?,
            "uid" => of_user("id")?,
            "cname" => self.of_customer("name")?,
            "cnumber" => self.of_customer("number")?,
            _ => return Ok(None),
        }))
    }
}

/// `ConfigurableNumberGenerator`: a number with the format of the settings.
struct Configurable;

impl NumberGenerator for Configurable {
    fn id(&self) -> &'static str {
        "default"
    }

    fn number(&self, context: &Context<'_>) -> Result<String, Thrown> {
        let format = context.configuration.find("invoice.number_format");
        // `empty()` is also true for "0".
        let format = text(&format).filter(|format| !["", "0"].contains(&format.as_str()));
        let format = format.unwrap_or_else(|| DEFAULT_FORMAT.to_owned());
        let mut skipped = 0;
        // A negative number has no limit in the original, which then never
        // ends when the format has no counter.
        for start in 0.. {
            let part = |name: &str, increase| context.part(name, increase);
            let number = number_generator::generate(&format, start, part)?;
            let is_negative = to_int(&Value::from(number.as_str())) < 0;
            if start > MOST_NEGATIVE_NUMBERS && is_negative {
                let message = "The format of the invoice number gives only negative numbers";
                return Err(Thrown::new("InvalidArgumentException", message, 0));
            }
            if is_negative {
                continue;
            }
            if skipped == SKIPPED_NUMBERS || !exists(context.database, &number)? {
                return Ok(number);
            }
            skipped += 1;
        }
        Ok(format)
    }
}

/// How many negative numbers the generator skips.
const MOST_NEGATIVE_NUMBERS: i64 = 10_000;

/// `DateNumberGenerator`: the date, with a counter for the next invoices of
/// the day.
struct Date;

impl NumberGenerator for Date {
    fn id(&self) -> &'static str {
        "date"
    }

    fn number(&self, context: &Context<'_>) -> Result<String, Thrown> {
        let date = context.date.format("ymd");
        let mut number = date.clone();
        for counter in 1..=SKIPPED_NUMBERS {
            if !exists(context.database, &number)? {
                break;
            }
            number = format!("{date}-{counter:02}");
        }
        Ok(number)
    }
}

/// `getNumberGenerator()`: all generators.
pub fn generators() -> impl Iterator<Item = &'static dyn NumberGenerator> {
    let generators: [&dyn NumberGenerator; 2] = [&Configurable, &Date];
    let plugins = plugins()
        .iter()
        .flat_map(|plugin| plugin.invoice_number_generators().iter().copied());
    generators.into_iter().chain(plugins)
}

/// `getNumberGeneratorByName($name)`.
pub fn find(name: &str) -> Option<&'static dyn NumberGenerator> {
    generators().find(|generator| generator.id() == name)
}
