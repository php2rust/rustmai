//! `Command/CheckAmountsCommand.php` and `Service/AmountCheck.php`: lists the
//! records whose amount an old version of the plugin may have lost.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS, cells, option};
use kimai_rs::doctrine::mapping::TIMESHEET;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{Shortcut, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::Texts;

const LOCALE: &str = "locale";
const COLUMNS: [&str; 9] = [
    "id", "customer", "project", "date", "duration", "amount", "state", "reason", "modified",
];

/// `stoppedBillable()`.
fn stopped_billable(environment: &Environment) -> std::result::Result<QueryBuilder, Thrown> {
    let manager = environment.services.database.manager()?;
    let mut builder = manager.create_query_builder();
    builder
        .from(TIMESHEET, "t", None)?
        .and_where(vec!["t.billable = true".into(), "t.end IS NOT NULL".into()])?;
    Ok(builder)
}

/// `findCalculatedToZero()`: the records with an amount of 0 and a stored
/// rate. Kimai never calculated those without one.
fn calculated_to_zero(environment: &Environment) -> std::result::Result<Vec<Value>, Thrown> {
    let mut builder = stopped_billable(environment)?;
    let columns = [
        "t.id",
        "c.name AS customer",
        "c.currency",
        "p.name AS project",
        "t.date",
        "t.duration",
        "t.rate",
        "t.exported",
        "t.hourlyRate",
        "t.fixedRate",
        "t.modifiedAt AS modified",
    ];
    builder
        .select(columns.map(Value::from).to_vec())?
        .join("t.project", "p", None, None, None)?
        .join("p.customer", "c", None, None, None)?
        .and_where(vec![
            "t.rate = 0".into(),
            "t.hourlyRate IS NOT NULL OR t.fixedRate IS NOT NULL".into(),
        ])?
        .order_by("c.name", None)?
        .add_order_by("p.name", None)?
        .add_order_by("t.begin", None)?;
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    Ok(rows.cloned().collect())
}

/// `countAmountsWithoutRate()`.
fn count_without_rate(environment: &Environment) -> std::result::Result<i64, Thrown> {
    let mut builder = stopped_billable(environment)?;
    let conditions = ["t.rate <> 0", "t.hourlyRate IS NULL", "t.fixedRate IS NULL"];
    builder
        .select(vec!["COUNT(t.id)".into()])?
        .and_where(conditions.map(Value::from).to_vec())?;
    run_now(builder.get_query()?.get_single_scalar_result()).map(|count| to_int(&count))
}

fn text(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

fn date(value: &Value, format: &str) -> Option<String> {
    date_of(value).map(|date| date.format(format))
}

/// `row($entry, $trans)`, in the order of [`COLUMNS`].
fn row(entry: &Value, texts: &Texts) -> std::result::Result<[String; 9], Thrown> {
    let get = |name: &str| {
        let value = entry.as_array().and_then(|row| row.get(&Key::from(name)));
        value.cloned().unwrap_or_default()
    };
    let duration = to_int(&get("duration"));
    let reason = if !get("fixedRate").is_null() {
        "fixed_rate"
    } else if duration == 0 {
        "duration"
    } else if to_float(&get("hourlyRate")) == 0.0 {
        "hourly_rate"
    } else {
        "unclear"
    };
    let is_billed = get("exported").is_truthy();
    let state = if is_billed { "billed" } else { "open" };
    let minutes = duration / 60;
    Ok([
        text(&get("id")),
        text(&get("customer")),
        text(&get("project")),
        date(&get("date"), "Y-m-d").unwrap_or_default(),
        format!("{}:{:02}", minutes / 60, minutes % 60),
        format!("{:.2} {}", to_float(&get("rate")), text(&get("currency"))),
        texts.text(&format!("abrechnung.check.{state}"))?,
        texts.text(&format!("abrechnung.check.reason.{reason}"))?,
        date(&get("modified"), "Y-m-d H:i").unwrap_or_else(|| "–".to_owned()),
    ])
}

/// `kimai:bundle:abrechnung:check-amounts`.
pub(crate) struct CheckAmounts;

impl ConsoleCommand for CheckAmounts {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:bundle:abrechnung:check-amounts",
            "Lists entries whose amount may have been lost by billing (only reads)",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Language of the output: de or en";
        let suggestions = SuggestedValues::default();
        let mode = Some(VALUE_REQUIRED);
        command.add_option(LOCALE, Shortcut::None, mode, text, "en".into(), suggestions)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let locale = option(input, LOCALE)?.unwrap_or_default();
        let texts = Texts::new(&locale);
        let environment = Environment::new()?;
        let text = |name: &str, value: Option<(&str, Value)>| {
            let name = format!("abrechnung.check.{name}");
            let text = match value {
                Some(value) => texts.with(&name, [value]),
                None => texts.text(&name),
            };
            text.map_err(ConsoleError::Thrown)
        };
        let count = |count: i64| Some(("%count%", Value::from(count)));

        let entries = calculated_to_zero(&environment).map_err(ConsoleError::Thrown)?;
        let found = i64::try_from(entries.len()).unwrap_or(i64::MAX);
        style.section(&text("found", count(found))?)?;
        if !entries.is_empty() {
            style.text(&[&text("reason", None)?])?;
            let header = COLUMNS.map(|column| text(&format!("column.{column}"), None));
            let header = header.into_iter().collect::<Result<Vec<_>>>()?;
            let rows = entries.iter().map(|entry| row(entry, &texts));
            let rows = rows.collect::<std::result::Result<Vec<_>, _>>();
            let rows = rows.map_err(ConsoleError::Thrown)?;
            let ids: Vec<_> = rows.iter().map(|[id, ..]| id.clone()).collect();
            let header = header.into_iter().map(Cell::from).collect();
            style.table(header, rows.into_iter().map(cells).collect())?;
            let ids = Value::from(ids.join(","));
            style.text(&[&text("ids", Some(("%ids%", ids)))?])?;
        }

        style.section(&text("limits", None)?)?;
        style.text(&[&text("undetectable", None)?])?;
        let without_rate = count_without_rate(&environment).map_err(ConsoleError::Thrown)?;
        style.text(&[&text("without_rate", count(without_rate))?])?;
        Ok(SUCCESS)
    }
}
