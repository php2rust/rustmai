//! `src/Reporting/ProjectDateRange/ProjectDateRangeExporter.php` and
//! `src/Reporting/CustomerMonthlyProjects/CustomerMonthlyProjectsExporter.php`:
//! the reports about projects and customers as workbooks.

use std::collections::BTreeSet;

use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use rust_xlsxwriter::{
    ColNum, DocProperties, Format, FormatAlign, FormatBorder, RowNum, Workbook, Worksheet,
    XlsxError,
};

use super::format::hours;
use super::xlsx::{FONT_SIZE, TITLE_BACKGROUND, days};
use crate::budget::Budget;
use crate::constants::SOFTWARE;
use crate::doctrine::entity::{read, text};
use crate::reporting::customer_projects::{CustomerReport, ProjectWork};
use crate::reporting::project::CustomerProjects;
use crate::reporting::statistic::Amounts;

const DURATION_FORMAT: &str = "[hh]:mm";
const HOURS_FORMAT: &str = "0.00";
const NAME_WIDTH: u8 = 30;
const USER_WIDTH: u8 = 20;
const VALUE_WIDTH: u8 = 15;
const NARROW_VALUE_WIDTH: u8 = 12;
const TITLE_ROWS: RowNum = 2;
/// The first column with an activity. A customer and a project are before it.
const FIRST_ACTIVITY: ColNum = 2;

/// `getMoneyFormat($currency)`: how a workbook shows an amount.
pub fn money_format(currency: Option<&str>) -> String {
    let currency = currency.unwrap_or_default().to_ascii_uppercase();
    let currency: String = currency.chars().filter(char::is_ascii_uppercase).collect();
    if currency.is_empty() {
        "#,##0.00".to_owned()
    } else {
        format!("#,##0.00 \"{currency}\"")
    }
}

/// A line of the report about the projects in a month.
#[derive(Debug, Clone, Default)]
struct Line {
    /// The customer, and the project if each project has a line.
    names: Vec<String>,
    duration: i64,
    revenue: f64,
    costs: f64,
    currency: Option<String>,
}

impl Line {
    fn add(&mut self, other: &Self) {
        self.duration += other.duration;
        self.revenue += other.revenue;
        self.costs += other.costs;
    }
}

/// The lines of the report about the projects in a month.
#[derive(Debug, Clone)]
pub struct Lines {
    lines: Vec<Line>,
    /// There is one line for each customer, not for each project.
    groups_by_customer: bool,
}

/// Sorts entities by their names, as PHP compares them.
fn by_name<T>(items: &[T], entity: impl Fn(&T) -> &Object) -> Result<Vec<(Value, &T)>, Thrown> {
    let named = items
        .iter()
        .map(|item| Ok((read(entity(item), "name")?, item)));
    let mut named: Vec<_> = named.collect::<Result<_, Thrown>>()?;
    named.sort_by(|(a, _), (b, _)| compare(a, b));
    Ok(named)
}

/// The lines of the report: one for each project or for each customer.
///
/// # Errors
///
/// An entity has no name.
pub fn date_range_lines(
    customers: &[CustomerProjects<Budget>],
    groups_by_customer: bool,
) -> Result<Lines, Thrown> {
    let mut lines = Vec::new();
    for (customer, entry) in by_name(customers, |entry| &entry.customer)? {
        let customer = text(&customer).unwrap_or_default();
        let currency = text(&read(&entry.customer, "currency")?);
        let mut total = Line {
            names: vec![customer.clone()],
            currency: currency.clone(),
            ..Line::default()
        };
        for (project, budget) in by_name(&entry.projects, |budget| &budget.entity)? {
            let work = budget.period.unwrap_or_default();
            let line = Line {
                names: vec![customer.clone(), text(&project).unwrap_or_default()],
                duration: work.duration,
                revenue: work.rate_billable,
                costs: work.internal_rate,
                currency: currency.clone(),
            };
            total.add(&line);
            if !groups_by_customer {
                lines.push(line);
            }
        }
        if groups_by_customer {
            lines.push(total);
        }
    }
    Ok(Lines {
        lines,
        groups_by_customer,
    })
}

/// An empty workbook with the style of its cells.
fn workbook() -> (Workbook, Format) {
    let mut workbook = Workbook::new();
    workbook.set_properties(&DocProperties::new().set_author(SOFTWARE));
    (workbook, Format::new().set_font_size(FONT_SIZE))
}

