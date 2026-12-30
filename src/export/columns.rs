//! `src/Export/ColumnConverter.php`: the columns that a file can have. The
//! columns for own fields come only from plugins.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

use super::Cell;
use super::format::{harmless_text, hours, two_decimals};
use crate::doctrine::entity::{read, read_text, text};
use crate::timesheet::record::Timesheet;
use crate::user;

/// `DefaultTemplate::getColumns()`. The files with the own records always
/// have the duration with minutes, as in Kimai, whatever the user prefers.
pub(super) const DEFAULT: [&str; 25] = [
    "date",
    "begin",
    "end",
    "duration",
    "currency",
    "rate",
    "internal_rate",
    "hourly_rate",
    "fixed_rate",
    "user.alias",
    "user.name",
    "user.email",
    "user.account_number",
    "customer.name",
    "project.name",
    "activity.name",
    "description",
    "billable",
    "tags",
    "type",
    "category",
    "customer.number",
    "project.number",
    "customer.vat_id",
    "project.order_number",
];

/// The columns that need the permission to see rates.
const RATES: [&str; 5] = [
    "currency",
    "rate",
    "internal_rate",
    "hourly_rate",
    "fixed_rate",
];

/// `ColumnWidth`, in characters.
const SMALL: u8 = 10;
const NORMAL: u8 = 15;
const MEDIUM: u8 = 30;
const LARGE: u8 = 50;

/// Reads the cell of a record.
type ReadCell = fn(&Timesheet) -> Result<Cell, Thrown>;

/// A column of a file.
#[derive(Debug, Clone)]
pub struct Column {
    /// The name in a template.
    pub id: String,
    /// The message with the title.
    pub title: &'static str,
    /// The width in characters.
    pub width: u8,
    /// Reads the cell of a record.
    pub(super) cell: ReadCell,
}

impl Column {
    /// The last row has the sum of the column.
    pub fn has_total(&self) -> bool {
        ["duration", "rate", "internalRate"].contains(&self.title)
    }

    /// `extract($exportableItem)`: the value without the format of a file.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn extract(&self, record: &Timesheet) -> Result<Value, Thrown> {
        let date = |date: Option<DateTimeImmutable>| date.map_or(Value::Null, DateTime::object);
        let number = |number: Option<f64>| number.map_or(Value::Null, Value::from);
        match self.id.as_str() {
            "begin" => return Ok(date(record.begin()?)),
            "end" => return Ok(date(record.end()?)),
            "description" => return read(record.object(), "description"),
            "rate" => return Ok(record.rate()?.into()),
            "internal_rate" => return Ok(number(record.internal_rate()?)),
            "hourly_rate" => return Ok(number(record.hourly_rate()?)),
            "fixed_rate" => return Ok(number(record.fixed_rate()?)),
            "duration_decimal" => return Ok(record.duration()?.map_or(Value::Null, Value::Int)),
            "break_decimal" => return Ok(record.pause()?.into()),
            "tags" => {
                let tags = record.tags()?;
                let names = tags.iter().map(|tag| read(tag, "name"));
                let names: Vec<_> = names.collect::<Result<_, _>>()?;
                return Ok(Value::from(PhpArray::list(names)));
            }
            _ => {}
        }
        Ok(match (self.cell)(record)? {
            Cell::Empty => Value::Null,
            Cell::Text(text) => text.into(),
            Cell::Number(number) => number.into(),
            Cell::Bool(is_true) => is_true.into(),
            Cell::Date(day) => DateTime::object(day),
            Cell::Duration { seconds, .. } => seconds.into(),
        })
    }
}

/// A property of an entity that is not always there.
fn property(entity: Option<Object>, name: &str) -> Result<Cell, Thrown> {
    let value = entity.map_or(Ok(Value::Null), |entity| read(&entity, name))?;
    Ok(text(&value).into())
}

/// `RateFormatter`.
fn amount(rate: Option<f64>) -> Cell {
    Cell::Number(two_decimals(rate.unwrap_or_default()))
}

/// `DurationFormatter`; no duration is a duration of 0 seconds.
fn duration(seconds: Option<i64>, shows_seconds: bool) -> Cell {
    Cell::Duration {
        seconds: seconds.unwrap_or_default(),
        shows_seconds,
    }
}

/// `TimeFormatter`.
fn time(date: Option<DateTimeImmutable>) -> Cell {
    date.map(|date| date.format("H:i")).into()
}

/// `getTagsAsArray()` and `ArrayFormatter`.
fn tags(record: &Timesheet) -> Result<Cell, Thrown> {
    let tags = record.tags()?;
    let names = tags.iter().map(|tag| read_text(tag, "name"));
    let names: Vec<_> = names.collect::<Result<_, _>>()?;
    Ok(Cell::Text(names.join(", ")))
}

