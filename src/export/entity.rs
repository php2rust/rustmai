//! `src/Export/Spreadsheet/SpreadsheetExporter.php`,
//! `src/Export/Spreadsheet/Writer/XlsxWriter.php` and the attributes
//! `Exporter\Expose` of the entities: a workbook with all properties of the
//! entities of a list.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use rust_xlsxwriter::{
    ColNum, Format, FormatAlign, Formula, RowNum, Workbook, Worksheet, XlsxError,
};
use symfony_http_kernel::exception::Throwable;
use unicode_width::UnicodeWidthChar as _;

use super::format::harmless_text;
use crate::doctrine::entity::{read, read_text, related, text};
use crate::doctrine::getters::{last_login, project_date};
use crate::error::throwable;
use crate::invoice::entity::{created_at, due_date, subtotal};
use crate::own_field::{self, Location, Owner};
use crate::user::entity::preference as stored_preference;
use crate::user::{display_name_of, language_of, preference, roles_of, timezone_of};

/// The name that `PhpSpreadsheet` gives to a sheet.
pub(super) const SHEET_NAME: &str = "Worksheet";
const SECONDS_PER_DAY: i64 = 86_400;
/// The days from the first day of a workbook to the year 1970.
const DAYS_BEFORE_1970: i64 = 25_569;
const DATE_FORMAT: &str = "yyyy-mm-dd";
const DATE_TIME_FORMAT: &str = "yyyy-mm-dd hh:mm";
const DURATION_FORMAT: &str = "[hh]:mm";
/// The largest whole number that a cell can show with all its digits.
const LARGEST_NUMBER: f64 = 999_999_999_999_999.0;
/// The width of the space that `rust_xlsxwriter` adds to a column.
pub const COLUMN_SPACE: f64 = 5.0 / 7.0;

/// The formatter of a column (`src/Export/Spreadsheet/CellFormatter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Boolean,
    /// Some seconds.
    Duration,
    /// A day with its time.
    DateTime,
    /// Some texts.
    List,
    /// A day, without its time.
    Date,
    /// A number, which has no formatter.
    Number,
}

/// `ColumnDefinition`: a property that the file shows.
#[derive(Debug, Clone, Copy)]
pub struct Column {
    pub property: &'static str,
    /// The name of the title.
    pub label: &'static str,
    pub kind: Kind,
    /// A user with one of these permissions for the entity sees the value.
    /// Without any name here, each user sees it.
    pub permissions: &'static [&'static str],
    /// Gets the value of the property.
    pub read: Reader,
}

/// Gets the value of a property.
pub type Reader = fn(&Object, &str) -> Result<Value, Thrown>;

impl Column {
    /// A column with the value of the property.
    pub const fn new(property: &'static str, label: &'static str, kind: Kind) -> Self {
        Self {
            property,
            label,
            kind,
            permissions: &[],
            read,
        }
    }

    /// A column with the value of the property.
    pub const fn text(property: &'static str, label: &'static str) -> Self {
        Self::new(property, label, Kind::Text)
    }

    const fn date(property: &'static str, label: &'static str) -> Self {
        Self {
            read: project_date,
            ..Self::new(property, label, Kind::Date)
        }
    }

    const fn with_permissions(self, permissions: &'static [&'static str]) -> Self {
        Self {
            permissions,
            ..self
        }
    }
}

/// The columns for `App\Entity\Customer`.
pub const CUSTOMER_COLUMNS: [Column; 30] = [
    Column::new("id", "id", Kind::Number),
    Column::text("name", "name"),
    Column::text("company", "company"),
    Column::text("number", "number"),
    Column::text("vatId", "vat_id"),
    Column::text("address", "address"),
    Column::text("contact", "contact"),
    Column::text("email", "email"),
    Column::text("phone", "phone"),
    Column::text("mobile", "mobile"),
    Column::text("fax", "fax"),
    Column::text("homepage", "homepage"),
    Column::text("addressLine1", "address_line1"),
    Column::text("addressLine2", "address_line2"),
    Column::text("addressLine3", "address_line3"),
    Column::text("postCode", "postcode"),
    Column::text("city", "city"),
    Column::text("country", "country"),
    Column::text("language", "language"),
    Column::text("currency", "currency"),
    Column::text("timezone", "timezone"),
    Column::new("budget", "budget", Kind::Number).with_permissions(&["budget"]),
    Column::new("timeBudget", "timeBudget", Kind::Duration).with_permissions(&["time"]),
    Column::text("budgetType", "budgetType").with_permissions(&["time", "budget"]),
    Column::text("color", "color"),
    Column::new("visible", "visible", Kind::Boolean),
    Column::text("comment", "comment"),
    Column::new("billable", "billable", Kind::Boolean),
    Column::text("invoiceEmail", "invoice_email"),
    Column::text("buyerReference", "buyerReference"),
];

