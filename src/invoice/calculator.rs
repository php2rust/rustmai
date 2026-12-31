//! `src/Invoice/Calculator/*.php`: how time records become the lines of an
//! invoice.

use std::collections::HashMap;
use std::hash::Hash;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};

use super::item::Item;
use crate::doctrine::entity::{id_of, read, read_text, text};
use crate::plugin::plugins;
use crate::timesheet::record::Timesheet;

/// `CalculatorInterface`. A plugin adds its own with `invoice_calculators()`.
pub trait Calculator: Send + Sync {
    /// The name in the invoice template.
    fn id(&self) -> &'static str;

    /// `calculateEntries()`: the lines, before their amounts are rounded.
    ///
    /// # Errors
    ///
    /// The calculator does not support a record.
    fn lines(&self, records: &[Timesheet]) -> Result<Vec<Item>, Thrown>;
}

/// The part of a record that is the same for all records of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Activity,
    Project,
    User,
    Date,
    Week,
    Price,
}

/// The entity that gives the description of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Description {
    /// The descriptions of the records.
    Records,
    Activity,
    Project,
}

/// A calculator with one line for all records that have the same keys.
#[derive(Debug)]
struct Sum {
    id: &'static str,
    keys: &'static [Key],
    description: Description,
}

const SUMS: [Sum; 10] = [
    Sum {
        id: "activity",
        keys: &[Key::Activity],
        description: Description::Activity,
    },
    Sum {
        id: "activity_user",
        keys: &[Key::Activity, Key::User],
        description: Description::Activity,
    },
    Sum {
        id: "date",
        keys: &[Key::Date],
        description: Description::Records,
    },
    Sum {
        id: "date_user",
        keys: &[Key::Date, Key::User],
        description: Description::Records,
    },
    Sum {
        id: "price",
        keys: &[Key::Price],
        description: Description::Records,
    },
    Sum {
        id: "project_activity",
        keys: &[Key::Project, Key::Activity],
        description: Description::Project,
    },
    Sum {
        id: "project",
        keys: &[Key::Project],
        description: Description::Project,
    },
    Sum {
        id: "project_user",
        keys: &[Key::Project, Key::User],
        description: Description::Project,
    },
    Sum {
        id: "user",
        keys: &[Key::User],
        description: Description::Records,
    },
    Sum {
        id: "weekly",
        keys: &[Key::Week],
        description: Description::Records,
    },
];

/// `(string) $rate`.
fn rate_text(rate: Option<f64>) -> String {
    let rate = rate.and_then(|rate| text(&Value::Float(rate)));
    rate.unwrap_or_else(|| "__NULL__".to_owned())
}

/// The rate of a record: a fixed one, or the one for an hour.
fn price(record: &Timesheet) -> Result<String, Thrown> {
    Ok(match record.fixed_rate()? {
        Some(rate) => format!("fixed_{}", rate_text(Some(rate))),
        None => format!("hourly_{}", rate_text(record.hourly_rate()?)),
    })
}

impl Key {
    /// `getIdentifiers($invoiceItem)`, one of them.
    fn of(self, record: &Timesheet) -> Result<String, Thrown> {
        let entity = |entity: Option<Object>| -> Result<String, Thrown> {
            let id = entity.as_ref().map(id_of).transpose()?.flatten();
            Ok(id.map_or_else(|| "__NULL__".to_owned(), |id| id.to_string()))
        };
        let date = |format: &str| -> Result<String, Thrown> {
            let message = "Cannot handle invoice items without start date";
            let missing = || Thrown::new("Exception", message, 0);
            Ok(record.begin()?.ok_or_else(missing)?.format(format))
        };
        match self {
            Self::Activity => entity(record.activity()?),
            Self::Project => entity(record.project()?),
            Self::User => entity(record.user()?),
            Self::Date => date("Y-m-d"),
            // The year of the week, which can have days of two years.
            Self::Week => date("o-W"),
            Self::Price => price(record),
        }
    }
}

/// `sortEntries($items)`: the oldest line is the first one.
fn sort(items: &mut [Item]) {
    items.sort_by(|a, b| {
        let begin = |item: &Item| item.begin.as_ref().map(|date| date.format("U.u"));
        let time = |item: &Item| item.begin.as_ref().map(DateTimeImmutable::get_timestamp);
        // The text has the same number of digits in the seconds.
        time(a).cmp(&time(b)).then_with(|| begin(a).cmp(&begin(b)))
    });
}

