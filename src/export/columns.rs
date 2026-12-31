//! `src/Export/ColumnConverter.php`: the columns that a file can have.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

use super::Cell;
use super::format::{harmless_text, hours, two_decimals};
use crate::doctrine::entity::{read, read_text, text};
use crate::own_field::{self, Location, Owner};
use crate::timesheet::record::Timesheet;
use crate::user;
use crate::user::entity::preference as stored_preference;
use crate::user::preference;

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
#[derive(Clone)]
pub(super) enum ReadCell {
    Known(fn(&Timesheet) -> Result<Cell, Thrown>),
    /// A field or a preference that a plugin defines.
    Own(Arc<OwnColumn>),
}

impl ReadCell {
    pub(super) fn read(&self, record: &Timesheet) -> Result<Cell, Thrown> {
        match self {
            Self::Known(read) => read(record),
            Self::Own(column) => Ok(text(&column.value(record)?).into()),
        }
    }
}

impl fmt::Debug for ReadCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReadCell")
    }
}

/// The entity that has an own field, or the user with a preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Record,
    Customer,
    Project,
    Activity,
    User,
}

impl Source {
    const ALL: [Self; 5] = [
        Self::Record,
        Self::Customer,
        Self::Project,
        Self::Activity,
        Self::User,
    ];

    /// The start of the names of the columns, and the group in the form.
    pub const fn group(self) -> &'static str {
        match self {
            Self::Record => "timesheet",
            Self::Customer => "customer",
            Self::Project => "project",
            Self::Activity => "activity",
            Self::User => "user",
        }
    }

    /// The fields or the preferences that plugins show in a file.
    ///
    /// # Errors
    ///
    /// What a plugin reports.
    pub fn fields(self) -> Result<Vec<Object>, Thrown> {
        let owner = match self {
            Self::Record => Owner::Timesheet,
            Self::Customer => Owner::Customer,
            Self::Project => Owner::Project,
            Self::Activity => Owner::Activity,
            Self::User => return preference::columns(Location::Export),
        };
        own_field::columns(owner, Location::Export)
    }

    fn entity(self, record: &Timesheet) -> Result<Option<Object>, Thrown> {
        match self {
            Self::Record => Ok(Some(record.object().clone())),
            Self::Customer => record.customer(),
            Self::Project => record.project(),
            Self::Activity => record.activity(),
            Self::User => record.user(),
        }
    }
}

/// A column with a field or a preference that a plugin defines.
#[derive(Debug, Clone)]
pub struct OwnColumn {
    pub source: Source,
    /// The name in a template.
    pub id: String,
    pub label: String,
    name: String,
}

impl OwnColumn {
    fn value(&self, record: &Timesheet) -> Result<Value, Thrown> {
        let Some(entity) = self.source.entity(record)? else {
            return Ok(Value::Null);
        };
        let value = if self.source == Source::User {
            stored_preference(&entity, &self.name)?
                .as_ref()
                .map(preference::value)
        } else {
            own_field::field(&entity, &self.name)?
                .as_ref()
                .map(own_field::value)
        };
        value.unwrap_or(Ok(Value::Null))
    }
}

/// The columns that plugins add.
///
/// # Errors
///
/// What a plugin reports.
pub fn own_columns() -> Result<Vec<OwnColumn>, Thrown> {
    let mut columns = Vec::new();
    for source in Source::ALL {
        for field in source.fields()? {
            let (name, label) = if source == Source::User {
                (read_text(&field, "name")?, preference::label(&field)?)
            } else {
                (own_field::name(&field)?, own_field::label(&field)?)
            };
            columns.push(OwnColumn {
                source,
                id: format!("{}.meta.{name}", source.group()),
                label,
                name,
            });
        }
    }
    Ok(columns)
}

/// A column of a file.
#[derive(Debug, Clone)]
pub struct Column {
    /// The name in a template.
    pub id: String,
    /// The message with the title.
    pub title: Cow<'static, str>,
    /// The width in characters.
    pub width: u8,
    /// Reads the cell of a record.
    pub(super) cell: ReadCell,
}

impl Column {
    /// `getName()`. Only the name of an own field is not its title.
    pub fn name(&self) -> &str {
        match &self.cell {
            ReadCell::Known(_) => &self.title,
            ReadCell::Own(_) => &self.id,
        }
    }

    /// The last row has the sum of the column.
    pub fn has_total(&self) -> bool {
        ["duration", "rate", "internalRate"].contains(&&*self.title)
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
                return Ok(PhpArray::list(record.tag_names()?.into_iter().map(Value::from)).into());
            }
            _ => {}
        }
        Ok(match self.cell.read(record)? {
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
    Ok(Cell::Text(record.tag_names()?.join(", ")))
}

/// The column with this name.
fn column(name: &str) -> Option<Column> {
    let id = name.to_owned();
    let column = |title, width, cell| {
        Some(Column {
            id,
            title: Cow::Borrowed(title),
            width,
            cell: ReadCell::Known(cell),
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

/// Reads the value of a record for a column.
type ReadRelated = fn(&Timesheet) -> Result<Cell, Thrown>;

/// The column with this name, for an entity that belongs to the record.
fn related_column(name: &str) -> Option<Column> {
    let (title, width, cell): (_, _, ReadRelated) = match name {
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
        title: Cow::Borrowed(title),
        width,
        cell: ReadCell::Known(cell),
    })
}

/// `getColumns($template, $query)`: the columns with these names, each one
/// time. Names that are not known are only in the log.
///
/// # Errors
///
/// What a plugin reports.
pub fn columns(names: &[String], shows_rates: bool) -> Result<Vec<Column>, Thrown> {
    let own = own_columns()?;
    let mut columns = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let is_rate = RATES.contains(&name.as_str());
        if names[..index].contains(name) || (is_rate && !shows_rates) {
            continue;
        }
        if let Some(column) = column(name) {
            columns.push(column);
        } else if let Some(own) = own.iter().find(|column| column.id == *name) {
            columns.push(Column {
                id: name.clone(),
                title: Cow::Owned(own.label.clone()),
                width: NORMAL,
                cell: ReadCell::Own(Arc::new(own.clone())),
            });
        } else {
            tracing::warn!(column = name, "unknown column in an export template");
        }
    }
    Ok(columns)
}