/// The name of the customer of a project.
fn customer_name(project: &Object, _: &str) -> Result<Value, Thrown> {
    match related(project, "customer")? {
        Some(customer) => read(&customer, "name"),
        None => Ok(Value::Null),
    }
}

/// The columns for `App\Entity\Project`.
pub const PROJECT_COLUMNS: [Column; 16] = [
    Column::new("id", "id", Kind::Number),
    Column::text("name", "name"),
    Column {
        read: customer_name,
        ..Column::text("customer", "customer")
    },
    Column::text("orderNumber", "orderNumber"),
    Column::date("orderDate", "orderDate"),
    Column::date("start", "project_start"),
    Column::date("end", "project_end"),
    Column::date("lockedUntil", "project_locked_until"),
    Column::new("budget", "budget", Kind::Number).with_permissions(&["budget"]),
    Column::new("timeBudget", "timeBudget", Kind::Duration).with_permissions(&["time"]),
    Column::text("budgetType", "budgetType").with_permissions(&["time", "budget"]),
    Column::text("color", "color"),
    Column::new("visible", "visible", Kind::Boolean),
    Column::text("comment", "comment"),
    Column::new("billable", "billable", Kind::Boolean),
    Column::text("number", "project_number"),
];

/// The name of the project of an activity.
fn project_name(activity: &Object, _: &str) -> Result<Value, Thrown> {
    match related(activity, "project")? {
        Some(project) => read(&project, "name"),
        None => Ok(Value::Null),
    }
}

/// The columns for `App\Entity\Activity`.
pub const ACTIVITY_COLUMNS: [Column; 11] = [
    Column::new("id", "id", Kind::Number),
    Column::text("name", "name"),
    Column {
        read: project_name,
        ..Column::text("project", "project")
    },
    Column::new("budget", "budget", Kind::Number).with_permissions(&["budget"]),
    Column::new("timeBudget", "timeBudget", Kind::Duration).with_permissions(&["time"]),
    Column::text("budgetType", "budgetType").with_permissions(&["time", "budget"]),
    Column::text("color", "color"),
    Column::new("visible", "visible", Kind::Boolean),
    Column::text("comment", "comment"),
    Column::new("billable", "billable", Kind::Boolean),
    Column::text("number", "activity_number"),
];

/// A property of the customer of an invoice.
fn of_customer(invoice: &Object, property: &str) -> Result<Value, Thrown> {
    let Some(customer) = related(invoice, "customer")? else {
        return Ok(Value::Null);
    };
    let is_number = property == "customerNumber";
    read(&customer, if is_number { "number" } else { "name" })
}

/// The columns for `App\Entity\Invoice`.
pub const INVOICE_COLUMNS: [Column; 17] = [
    Column::new("id", "id", Kind::Number),
    Column {
        read: |invoice, _| Ok(date_value(created_at(invoice)?)),
        ..Column::new("createdAt", "date", Kind::DateTime)
    },
    Column::text("invoiceNumber", "invoice.number"),
    Column::text("status", "status"),
    Column {
        read: of_customer,
        ..Column::text("customer", "customer")
    },
    Column {
        read: |invoice, _| subtotal(invoice).map(Value::Float),
        ..Column::new("subtotal", "invoice.subtotal", Kind::Number)
    },
    Column::new("total", "total_rate", Kind::Number),
    Column::new("tax", "invoice.tax", Kind::Number),
    Column::text("currency", "currency"),
    Column::new("vat", "tax_rate", Kind::Number),
    Column::new("dueDays", "due_days", Kind::Number),
    Column {
        read: |invoice, _| Ok(date_value(due_date(invoice)?)),
        ..Column::new("dueDate", "invoice.due_days", Kind::DateTime)
    },
    Column::new("paymentDate", "invoice.payment_date", Kind::Date),
    Column {
        read: |invoice, _| {
            let user = related(invoice, "user")?;
            let name = user.map(|user| display_name_of(&user)).transpose()?;
            Ok(name.map_or(Value::Null, Value::from))
        },
        ..Column::text("user", "username")
    },
    Column::text("invoiceFilename", "file"),
    Column {
        read: of_customer,
        ..Column::text("customerNumber", "number")
    },
    Column::text("comment", "comment"),
];