/// The column with this name.
fn column(name: &str) -> Option<Column> {
    let id = name.to_owned();
    let column = |title, width, cell| {
        Some(Column {
            id,
            title,
            width,
            cell,
        })
    };
    match name {
        "id" => column("id", NORMAL, |record| {
            let id = record.id()?;
            Ok(id.map(|id| Cell::Number(to_float(&Value::Int(id)))).into())
        }),
        "date" => column("date", NORMAL, |record| {
            Ok(record.begin()?.map_or(Cell::Empty, Cell::Date))
        }),
        "begin" => column("begin", SMALL, |record| Ok(time(record.begin()?))),
        "end" => column("end", SMALL, |record| Ok(time(record.end()?))),
        "duration" => column("duration", SMALL, |record| {
            Ok(duration(record.duration()?, false))
        }),
        "duration_seconds" => column("duration", SMALL, |record| {
            Ok(duration(record.duration()?, true))
        }),
        "duration_decimal" => column("duration", SMALL, |record| {
            Ok(Cell::Number(hours(record.duration()?.unwrap_or_default())))
        }),
        "break" => column("break", SMALL, |record| {
            Ok(duration(Some(record.pause()?), false))
        }),
        "break_seconds" => column("break", SMALL, |record| {
            Ok(duration(Some(record.pause()?), true))
        }),
        "break_decimal" => column("break", SMALL, |record| {
            Ok(Cell::Number(hours(record.pause()?)))
        }),
        "currency" => column("currency", SMALL, |record| {
            property(record.customer()?, "currency")
        }),
        "rate" => column("rate", NORMAL, |record| Ok(amount(Some(record.rate()?)))),
        "internal_rate" => column("internalRate", NORMAL, |record| {
            Ok(amount(record.internal_rate()?))
        }),
        "hourly_rate" => column("hourlyRate", NORMAL, |record| {
            Ok(amount(record.hourly_rate()?))
        }),
        "fixed_rate" => column("fixedRate", NORMAL, |record| {
            Ok(amount(record.fixed_rate()?))
        }),
        "description" => column("description", LARGE, |record| {
            let description = text(&read(record.object(), "description")?);
            Ok(description.map(|text| harmless_text(&text)).into())
        }),
        "exported" => column("exported", NORMAL, |record| {
            Ok(Cell::Bool(record.is_exported()?))
        }),
        "billable" => column("billable", SMALL, |record| {
            Ok(Cell::Bool(record.is_billable()?))
        }),
        "tags" => column("tags", NORMAL, tags),
        "type" => column("type", NORMAL, |_| Ok(Cell::Text("timesheet".to_owned()))),
        "category" => column("category", NORMAL, |record| {
            property(Some(record.object().clone()), "category")
        }),
        _ => related_column(name),
    }
}

/// The column with this name, for an entity that belongs to the record.
fn related_column(name: &str) -> Option<Column> {
    let (title, width, cell): (_, _, ReadCell) = match name {
        "user.alias" => ("alias", MEDIUM, |record| {
            let name = record.user()?.as_ref().map(user::display_name_of);
            Ok(name.transpose()?.into())
        }),
        "user.name" => ("username", MEDIUM, |record| {
            property(record.user()?, "username")
        }),
        "user.email" => ("email", MEDIUM, |record| property(record.user()?, "email")),
        "user.account_number" => ("account_number", NORMAL, |record| {
            property(record.user()?, "accountNumber")
        }),
        "customer.name" => ("customer", MEDIUM, |record| {
            property(record.customer()?, "name")
        }),
        "customer.number" => ("number", NORMAL, |record| {
            property(record.customer()?, "number")
        }),
        "customer.vat_id" => ("vat_id", NORMAL, |record| {
            property(record.customer()?, "vatId")
        }),
        "project.name" => ("project", MEDIUM, |record| {
            property(record.project()?, "name")
        }),
        "project.number" => ("project_number", NORMAL, |record| {
            property(record.project()?, "number")
        }),
        "project.order_number" => ("orderNumber", NORMAL, |record| {
            property(record.project()?, "orderNumber")
        }),
        "activity.name" => ("activity", MEDIUM, |record| {
            property(record.activity()?, "name")
        }),
        "activity.number" => ("activity_number", NORMAL, |record| {
            property(record.activity()?, "number")
        }),
        _ => return None,
    };
    Some(Column {
        id: name.to_owned(),
        title,
        width,
        cell,
    })
}

/// `getColumns($template, $query)`: the columns with these names, each one
/// time. Names that are not known are only in the log.
pub fn columns(names: &[String], shows_rates: bool) -> Vec<Column> {
    let mut columns = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let is_rate = RATES.contains(&name.as_str());
        if names[..index].contains(name) || (is_rate && !shows_rates) {
            continue;
        }
        if let Some(column) = column(name) {
            columns.push(column);
        } else {
            tracing::warn!(column = name, "unknown column in an export template");
        }
    }
    columns
}
