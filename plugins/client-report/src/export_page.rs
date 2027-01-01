//! `EventSubscriber/ExportPageSubscriber.php`: a button on the export page,
//! which opens the form of a new link with the filters of the page.

use kimai_rs::doctrine::entity::text;
use kimai_rs::plugin::PageView;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use twig::Error;

use crate::TEAMLEAD;
use crate::manage::CREATE_ROUTE;
use crate::request::{DAY, trim};

/// The formats of a day. Kimai has a pattern of ICU for each locale, which
/// PHP's dates cannot read, so the original tries it in vain.
const FORMATS: [&str; 4] = ["d.m.Y", DAY, "m/d/Y", "d/m/Y"];

/// `onContentStart($event)`.
pub(crate) fn button(page: &PageView<'_>) -> Result<String, Error> {
    if page.route != Some("export") || !(page.is_granted)(TEAMLEAD, &Value::Null)? {
        return Ok(String::new());
    }
    let services = page.database.services();
    let request = services.and_then(|services| services.request_stack.get_current_request());
    let query = request.map(|request| request.with(|request| request.query().all().clone()));
    let url = page.path(CREATE_ROUTE, prefill(&query.unwrap_or_default()))?;
    page.render(
        "@ClientReport/export/button.html.twig",
        php_array!["url" => url],
    )
}

/// The values of a list that are numbers.
fn numbers(query: &PhpArray, name: &str) -> Vec<String> {
    let values = query.get(&Key::from(name)).and_then(Value::as_array);
    let values = values
        .into_iter()
        .flat_map(PhpArray::values)
        .filter_map(text);
    values
        .filter(|value| is_numeric(value.as_bytes()))
        .collect()
}

/// The first value of a list, if it is a number.
fn first(query: &PhpArray, name: &str) -> Option<i64> {
    let values = query.get(&Key::from(name))?.as_array()?;
    let value = text(values.get(&Key::from(0))?)?;
    is_numeric(value.as_bytes()).then(|| to_int(&value.into()))
}

/// `prefill($request)`.
fn prefill(query: &PhpArray) -> PhpArray {
    let value = |name: &str| {
        query
            .get(&Key::from(name))
            .and_then(text)
            .unwrap_or_default()
    };
    let mut parameters = PhpArray::new();
    if let Some([begin, end]) = date_range(&value("daterange")) {
        parameters.insert("begin", begin.into());
        parameters.insert("end", end.into());
    }
    if let Some(project) = first(query, "projects") {
        parameters.insert("project", project.into());
    } else if let Some(customer) = first(query, "customers") {
        parameters.insert("customer", customer.into());
    }
    if value("billable") == "1" {
        parameters.insert("nonBillable", 0.into());
    }
    for name in ["users", "activities"] {
        let ids = numbers(query, name);
        if !ids.is_empty() {
            parameters.insert(name, ids.join(",").into());
        }
    }
    parameters
}

/// `parseDateRange($range)`.
fn date_range(range: &str) -> Option<[String; 2]> {
    let parts: Vec<_> = range.split(" - ").collect();
    let [begin, end] = parts.as_slice() else {
        return None;
    };
    Some([day(trim(begin))?, day(trim(end))?])
}

/// `parseDate($value, $formats)`.
fn day(value: &str) -> Option<String> {
    FORMATS.iter().find_map(|format| {
        let date = DateTimeImmutable::create_from_format(format, value, None).ok()?;
        (date.format(format) == value).then(|| date.format(DAY))
    })
}