/// A date as a value.
fn date_value(date: Option<DateTimeImmutable>) -> Value {
    date.map_or(Value::Null, DateTime::object)
}

/// `getRoles()`.
fn roles(user: &Object, _: &str) -> Result<Value, Thrown> {
    let roles = roles_of(user)?.into_iter().map(Value::from);
    Ok(Value::Array(PhpArray::list(roles)))
}

/// The columns for `App\Entity\User`.
pub const USER_COLUMNS: [Column; 13] = [
    Column::new("id", "id", Kind::Number),
    Column::text("username", "username"),
    Column::text("alias", "alias"),
    Column::text("title", "title"),
    Column::text("email", "email"),
    Column {
        read: last_login,
        ..Column::new("lastLogin", "lastLogin", Kind::DateTime)
    },
    Column {
        read: |user, _| language_of(user).map(Value::from),
        ..Column::text("language", "language")
    },
    Column {
        read: |user, _| timezone_of(user).map(Value::from),
        ..Column::text("timezone", "timezone")
    },
    Column::new("enabled", "active", Kind::Boolean),
    Column::new("registeredAt", "profile.registration_date", Kind::DateTime),
    Column {
        read: roles,
        ..Column::new("roles", "roles", Kind::List)
    },
    Column::text("color", "color"),
    Column::text("accountNumber", "account_number"),
];

/// The columns that plugins add.
#[derive(Debug, Clone, Copy)]
pub enum Extra {
    Fields(Owner, Location),
    Preferences,
    Nothing,
}

impl Extra {
    /// The own fields or the preferences of a user that the file shows.
    fn columns(self) -> Result<Vec<Object>, Thrown> {
        let (columns, visible) = match self {
            Self::Fields(owner, location) => (own_field::columns(owner, location)?, "visible"),
            Self::Preferences => (preference::columns(Location::Export)?, "enabled"),
            Self::Nothing => return Ok(Vec::new()),
        };
        let mut shown = Vec::new();
        for column in columns {
            if read(&column, visible)?.is_truthy() {
                shown.push(column);
            }
        }
        Ok(shown)
    }

    fn label(self, column: &Object) -> Result<String, Thrown> {
        match self {
            Self::Fields(..) => own_field::label(column),
            Self::Preferences => preference::label(column),
            Self::Nothing => Ok(String::new()),
        }
    }

    /// The value that an entity has for the column.
    fn value(self, entity: &Object, column: &Object) -> Result<Value, Thrown> {
        let name = read_text(column, "name")?;
        let value = match self {
            Self::Fields(..) => own_field::field(entity, &name)?
                .as_ref()
                .map(own_field::value),
            Self::Preferences => stored_preference(entity, &name)?
                .as_ref()
                .map(preference::value),
            Self::Nothing => None,
        };
        value.unwrap_or(Ok(Value::Null))
    }
}

/// The value of a cell.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    /// Some seconds.
    Duration(i64),
    Date {
        format: &'static str,
        /// The days since the first day of a workbook.
        days: f64,
        /// The text that a program shows.
        shown: String,
    },
}

impl Cell {
    /// The cell for a value of an entity. `None` is a value that the user
    /// must not see.
    pub fn new(kind: Kind, value: Option<&Value>) -> Self {
        let Some(value) = value else {
            return Self::Empty;
        };
        match kind {
            Kind::Duration => Self::Duration(to_int(value)),
            _ if value.is_null() => Self::Empty,
            Kind::Date => Self::of_date(value, DATE_FORMAT, "Y-m-d"),
            Kind::DateTime => Self::of_date(value, DATE_TIME_FORMAT, "Y-m-d H:i"),
            Kind::List => {
                let texts = match value {
                    Value::Array(values) => values.values().filter_map(text).collect(),
                    _ => Vec::new(),
                };
                Self::of_text(&texts.join(";"))
            }
            Kind::Boolean => Self::Bool(value.is_truthy()),
            Kind::Number => Self::Number(to_float(value)),
            Kind::Text => Self::of_text(&harmless_text(&text(value).unwrap_or_default())),
        }
    }

