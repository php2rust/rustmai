//! `Controller/RevenueController.php`.

use std::collections::BTreeMap;
use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, locale, number_of, render, signed_in,
};
use kimai_rs::date_time_factory::{DateTimeFactory, end_of_month, start_of_month};
use kimai_rs::error::throwable;
use kimai_rs::form::date_range::DateRange;
use kimai_rs::invoice::entity::{CANCELED, NEW, PAID, PENDING};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object as form_view;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::filter::{self, Query};
use crate::form::{REVENUE_FORM, STATUS_CHOICES, USER_CHOICES};
use crate::invoice::amount;
use crate::ledger::{Ledger, PARTIAL, UNPAID, WRITTEN_OFF};
use crate::repository::{Revenues, creators};
use crate::sums::{Line, Lines, Sum};
use crate::{VIEW, is_automatic};

const CLASS: &str = "KimaiPlugin\\RevenueBundle\\Controller\\RevenueController";
/// The fields of the filter in the links of old versions.
const OLD_FIELDS: [&str; 5] = ["comment", "commentMode", "user", "userMode", "costs"];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let index: Body = index;
    Class::new(CLASS).with_method(action(services, CLASS, "index", vec![], index))
}

/// The sums of a currency.
#[derive(Default)]
struct Currency {
    total: Sum,
    statuses: BTreeMap<String, Sum>,
    /// By the row of the filters. Without a condition, the row is -1.
    filters: BTreeMap<Key, Sum>,
}

impl Currency {
    fn value(&self) -> PhpArray {
        let statuses = self.statuses.iter();
        let statuses = statuses.map(|(name, sum)| (Key::from(name.as_str()), sum.value()));
        php_array![
            "total" => self.total.value(),
            "status" => statuses.collect::<PhpArray>(),
        ]
    }

    /// The sums by the row of the filters.
    fn rows(&self) -> PhpArray {
        let rows = self.filters.iter();
        rows.map(|(row, sum)| (row.clone(), sum.value())).collect()
    }
}

/// The values by their names, such as the choices of a form.
fn choices<'a>(values: impl Iterator<Item = (&'a String, Value)>) -> PhpArray {
    values
        .map(|(name, value)| (Key::from(name.as_str()), value))
        .collect()
}

/// `upgradeParameters($parameters, $openStatus)`: the links of old versions
/// have one filter, and the other names of the open states.
fn upgraded(mut parameters: PhpArray, open: &[&str]) -> PhpArray {
    let mut old = PhpArray::new();
    for name in OLD_FIELDS {
        if let Some(value) = parameters.remove(&Key::from(name)) {
            old.insert(name, value);
        }
    }
    let filters = Key::from("filters");
    let has_filters = parameters.get(&filters).is_some_and(|rows| !rows.is_null());
    if !has_filters && !old.is_empty() {
        parameters.insert(filters, PhpArray::list([Value::from(old)]).into());
    }
    let name = Key::from("status");
    if let Some(Value::Array(selected)) = parameters.get(&name).cloned() {
        let mut statuses = Vec::<Value>::new();
        for status in selected.values() {
            let is = |states: &[&str]| states.iter().any(|state| *status == Value::from(*state));
            let new = if is(&[UNPAID, NEW, PENDING]) && !is(open) {
                open.iter().copied().map(Value::from).collect()
            } else {
                vec![status.clone()]
            };
            for status in new {
                if !statuses.contains(&status) {
                    statuses.push(status);
                }
            }
        }
        parameters.insert(name, PhpArray::list(statuses).into());
    }
    parameters
}

/// The sums of the lines by currency.
fn sums(
    revenues: &Revenues<'_>,
    query: &Query,
    lines: &[Line],
) -> Result<BTreeMap<String, Currency>, Thrown> {
    let assigned = if query.filters.len() > 1 {
        revenues.assigned(query, lines)?
    } else {
        BTreeMap::new()
    };
    let mut currencies = BTreeMap::<String, Currency>::new();
    for line in lines {
        let sums = currencies.entry(line.invoice.currency()?).or_default();
        let row = assigned.get(&line.filter_invoice().id()?);
        let row = row.cloned().unwrap_or(Key::Int(-1));
        let status = sums.statuses.entry(line.status.clone()).or_default();
        status.add(line.gross, line.tax);
        let filter = sums.filters.entry(row).or_default();
        filter.add(line.gross, line.tax);
        sums.total.add(line.gross, line.tax);
    }
    // The costs are in the currency of the settings.
    if query.costs() > 0 && !currencies.is_empty() {
        let currency = revenues.default_currency.to_owned();
        currencies.entry(currency).or_default();
    }
    Ok(currencies)
}