/// Writes the names and the values of a line. `style` is the style of all its
/// cells.
fn write_line(
    sheet: &mut Worksheet,
    row: RowNum,
    line: &Line,
    shows_rates: bool,
    style: &Format,
) -> Result<(), XlsxError> {
    let mut column = 0;
    for name in &line.names {
        if name.is_empty() {
            sheet.write_blank(row, column, style)?;
        } else {
            sheet.write_string_with_format(row, column, name, style)?;
        }
        column += 1;
    }
    let format = style.clone().set_num_format(DURATION_FORMAT);
    sheet.write_number_with_format(row, column, days(line.duration), &format)?;
    if shows_rates {
        let format = money_format(line.currency.as_deref());
        let format = style.clone().set_num_format(format);
        for value in [line.revenue, line.costs, line.revenue - line.costs] {
            column += 1;
            sheet.write_number_with_format(row, column, round(value, 2), &format)?;
        }
    }
    Ok(())
}

/// The report about the projects in a month. `translate` gives the texts in
/// the language of the user.
///
/// # Errors
///
/// A text is too long for a cell, or there are too many rows.
pub fn date_range_file(
    lines: &Lines,
    shows_rates: bool,
    translate: impl Fn(&str) -> String,
) -> Result<Vec<u8>, XlsxError> {
    let Lines {
        lines,
        groups_by_customer,
    } = lines;
    let mut titles = vec!["customer"];
    if !groups_by_customer {
        titles.push("project");
    }
    let name_columns = titles.len();
    titles.push("duration");
    if shows_rates {
        titles.extend(["revenue", "costs", "profit"]);
    }
    let (mut workbook, style) = workbook();
    let sheet = workbook.add_worksheet();
    sheet.set_freeze_panes(1, 0)?;
    let title_style = style
        .clone()
        .set_bold()
        .set_background_color(TITLE_BACKGROUND)
        .set_border_bottom(FormatBorder::Thin);
    let mut last_column = 0;
    for (column, title) in (0..).zip(&titles) {
        let is_name = usize::from(column) < name_columns;
        sheet.set_column_width(column, if is_name { NAME_WIDTH } else { VALUE_WIDTH })?;
        sheet.write_string_with_format(0, column, translate(title), &title_style)?;
        last_column = column;
    }

    let mut names = vec![translate("sum.total")];
    names.resize(name_columns, String::new());
    let mut total = Line {
        names,
        ..Line::default()
    };
    let mut last_row = 0;
    for line in lines {
        last_row += 1;
        write_line(sheet, last_row, line, shows_rates, &style)?;
        total.add(line);
    }
    sheet.autofilter(0, 0, last_row, last_column)?;
    // The sum of more than one currency has none.
    let currencies: BTreeSet<_> = lines.iter().map(|line| line.currency.as_ref()).collect();
    if let (1, Some(currency)) = (currencies.len(), currencies.first()) {
        total.currency = currency.cloned();
    }
    let style = style.set_bold().set_border_top(FormatBorder::Thin);
    write_line(sheet, last_row + 1, &total, shows_rates, &style)?;
    workbook.save_to_buffer()
}

/// The value that the report about the projects of customers sums up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SumType {
    Duration,
    Rate,
    InternalRate,
}

impl SumType {
    /// The type with a name of the form.
    pub fn new(name: &str) -> Self {
        match name {
            "rate" => Self::Rate,
            "internalRate" => Self::InternalRate,
            _ => Self::Duration,
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Duration => "duration",
            Self::Rate => "revenue",
            Self::InternalRate => "costs",
        }
    }

    fn value(self, amounts: Amounts) -> f64 {
        match self {
            Self::Duration => hours(amounts.duration),
            Self::Rate => round(amounts.rate, 2),
            Self::InternalRate => round(amounts.internal_rate, 2),
        }
    }

    fn format(self, currency: Option<&str>) -> String {
        match self {
            Self::Duration => HOURS_FORMAT.to_owned(),
            Self::Rate | Self::InternalRate => money_format(currency),
        }
    }
}

/// The workbook about the projects of customers. Each activity has three
/// columns: the user, the value and the sum.
struct CustomerSheet<'a> {
    sheet: &'a mut Worksheet,
    activities: &'a [(i64, String)],
    kind: SumType,
    style: Format,
    last_column: ColNum,
}