    /// The cell for a date, with its format in the file and that of PHP.
    fn of_date(value: &Value, format: &'static str, shown: &str) -> Self {
        date_of(value).map_or(Self::Empty, |date| Self::Date {
            format,
            days: days_of(&date),
            shown: date.format(shown),
        })
    }

    /// `DefaultValueBinder::bindValue()`: a text with a number becomes a
    /// number, if it does not lose digits.
    fn of_text(text: &str) -> Self {
        match number_in(text) {
            Some(number) => Self::Number(number),
            // An XML parser reads each line end as a line feed.
            None => Self::Text(text.replace("\r\n", "\n").replace('\r', "\n")),
        }
    }

    /// The text that a program shows in the cell.
    pub fn shown(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text(text) => text.clone(),
            Self::Number(number) => shown_number(*number),
            Self::Date { shown, .. } => shown.clone(),
            Self::Bool(value) => value.to_string().to_uppercase(),
            Self::Duration(seconds) => {
                let minutes = seconds / 60;
                format!("{:02}:{:02}", minutes / 60, minutes % 60)
            }
        }
    }
}

/// `StringHelper::convertToString($value)`: PHP gives 14 digits of a number,
/// and here the fraction has 14 digits of its own. An integer has all digits.
pub(super) fn shown_number(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() <= LARGEST_NUMBER {
        return number.to_string();
    }
    let string = |number| text(&Value::Float(number)).unwrap_or_default();
    let shown = string(number);
    let whole = number.abs().floor();
    let fraction = string(number.abs() - whole);
    let digits = fraction.strip_prefix("0.");
    let is_scientific = |text: &str| text.contains(|letter: char| letter.is_ascii_alphabetic());
    match digits {
        Some(digits) if !is_scientific(&shown) && !is_scientific(digits) => {
            let sign = if number < 0.0 { "-" } else { "" };
            format!("{sign}{}.{digits}", string(whole))
        }
        _ => shown,
    }
}

/// `Date::PHPToExcel()`: the days since 30 December 1899 where the date is.
fn days_of(date: &DateTimeImmutable) -> f64 {
    let seconds = date.get_timestamp() + i64::from(date.get_offset());
    let number = |value| to_float(&Value::Int(value));
    number(DAYS_BEFORE_1970) + number(seconds) / number(SECONDS_PER_DAY)
}

/// The number that is the whole text, if a cell can hold it.
pub(super) fn number_in(text: &str) -> Option<f64> {
    let is_number = text
        .chars()
        .all(|letter| letter.is_ascii_digit() || ".eE+-".contains(letter));
    let starts_with_zero = text.starts_with('0') && text.len() > 1 && !text.starts_with("0.");
    if !is_number || starts_with_zero {
        return None;
    }
    let number: f64 = text.parse().ok()?;
    let is_whole = !text.contains(['.', 'e', 'E']);
    let is_too_long = is_whole && number > LARGEST_NUMBER;
    (number.is_finite() && !is_too_long).then_some(number)
}

/// `Font::calculateColumnWidth()` for Calibri with 11 points: the width that
/// a text needs. A title also has space for the button of the filter.
pub fn width(text: &str, is_title: bool) -> f64 {
    // The width of a letter in pixels, and of the space around the text.
    let pixels = |letters: usize| {
        let letters = i64::try_from(letters).unwrap_or(i64::MAX);
        (to_float(&Value::Int(letters)) * 8.26).floor()
    };
    let space = pixels(if is_title { 3 } else { 1 });
    // As in `mb_strwidth()`, a letter has one or two columns.
    let columns = |line: &str| {
        let widths = line.chars().map(|letter| letter.width() == Some(2));
        widths.map(|is_wide| if is_wide { 2 } else { 1 }).sum()
    };
    let longest = text.split('\n').map(columns).max().unwrap_or(0);
    // This font has 64 pixels in a column with the default width.
    let width = (pixels(longest) + space) * 9.140_625 / 64.0;
    // The original first rounds to four digits, and then to three.
    ((width * 10_000.0).round() / 10.0).round() / 1000.0
}