/// `describeFilters($query, $creators, $translator)`.
fn descriptions(
    query: &Query,
    creators: &[(String, i64)],
    translator: &RequestTranslator,
) -> Result<PhpArray, Thrown> {
    let text = |key: &str, mode: &str, values: PhpArray| {
        let key = format!("revenue.filter.{key}_{mode}");
        let text = translator.trans(Some(key.as_bytes()), &values, None, None)?;
        Ok::<_, Thrown>(text.to_string_lossy().into_owned())
    };
    let mut rows = PhpArray::new();
    for (index, filter) in &query.filters {
        let mut parts = Vec::new();
        if !filter.term.is_empty() {
            let values = php_array!["%text%" => filter.term.as_str()];
            parts.push(text("comment", &filter.term_mode, values)?);
        }
        if let Some(user) = filter.user {
            let creator = creators.iter().find(|(_, id)| *id == user);
            let name = creator.map_or("", |(name, _)| name);
            let values = php_array!["%name%" => name];
            parts.push(text("user", &filter.user_mode, values)?);
        }
        let row = php_array![
            "label" => parts.join(", "),
            "selecting" => filter.has_condition(),
            "costs" => amount(filter.costs.unwrap_or_default()),
        ];
        rows.insert(index.clone(), row.into());
    }
    Ok(rows)
}

/// The names of the states in the form. If new invoices become `pending`, the
/// difference to `new` has no meaning, and both are "unpaid".
fn labels(translator: &RequestTranslator, open: &[&str]) -> Result<Vec<(String, String)>, Thrown> {
    let states = [PAID, PARTIAL]
        .into_iter()
        .chain(open.iter().copied())
        .chain([WRITTEN_OFF, CANCELED]);
    let labels = states.map(|status| {
        let key = match status {
            PARTIAL | WRITTEN_OFF => format!("invoice_payment.status.{status}"),
            UNPAID => "revenue.unpaid".to_owned(),
            _ => format!("status.{status}"),
        };
        let label = translator.trans(Some(key.as_bytes()), &PhpArray::new(), None, None)?;
        Ok((status.to_owned(), label.to_string_lossy().into_owned()))
    });
    labels.collect()
}

/// The form with the filters.
fn filter_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    query: &Query,
    options: PhpArray,
) -> Result<FormRef, Throwable> {
    let statuses = query.statuses.iter().map(|status| status.as_str().into());
    let data = php_array![
        "daterange" => Value::new_object(DateRange::clone(&query.range)),
        "status" => PhpArray::list(statuses),
        "filters" => PhpArray::new(),
    ];
    let factory = services.form_factory(request, &signed_in(services)?)?;
    factory
        .create_named("", REVENUE_FORM, data.into(), options)
        .map_err(throwable)
}

fn by_currency(
    currencies: &BTreeMap<String, Currency>,
    value: impl Fn(&Currency) -> PhpArray,
) -> PhpArray {
    let values = currencies.iter().map(|(currency, sums)| {
        let value = Value::from(value(sums));
        (Key::from(currency.as_str()), value)
    });
    values.collect()
}

/// What the page shows for the filters.
#[derive(Default)]
struct Evaluation {
    /// The last day is first.
    lines: Lines,
    currencies: BTreeMap<String, Currency>,
    /// These invoices are no revenue, so they have their own tables.
    cancellations: Value,
    write_offs: Value,
}

impl Evaluation {
    fn new(revenues: &Revenues<'_>, query: &Query) -> Result<Self, Thrown> {
        let mut lines = revenues.lines(query)?;
        let currencies = sums(revenues, query, &lines.all)?;
        let mut keys = Vec::new();
        for line in lines.all {
            keys.push((line.day(), line.invoice.id()?, line));
        }
        keys.sort_by(|one, other| (&other.0, other.1).cmp(&(&one.0, one.1)));
        lines.all = keys.into_iter().map(|(.., line)| line).collect();
        let cancellations = if query.has(&[CANCELED]) {
            revenues.cancellations(query)?.into_value()
        } else {
            Value::Null
        };
        let write_offs = if query.has(&[WRITTEN_OFF]) {
            revenues.write_offs(query)?
        } else {
            Value::Null
        };
        Ok(Self {
            lines,
            currencies,
            cancellations,
            write_offs,
        })
    }
}

fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let user = signed_in(services)?;
    let viewer = services.viewer(&user)?;
    let configuration = &services.configuration;
    let translator = RequestTranslator::new(locale(request));
    let open: &[&str] = if is_automatic(configuration) {
        &[UNPAID]
    } else {
        &[NEW, PENDING]
    };
    let labels = labels(&translator, open).map_err(throwable)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let now = dates.date("now").map_err(throwable)?;
    let month = start_of_month(&now).and_then(|begin| Ok([begin, end_of_month(&now)?]));
    let [begin, end] = month.map_err(throwable)?;
    let mut query = Query::new(&begin, &end).map_err(throwable)?;

    let ledger = Ledger::new(&services.database, configuration);
    let creators = creators(&ledger, &viewer).map_err(throwable)?;
    let currency = configuration.default_currency();
    let statuses = labels
        .iter()
        .map(|(status, label)| (label, status.as_str().into()));
    let users = creators.iter().map(|(name, id)| (name, Value::Int(*id)));
    let zone = begin.get_timezone();
    let options = php_array![
        "method" => "GET",
        STATUS_CHOICES => choices(statuses),
        USER_CHOICES => choices(users),
        "currency" => currency.as_str(),
    ];
    let form = filter_form(services, request, &query, options)?;
    // Without parameters, the page has this month with the payments.
    let (parameters, year) = request.with(|request| {
        Ok::<_, Throwable>((
            request.query().all().clone(),
            number_of(request.query(), "year")?,
        ))
    })?;
    if ["daterange", "status"].map(|name| parameters.contains_key(&Key::from(name))) != [false; 2] {
        let parameters = upgraded(parameters, open);
        form.submit(parameters.into(), true).map_err(throwable)?;
        if let Value::Array(data) = form.get_data().map_err(throwable)? {
            query.apply(&data);
        }
    }
    let is_valid = !form.is_submitted() || form.is_valid().map_err(throwable)?;

    let revenues = Revenues::new(&ledger, &viewer, &currency, &query).map_err(throwable)?;
    let Evaluation {
        lines,
        currencies,
        cancellations,
        write_offs,
    } = if is_valid {
        Evaluation::new(&revenues, &query).map_err(throwable)?
    } else {
        Evaluation::default()
    };

    // The table with the months is always there.
    let this_year = now.format("Y").parse().unwrap_or_default();
    let year = if (2000..=2100).contains(&year) {
        year
    } else {
        this_year
    };
    let of_year = query.of_year(year, &zone).map_err(throwable)?;
    let monthly = revenues.year(&of_year).map_err(throwable)?;
    let revenue = query.statuses.iter().map(String::as_str);
    let revenue = revenue.filter(|status| ![CANCELED, WRITTEN_OFF].contains(status));
    let positions = lines.all.iter().map(Line::value);
    let positions = positions.collect::<Result<Vec<_>, _>>().map(PhpArray::list);
    let parameters = php_array![
        "page_setup" => PageSetup::new("revenue.title").value(),
        "form" => form_view(&form.create_view(None).map_err(throwable)?),
        "valid" => is_valid,
        "year" => year,
        "current_year" => this_year,
        "monthly" => monthly,
        "query" => filter::value(&query),
        "labels" => choices(labels.iter().map(|(status, label)| (status, label.as_str().into()))),
        "filters" => descriptions(&query, &creators, &translator).map_err(throwable)?,
        "filter_sums" => by_currency(&currencies, Currency::rows),
        "currencies" => by_currency(&currencies, Currency::value),
        "cost_currency" => currency.as_str(),
        "positions" => positions.map_err(throwable)?,
        "without_date" => lines.undated.into_value(),
        "faulty" => revenues.faulty(&query).map_err(throwable)?.into_value(),
        "canceled" => lines.canceled,
        "cancellations" => cancellations,
        "write_offs" => write_offs,
        "revenue_status" => PhpArray::list(revenue.map(Value::from)),
        "has_partial" => query.has(&[PARTIAL]),
        "has_open" => query.has(open),
        "has_payments" => query.has(&[PAID, PARTIAL]),
    ];
    render(services, request, "@Revenue/revenue.html.twig", parameters)
}