impl CustomerSheet<'_> {
    /// The columns with the users of the activities.
    fn columns(&self) -> impl Iterator<Item = (ColNum, &(i64, String))> + use<'_> {
        (FIRST_ACTIVITY..).step_by(3).zip(self.activities)
    }

    /// One value for some rows of a column.
    fn write_sum(
        &mut self,
        [first, last]: [RowNum; 2],
        column: ColNum,
        amounts: Amounts,
        format: &Format,
    ) -> Result<(), XlsxError> {
        if last > first {
            let empty = Format::new();
            self.sheet
                .merge_range(first, column, last, column, "", &empty)?;
        }
        let value = self.kind.value(amounts);
        self.sheet
            .write_number_with_format(first, column, value, format)?;
        Ok(())
    }

    fn write_titles(&mut self, translate: &impl Fn(&str) -> String) -> Result<(), XlsxError> {
        let style = self.style.clone().set_bold().set_align(FormatAlign::Center);
        let style = style.set_align(FormatAlign::VerticalCenter);
        let style = style.set_background_color(TITLE_BACKGROUND);
        let value = translate(self.kind.title());
        let (user, sum) = (translate("user"), translate("sum.total"));
        let last = TITLE_ROWS - 1;
        for (column, title) in [
            (0, translate("customer")),
            (1, translate("project")),
            (self.last_column, value.clone()),
        ] {
            self.sheet
                .merge_range(0, column, last, column, &title, &style)?;
        }
        let columns: Vec<_> = self
            .columns()
            .map(|(column, (_, name))| (column, name.clone()))
            .collect();
        for (column, name) in columns {
            self.sheet
                .merge_range(0, column, 0, column + 2, &name, &style)?;
            for (column, title) in (column..).zip([&user, &value, &sum]) {
                self.sheet
                    .write_string_with_format(last, column, title, &style)?;
            }
        }
        Ok(())
    }

    fn write_customer(&mut self, row: RowNum, name: &str) -> Result<(), XlsxError> {
        let style = self
            .style
            .clone()
            .set_bold()
            .set_border_top(FormatBorder::Thin);
        self.sheet.write_string_with_format(row, 0, name, &style)?;
        for column in 1..=self.last_column {
            self.sheet.write_blank(row, column, &style)?;
        }
        Ok(())
    }

    /// Writes the rows of a project and gives the number of the next row.
    fn write_project(&mut self, row: RowNum, project: &ProjectWork) -> Result<RowNum, XlsxError> {
        let format = self.kind.format(project.currency.as_deref());
        let format = self.style.clone().set_num_format(format);
        let format = format.set_align(FormatAlign::VerticalCenter);
        let count = RowNum::try_from(project.max_users().max(1));
        let next = row + count.map_err(|_| XlsxError::RowColumnLimitError)?;
        let rows = [row, next - 1];

        let name_style = self
            .style
            .clone()
            .set_bold()
            .set_align(FormatAlign::VerticalCenter);
        if next - 1 > row {
            self.sheet
                .merge_range(row, 1, next - 1, 1, "", &Format::new())?;
        }
        let name = &project.entry.name;
        self.sheet
            .write_string_with_format(row, 1, name, &name_style)?;
        let columns: Vec<_> = self
            .columns()
            .map(|(column, (id, _))| (column, *id))
            .collect();
        for (column, id) in columns {
            let work = project.activities.iter().find(|work| work.entry.id == id);
            let Some(work) = work else {
                continue;
            };
            for (row, user) in (row..).zip(&work.users) {
                self.sheet
                    .write_string_with_format(row, column, &user.name, &self.style)?;
                let value = self.kind.value(user.amounts);
                self.sheet
                    .write_number_with_format(row, column + 1, value, &format)?;
            }
            self.write_sum(rows, column + 2, work.entry.amounts, &format)?;
        }
        self.write_sum(rows, self.last_column, project.entry.amounts, &format)?;
        Ok(next)
    }
}

/// The report about the projects of customers. `translate` gives the texts in
/// the language of the user.
///
/// # Errors
///
/// A text is too long for a cell, or there are too many rows or columns.
pub fn customer_file(
    report: &CustomerReport,
    kind: SumType,
    translate: impl Fn(&str) -> String,
) -> Result<Vec<u8>, XlsxError> {
    let count = ColNum::try_from(report.activities.len());
    let count = count.map_err(|_| XlsxError::RowColumnLimitError)?;
    let last_column = count
        .checked_mul(3)
        .and_then(|count| count.checked_add(FIRST_ACTIVITY));
    let last_column = last_column.ok_or(XlsxError::RowColumnLimitError)?;
    let (mut workbook, style) = workbook();
    let sheet = workbook.add_worksheet();
    sheet.set_freeze_panes(TITLE_ROWS, FIRST_ACTIVITY)?;
    for column in 0..=last_column {
        let width = match column {
            0 | 1 => NAME_WIDTH,
            _ if column < last_column && (column - FIRST_ACTIVITY).is_multiple_of(3) => USER_WIDTH,
            _ => NARROW_VALUE_WIDTH,
        };
        sheet.set_column_width(column, width)?;
    }
    let mut sheet = CustomerSheet {
        sheet,
        activities: &report.activities,
        kind,
        style,
        last_column,
    };
    sheet.write_titles(&translate)?;

    let key = |project: &ProjectWork| {
        Value::from(format!("{}_{}", project.customer_name, project.customer))
    };
    let mut projects: Vec<_> = report.projects.iter().collect();
    projects.sort_by(|a, b| compare(&key(a), &key(b)));
    let (mut row, mut customer) = (TITLE_ROWS, None);
    for project in projects {
        if customer != Some(project.customer) {
            customer = Some(project.customer);
            sheet.write_customer(row, &project.customer_name)?;
            row += 1;
        }
        row = sheet.write_project(row, project)?;
    }
    workbook.save_to_buffer()
}