/// The titles and the cells of a file.
#[derive(Debug, Clone)]
pub struct Table {
    /// The translated titles.
    pub titles: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    /// Reads the cells of the entities. `translate` gives the title for a
    /// label, and `is_granted` tells if the user has a permission for an
    /// entity.
    ///
    /// # Errors
    ///
    /// What the two functions or the database report.
    pub fn new(
        columns: &[Column],
        extra: Extra,
        entities: &[Object],
        translate: impl Fn(&str) -> Result<String, Throwable>,
        is_granted: impl Fn(&str, &Object) -> Result<bool, Throwable>,
    ) -> Result<Self, Throwable> {
        let is_visible = |column: &Column, entity: &Object| {
            for permission in column.permissions {
                if is_granted(permission, entity)? {
                    return Ok(true);
                }
            }
            Ok::<_, Throwable>(column.permissions.is_empty())
        };
        let cell = |column: &Column, entity: &Object| {
            if !is_visible(column, entity)? {
                return Ok(Cell::Empty);
            }
            let value = (column.read)(entity, column.property).map_err(throwable)?;
            Ok::<_, Throwable>(Cell::new(column.kind, Some(&value)))
        };
        let added = extra.columns().map_err(throwable)?;
        let mut titles = Vec::new();
        for column in columns {
            titles.push(translate(column.label)?);
        }
        for column in &added {
            titles.push(translate(&extra.label(column).map_err(throwable)?)?);
        }
        let row = |entity: &Object| {
            let mut row = Vec::new();
            for column in columns {
                row.push(cell(column, entity)?);
            }
            for column in &added {
                let value = extra.value(entity, column).map_err(throwable)?;
                row.push(Cell::new(Kind::Text, Some(&value)));
            }
            Ok::<_, Throwable>(row)
        };
        Ok(Self {
            titles,
            rows: entities.iter().map(row).collect::<Result<_, Throwable>>()?,
        })
    }

    /// The width of a column, which its longest text needs.
    fn column_width(&self, index: usize) -> f64 {
        let title = self.titles.get(index).map(|title| width(title, true));
        let cells = self.rows.iter().filter_map(|row| row.get(index));
        let widths = cells
            .map(Cell::shown)
            .filter(|text| !text.is_empty())
            .map(|text| width(&text, false));
        title.into_iter().chain(widths).fold(0.0, f64::max)
    }
}

fn write_cell(
    sheet: &mut Worksheet,
    (row, column): (RowNum, ColNum),
    cell: &Cell,
    style: &Format,
) -> Result<(), XlsxError> {
    match cell {
        Cell::Empty => sheet.write_blank(row, column, style)?,
        Cell::Text(text) => sheet.write_string_with_format(row, column, text, style)?,
        Cell::Number(number) => sheet.write_number_with_format(row, column, *number, style)?,
        Cell::Date { days, format, .. } => {
            let style = style.clone().set_num_format(*format);
            sheet.write_number_with_format(row, column, *days, &style)?
        }
        Cell::Bool(value) => sheet.write_boolean_with_format(row, column, *value, style)?,
        Cell::Duration(seconds) => {
            let number = |value| to_float(&Value::Int(value));
            let days = number(*seconds) / number(SECONDS_PER_DAY);
            // Some programs show this result and do not calculate it again.
            let formula = Formula::new(format!("={seconds}/{SECONDS_PER_DAY}"));
            let formula = formula.set_result(days.to_string());
            let style = style.clone().set_num_format(DURATION_FORMAT);
            sheet.write_formula_with_format(row, column, formula, &style)?
        }
    };
    Ok(())
}

/// The file.
///
/// # Errors
///
/// There are too many rows.
pub fn file(table: &Table) -> Result<Vec<u8>, XlsxError> {
    let mut workbook = Workbook::new();
    let style = Format::new()
        .set_align(FormatAlign::Top)
        .set_align(FormatAlign::Left);
    let sheet = workbook.add_worksheet().set_name(SHEET_NAME)?;
    let mut last_column = 0;
    for (index, title) in table.titles.iter().enumerate() {
        let column = ColNum::try_from(index).map_err(|_| XlsxError::RowColumnLimitError)?;
        sheet.set_column_width(column, table.column_width(index) - COLUMN_SPACE)?;
        sheet.write_string(0, column, title)?;
        last_column = column;
    }
    sheet.autofilter(0, 0, 0, last_column)?;
    for (row, cells) in (1..).zip(&table.rows) {
        for (column, cell) in (0..).zip(cells) {
            write_cell(sheet, (row, column), cell, &style)?;
        }
    }
    workbook.save_to_buffer()
}
