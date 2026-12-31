//! `Export/OdtExportRenderer.php`, `Export/ExportRendererRegistrar.php` and
//! `Export/ExportDataBuilder.php`: each template is a format for a list of time
//! records.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use kimai_rs::controller::attachment;
use kimai_rs::doctrine::entity::{read, read_text, related};
use kimai_rs::error::throwable;
use kimai_rs::export::{OwnExport, OwnExporter};
use kimai_rs::format;
use kimai_rs::invoice::entry::Entry;
use kimai_rs::invoice::item::Item;
use kimai_rs::invoice::model::Model;
use kimai_rs::timesheet::duration;
use kimai_rs::timesheet::record::{Timesheet, elements};
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::string::strnatcasecmp;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use crate::document::{self, CONTENT_TYPE, EXTENSION};
use crate::library::export_templates;

/// The values of a record that show money.
const RATES: [&str; 2] = ["entry.rate", "entry.total"];

/// `OdtExportRenderer`: the format for one template.
struct Format {
    path: PathBuf,
}

/// `configure($serviceExport)`.
pub(crate) fn formats() -> Vec<Arc<dyn OwnExporter>> {
    let formats = export_templates().into_iter();
    formats.map(|path| Arc::new(Format { path }) as _).collect()
}

impl Format {
    /// The name of the file without its extension.
    fn name(&self) -> String {
        let name = self.path.file_stem().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

impl OwnExporter for Format {
    /// `odt-timesheet` for `Timesheet.odt`.
    fn id(&self) -> String {
        let name = self.name().to_ascii_lowercase();
        let mut id = String::new();
        let mut was_other = false;
        for letter in name.chars() {
            let is_other = !matches!(letter, 'a'..='z' | '0'..='9' | '_' | '-');
            if !is_other {
                id.push(letter);
            } else if !was_other {
                id.push('-');
            }
            was_other = is_other;
        }
        format!("odt-{}", id.trim_matches('-'))
    }

    fn title(&self) -> String {
        self.name().replace(['-', '_'], " ")
    }

    fn group(&self) -> &'static str {
        EXTENSION
    }

    fn render(&self, export: &OwnExport<'_>) -> Result<Response, Throwable> {
        let shows_rates = shows_rates(export)?;
        export.services.prepare_user()?;
        let content = || -> Result<_, Thrown> {
            let template = fs::read(&self.path).map_err(|error| {
                Thrown::new("RuntimeException", format!("{}: {error}", self.name()), 0)
            })?;
            let (values, rows) = values(export, shows_rates)?;
            let content = document::render(&template, &values, &rows)?;
            Ok((content, export.file_name()?))
        };
        let (content, name) = content().map_err(throwable)?;
        attachment(content, &format!("{name}.{EXTENSION}"), CONTENT_TYPE)
    }
}

/// `canSeeRates($query)`: also a console command can see them.
fn shows_rates(export: &OwnExport<'_>) -> Result<bool, Throwable> {
    let services = export.services;
    if services.user()?.is_none() {
        return Ok(true);
    }
    services.is_granted(if export.query.user.is_some() {
        "view_rate_own_timesheet"
    } else {
        "view_rate_other_timesheet"
    })
}

/// `hiddenFieldNames($exportItems)`: the names of the custom fields that the
/// users do not see.
fn hidden_fields(records: &[Timesheet]) -> Result<HashSet<String>, Thrown> {
    let mut hidden = HashSet::new();
    for record in records {
        for field in elements(&read(record.object(), "meta")?)? {
            if !read(&field, "visible")?.is_truthy() {
                hidden.insert(format!("entry.meta.{}", read_text(&field, "name")?));
            }
        }
    }
    Ok(hidden)
}

/// `build($exportItems, $query)`: the values of the document and those of each
/// record.
fn values(export: &OwnExport<'_>, shows_rates: bool) -> Result<(PhpArray, Vec<PhpArray>), Thrown> {
    let entries = export.records.iter().cloned().map(Entry::of_record);
    let services = export.services;
    let model = Model::of_records(
        (&services.database, &services.configuration),
        export.user.locale(),
        export.query.clone(),
        entries.collect::<Result<_, _>>()?,
    )?;
    let hidden = hidden_fields(export.records)?;
    let rows = model.items.iter().map(|item| {
        let mut values = PhpArray::new();
        for (key, value) in model.item_values(item)?.iter() {
            let name = String::from_utf8_lossy(&key.bytes()).into_owned();
            let is_secret = !shows_rates && RATES.iter().any(|rate| name.starts_with(rate));
            if !hidden.contains(&name) {
                let value = if is_secret { "".into() } else { value.clone() };
                values.insert(key.clone(), value);
            }
        }
        Ok(values)
    });
    let rows = rows.collect::<Result<_, Thrown>>()?;
    Ok((document_values(export, &model, shows_rates)?, rows))
}

/// The customer of a line.
fn customer_of(item: &Item) -> Result<Option<Object>, Thrown> {
    let project = item.project.as_ref();
    let customer = project.map(|project| related(project, "customer"));
    Ok(customer.transpose()?.flatten())
}

/// `currency($items)`: the currency of all records, if it is the same.
fn currency_of(items: &[Item]) -> Result<Option<String>, Thrown> {
    let mut currencies = BTreeSet::new();
    for item in items {
        if let Some(customer) = customer_of(item)? {
            currencies.insert(read_text(&customer, "currency")?);
        }
    }
    let currency = currencies.pop_first();
    Ok(currency.filter(|_| currencies.is_empty()))
}

/// `names($items, $nameOf)`: the names in their order, without a second one.
fn names(
    items: &[Item],
    name_of: impl Fn(&Item) -> Result<Option<String>, Thrown>,
) -> Result<Value, Thrown> {
    let mut names: Vec<String> = Vec::new();
    for item in items {
        if let Some(name) = name_of(item)?.filter(|name| !name.is_empty())
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names.sort_by(|a, b| strnatcasecmp(a.as_bytes(), b.as_bytes()));
    Ok(names.join(", ").into())
}

/// `documentValues()`.
fn document_values(
    export: &OwnExport<'_>,
    model: &Model<'_>,
    shows_rates: bool,
) -> Result<PhpArray, Thrown> {
    let locale = &model.format_language;
    let timezone = export.user.timezone();
    let date = |date: &DateTimeImmutable| format::date_short(locale, timezone, date);
    let [begin, end] = model.period();
    let items = &model.items;
    let seconds = model.sums.time_worked;
    let currency = currency_of(items)?;
    let total = model.sums.subtotal;
    let money = |with_currency| -> Result<Value, Thrown> {
        if !shows_rates {
            return Ok("".into());
        }
        let text = format::money(locale, total, currency.as_deref(), with_currency)?;
        Ok(text.unwrap_or_default().into())
    };
    let name = |entity: Option<&Object>| {
        let name = entity.map(|entity| read_text(entity, "name"));
        name.transpose()
    };
    let values = [
        ("date", date(&DateTimeImmutable::now())?.into()),
        (
            "begin",
            date(export.query.begin.as_ref().unwrap_or(&begin))?.into(),
        ),
        (
            "end",
            date(export.query.end.as_ref().unwrap_or(&end))?.into(),
        ),
        (
            "count",
            i64::try_from(items.len()).unwrap_or(i64::MAX).into(),
        ),
        ("duration", duration::format(seconds).into()),
        (
            "duration_decimal",
            format::duration_decimal(locale, seconds)?.into(),
        ),
        ("duration_minutes", (seconds / 60).into()),
        ("total", money(true)?),
        ("total_nc", money(false)?),
        (
            "total_plain",
            if shows_rates { total.into() } else { "".into() },
        ),
        (
            "customers",
            names(items, |item| name(customer_of(item)?.as_ref()))?,
        ),
        (
            "projects",
            names(items, |item| name(item.project.as_ref()))?,
        ),
        (
            "activities",
            names(items, |item| name(item.activity.as_ref()))?,
        ),
        (
            "users",
            names(items, |item| {
                item.user.as_ref().map(display_name_of).transpose()
            })?,
        ),
        ("author", export.user.display_name().into()),
        ("currency", currency.unwrap_or_default().into()),
    ];
    let values = values.into_iter();
    let values = values.map(|(name, value)| (Key::from(format!("export.{name}").as_str()), value));
    Ok(values.collect())
}
