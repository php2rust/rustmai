//! `src/Entity/ExportableItem.php` and
//! `src/Repository/TimesheetInvoiceItemRepository.php`: what an invoice bills,
//! which is a time record or something of a plugin.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};

use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id_of, read, read_text};
use crate::plugin::plugins;
use crate::repository::query::TimesheetQuery;
use crate::repository::timesheet;
use crate::timesheet::record::{Timesheet, elements};

/// `getType()` of a time record.
const TIMESHEET_TYPE: &str = "timesheet";

/// Where an entry comes from.
#[derive(Debug, Clone)]
pub enum Source {
    Record(Timesheet),
    /// The object of a plugin for the templates, and its custom fields.
    Plugin {
        value: Value,
        fields: Vec<(String, Value)>,
    },
}

/// `ExportableItem`: a part of an invoice, before a calculator makes the
/// lines.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: i64,
    pub source: Source,
    /// `getType()`: a plugin has its own name here.
    pub kind: &'static str,
    pub category: String,
    pub amount: f64,
    pub fixed_rate: Option<f64>,
    pub hourly_rate: Option<f64>,
    /// The amount of money.
    pub rate: f64,
    pub internal_rate: Option<f64>,
    /// In seconds.
    pub duration: i64,
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
    pub user: Option<Object>,
    pub activity: Option<Object>,
    pub project: Option<Object>,
    pub description: String,
}

impl Entry {
    /// The entry for a time record.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn of_record(record: Timesheet) -> Result<Self, Thrown> {
        Ok(Self {
            id: id_of(record.object())?.unwrap_or_default(),
            kind: TIMESHEET_TYPE,
            category: read_text(record.object(), "category")?,
            amount: 1.0,
            fixed_rate: record.fixed_rate()?,
            hourly_rate: record.hourly_rate()?,
            rate: record.rate()?,
            internal_rate: record.internal_rate()?,
            duration: record.duration()?.unwrap_or_default(),
            begin: record.begin()?,
            end: record.end()?,
            user: record.user()?,
            activity: record.activity()?,
            project: record.project()?,
            description: record.description()?,
            source: Source::Record(record),
        })
    }

    /// The object for the templates.
    pub fn value(&self) -> Value {
        match &self.source {
            Source::Record(record) => Value::Object(record.object().clone()),
            Source::Plugin { value, .. } => value.clone(),
        }
    }

    /// `getTagsAsArray()`. Only the tags of a time record are on an invoice.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn tags(&self) -> Result<Vec<String>, Thrown> {
        match &self.source {
            Source::Record(record) => record.tag_names(),
            Source::Plugin { .. } => Ok(Vec::new()),
        }
    }

    /// `getMetaFields()`: the names and the values of the custom fields.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn fields(&self) -> Result<Vec<(String, Value)>, Thrown> {
        match &self.source {
            Source::Record(record) => {
                let fields = elements(&read(record.object(), "meta")?)?;
                let field = |field: &Object| Ok((read_text(field, "name")?, read(field, "value")?));
                fields.iter().map(field).collect()
            }
            Source::Plugin { fields, .. } => Ok(fields.clone()),
        }
    }
}

/// `InvoiceService::getInvoiceItems($query)`: the time records, and then the
/// entries of the plugins.
///
/// # Errors
///
/// What the database or a plugin reports.
pub fn find_all(database: &RequestDatabase, query: &TimesheetQuery) -> Result<Vec<Entry>, Thrown> {
    let records = timesheet::find_all(database, query)?.into_iter();
    let records = records.map(|record| Entry::of_record(Timesheet::from_object(record)));
    let mut entries = records.collect::<Result<Vec<_>, _>>()?;
    for plugin in plugins() {
        entries.extend(plugin.invoice_entries(database, query)?);
    }
    Ok(entries)
}

/// `setExported($invoiceItems)`: the entries are on an invoice now.
///
/// # Errors
///
/// What the database or a plugin reports.
pub fn set_exported(database: &RequestDatabase, entries: &[Entry]) -> Result<(), Thrown> {
    let records = entries
        .iter()
        .filter(|entry| matches!(entry.source, Source::Record(_)));
    let ids: Vec<_> = records.map(|record| record.id).collect();
    timesheet::set_exported(database, &ids)?;
    for plugin in plugins() {
        plugin.export_invoice_entries(database, entries)?;
    }
    Ok(())
}