impl Sum {
    /// `mergeSumInvoiceItem($invoiceItem, $entry)`.
    fn describe(&self, item: &mut Item, record: &Timesheet) -> Result<(), Thrown> {
        let entity = match self.description {
            Description::Records => return Ok(()),
            Description::Activity => record.activity()?,
            Description::Project => record.project()?,
        };
        if let Some(entity) = entity {
            let own = text(&read(&entity, "invoiceText")?);
            let name = || read_text(&entity, "name");
            item.description = Some(own.map_or_else(name, Ok)?);
        }
        Ok(())
    }
}

impl Calculator for Sum {
    fn id(&self) -> &'static str {
        self.id
    }

    fn lines(&self, records: &[Timesheet]) -> Result<Vec<Item>, Thrown> {
        // The original puts the parts together without a separator, so the
        // records of the ids 1 and 12 and of 11 and 2 are in one line there.
        let keys = |record: &Timesheet| -> Result<Vec<String>, Thrown> {
            self.keys.iter().map(|key| key.of(record)).collect()
        };
        sum(records, keys, |item, record| self.describe(item, record))
    }
}

/// `AbstractSumInvoiceCalculator`: one line for all records that have the same
/// rate and the same key. `describe` changes a line after each of its records.
///
/// # Errors
///
/// What the two functions or the database report.
pub fn sum<K: Hash + Eq>(
    records: &[Timesheet],
    key: impl Fn(&Timesheet) -> Result<K, Thrown>,
    describe: impl Fn(&mut Item, &Timesheet) -> Result<(), Thrown>,
) -> Result<Vec<Item>, Thrown> {
    let mut items: Vec<Item> = Vec::new();
    let mut places = HashMap::new();
    for record in records {
        let price = price(record)?;
        let place = *places.entry((key(record)?, price)).or_insert(items.len());
        if place == items.len() {
            items.push(Item::default());
        }
        items[place].add(record)?;
        describe(&mut items[place], record)?;
    }
    sort(&mut items);
    Ok(items)
}

/// `DefaultCalculator`: one line for each record.
struct Each;

impl Calculator for Each {
    fn id(&self) -> &'static str {
        "default"
    }

    fn lines(&self, records: &[Timesheet]) -> Result<Vec<Item>, Thrown> {
        let mut items = Vec::new();
        for record in records {
            let mut item = Item::default();
            item.add(record)?;
            item.add_fields(record)?;
            items.push(item);
        }
        sort(&mut items);
        Ok(items)
    }
}

/// `ShortInvoiceCalculator`: one line for all records.
struct Short;

impl Calculator for Short {
    fn id(&self) -> &'static str {
        "short"
    }

    fn lines(&self, records: &[Timesheet]) -> Result<Vec<Item>, Thrown> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let mut item = Item::default();
        let mut prices = Vec::new();
        for record in records {
            let price = price(record)?;
            if !prices.contains(&price) {
                prices.push(price);
            }
            item.add(record)?;
        }
        // Records with different rates have no rate for an hour, so the line
        // is one thing with a price.
        if prices.len() > 1 {
            item.amount = 1.0;
            item.fixed_rate = Some(item.rate);
            item.hourly_rate = Some(item.rate);
        }
        Ok(vec![item])
    }
}

/// `getCalculator()`: all calculators, sorted by the names of their classes.
/// Those of the plugins come last.
pub fn calculators() -> impl Iterator<Item = &'static dyn Calculator> {
    let sums = SUMS.iter().map(|sum| -> &dyn Calculator { sum });
    let (before_each, others) = (sums.clone().take(4), sums.skip(4));
    let (before_short, last) = (others.clone().take(4), others.skip(4));
    before_each
        .chain([&Each as &dyn Calculator])
        .chain(before_short)
        .chain([&Short as &dyn Calculator])
        .chain(last)
        .chain(
            plugins()
                .iter()
                .flat_map(|plugin| plugin.invoice_calculators().iter().copied()),
        )
}

/// `getCalculatorByName($name)`.
pub fn find(name: &str) -> Option<&'static dyn Calculator> {
    calculators().find(|calculator| calculator.id() == name)
}
