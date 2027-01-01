//! `src/Controller/HelpController.php`: the list of the locales with an
//! example of their formats.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_intl::locales::Locales;

use super::data_table::{Columns, DataTable};
use super::entity_pages::signed_in;
use super::page_setup::PageSetup;
use super::search::{Search, query_object};
use super::{action, deny_access_unless_granted, locale, render};
use crate::error::throwable;
use crate::pagination::Pagination;
use crate::repository::query::{BaseQuery, Order};
use crate::services::Services;
use crate::timesheet::duration;
use crate::{format, locales};

const CLASS: &str = "App\\Controller\\HelpController";
/// The name of the page, the table and the buttons.
const NAME: &str = "help_locales";
/// The examples: a duration in seconds and an amount.
const DURATION: i64 = 46_120;
const AMOUNT: f64 = 2794.83;

/// The columns: the name, the class and the title.
const COLUMNS: [(&str, &str, Option<&str>); 12] = [
    ("name", "alwaysVisible", None),
    ("description", "d-none", None),
    ("date_format", "d-none w-min", Some("Date format")),
    ("time_format", "d-none w-min", Some("Time format")),
    ("language", "d-none w-min", None),
    ("date", "alwaysVisible w-min", None),
    ("time", "alwaysVisible w-min text-center", None),
    ("duration", "d-none w-min text-end", None),
    ("decimal", "d-none w-min text-end", Some("Decimal")),
    ("money", "w-min text-end", Some("rate")),
    ("hour_24", "alwaysVisible w-min text-center", None),
    ("rtl", "d-none w-min text-center", Some("RTL")),
];

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "helpLocale", vec![], show))
}

/// The examples for a locale now, for a time zone.
fn row(
    locale: &str,
    page_locale: &str,
    timezone: &str,
    now: &DateTimeImmutable,
) -> Result<Value, Thrown> {
    let name = |display| {
        let name = Locales::get_name(locale, Some(display));
        name.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))
    };
    let or_null = |text: Option<String>| text.map_or(Value::Null, Value::from);
    #[expect(clippy::cast_precision_loss, reason = "the example is a small number")]
    let hours = (DURATION as f64 / 36.0).round() / 100.0;
    Ok(StdClass::object(php_array![
        "language" => locale,
        "name" => name(locale)?,
        "description" => name(page_locale)?,
        "time_format" => locales::time_format(locale),
        "date_format" => locales::date_format(locale),
        "date" => format::date_short(locale, timezone, now)?,
        "time" => format::time(locale, timezone, now)?,
        "duration" => duration::format(DURATION),
        "decimal" => or_null(format::decimal(locale, hours)?),
        "money" => or_null(format::money(locale, AMOUNT, Some("EUR"), true)?),
        "hour_24" => locales::is_24_hour(locale),
        "rtl" => locales::is_right_to_left(locale),
    ]))
}

/// `buildLocales($request, $service)`.
fn rows(page_locale: &str, timezone: &str) -> Result<Vec<Object>, Thrown> {
    let zone = DateTimeZone::new(timezone).map_err(|error| thrown(&error))?;
    let now = DateTimeImmutable::now().set_timezone(&zone);
    let mut rows = Vec::new();
    for locale in locales::all() {
        let row = row(locale, page_locale, timezone, &now)?;
        rows.extend(row.as_object().cloned());
    }
    Ok(rows)
}

/// `helpLocale()`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let user = signed_in(services)?;
    let records = rows(&locale(request), user.request_timezone()).map_err(throwable)?;
    let mut columns = Columns::default();
    for (name, class, title) in COLUMNS {
        let mut column = php_array!["class" => class, "orderBy" => false];
        if let Some(title) = title {
            column.insert("title", title.into());
        }
        columns.add_column(name, column);
    }
    let size = i64::try_from(records.len()).unwrap_or(i64::MAX);
    let query = BaseQuery::new("id", Order::Ascending);
    let table = DataTable {
        name: NAME.into(),
        query: query_object(
            "App\\Repository\\Query\\BaseQuery",
            &query,
            0,
            &Search::default(),
        ),
        records,
        // All rows are on one page.
        pagination: Pagination::new(size, size, 1),
        pagination_route: None,
        reload_events: "",
        search_form: None,
        batch_form: None,
        columns,
    };
    let parameters = php_array![
        "page_setup" => PageSetup::new(NAME).with_actions(NAME).value(),
        "dataTable" => Value::new_object(table),
    ];
    render(services, request, "help/index.html.twig", parameters)
}
