//! `src/Controller/ExportController.php`: the page that puts time records in
//! a file for a customer.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object as form_object;
use symfony_http_foundation::header_utils::{DISPOSITION_ATTACHMENT, DISPOSITION_INLINE};
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;
use symfony_security_csrf::csrf_token::CsrfToken;

use super::entity_pages::signed_in;
use super::export_template::{create, edit};
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::timesheet_export::{Export, Page, query_view};
use super::{Body, action, deny_access_unless_granted, redirect_to_route, render, url};
use crate::date_time_factory::{
    DateTimeFactory, end_of_day, end_of_month, start_of_day, start_of_month,
};
use crate::doctrine::entity::id;
use crate::error::throwable;
use crate::export::{Exporter, find, renderers};
use crate::form::toolbar::export::{
    self as toolbar, EXPORT_TOOLBAR_FORM, ExportQuery, INCLUDE_EXPORT,
};
use crate::form::toolbar::timesheet::INCLUDE_USER;
use crate::own_field::Location;
use crate::plugin::plugins;
use crate::repository::query::{Order, State, TimesheetQuery};
use crate::repository::timesheet::{self, CustomerStatistic};
use crate::services::Services;
use crate::twig::object::view_object;
use crate::user::User;

const CLASS: &str = "App\\Controller\\ExportController";
const ROUTE: &str = "export";
/// `getSearchName($query)`.
const QUERY: &str = "ExportQuery";
/// The records that the page shows.
const PREVIEW: i64 = 500;

pub(super) fn class(services: &Arc<Services>) -> Class {
    let template = vec![Parameter::new("exportTemplate").typed("int")];
    let edit = action(services, CLASS, "editExportTemplate", template, edit);
    let action = |name, body: Body| action(services, CLASS, name, vec![], body);
    Class::new(CLASS)
        .with_method(action("createExportTemplate", create))
        .with_method(edit)
        .with_method(action("indexAction", index))
        .with_method(action("export", export))
}

/// `getDefaultQuery()`: the records of this month that are not exported.
fn default_query(services: &Services, user: &User) -> Result<ExportQuery, Throwable> {
    let today = DateTimeFactory::for_user(user).and_then(|dates| dates.date("now"));
    let today = today.map_err(throwable)?;
    let mut records = TimesheetQuery::new(Some(services.viewer(user)?));
    records.base.order = Order::Ascending;
    records.begin = Some(start_of_month(&today).map_err(throwable)?);
    records.end = Some(end_of_month(&today).map_err(throwable)?);
    records.state = Some(State::Stopped);
    records.is_exported = Some(false);
    Ok(ExportQuery::new(records))
}

/// `getToolbarForm($query, $method)`.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &ExportQuery,
    method: &str,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        INCLUDE_USER => services.is_granted("view_other_timesheet")?,
        INCLUDE_EXPORT => services.is_granted("edit_export_other_timesheet")?,
        "method" => method,
        "attr" => php_array!["id" => "export-form"],
    ];
    factory
        .create_named("", EXPORT_TOOLBAR_FORM, toolbar::data(query), options)
        .map_err(throwable)
}

/// `sanitizeQuery($query)`: the days of the period are complete.
fn complete_days(query: &mut TimesheetQuery) -> Result<(), Throwable> {
    let begin = query.begin.as_ref().map(start_of_day);
    query.begin = begin.transpose().map_err(throwable)?;
    let end = query.end.as_ref().map(end_of_day);
    query.end = end.transpose().map_err(throwable)?;
    Ok(())
}

/// `ExportableResult`: the variable `preview`.
fn preview_view(statistic: Vec<CustomerStatistic>, records: Vec<Object>) -> Value {
    let statistic = statistic.into_iter().map(|row| {
        view_object(
            "App\\Export\\ExportableResultStatistic",
            [
                ("getCustomer", Value::Object(row.customer)),
                ("getCount", Value::Int(row.count)),
                ("getDuration", Value::Int(row.duration)),
                ("getRate", Value::Float(row.rate)),
            ],
        )
    });
    let records = records.into_iter().map(Value::Object);
    view_object(
        "App\\Export\\ExportableResult",
        [
            ("getStatistic", PhpArray::list(statistic).into()),
            ("getExportItems", PhpArray::list(records).into()),
        ],
    )
}

/// The buttons for the file formats, in groups.
fn buttons(exporters: &[Exporter]) -> PhpArray {
    let mut groups = PhpArray::new();
    for exporter in exporters {
        let group = Key::from(exporter.group());
        let mut buttons = match groups.get(&group) {
            Some(Value::Array(buttons)) => buttons.clone(),
            _ => PhpArray::new(),
        };
        let button = php_array![
            "title" => exporter.title.as_str(),
            "internal" => exporter.is_stored,
        ];
        buttons.insert(exporter.id.as_str(), Value::from(button));
        groups.insert(group, Value::from(buttons));
    }
    groups
}

/// `getMaximumResults($query)`: the most records of an export, if a plugin sets
/// a limit.
fn maximum() -> Option<i64> {
    let mut plugins = plugins().iter().rev();
    plugins.find_map(|plugin| plugin.maximum_export_items())
}

/// `indexAction()`: the search form, the first records and the buttons.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_export")?;
    let user = signed_in(services)?;
    let default = default_query(services, &user)?;
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &default, "GET")?;
    let Some(search) = handle_search(services, request, &user, &form, QUERY)? else {
        return redirect_to_route(services, request, ROUTE);
    };

    let limit = maximum().unwrap_or(i64::MAX);
    let performs = request.with(|request| request.query().has("performSearch"));
    let mut preview = Value::Null;
    let mut query = default.clone();
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
        let is_wanted = search.bookmark.is_some() || performs;
        if is_wanted && form.is_valid().map_err(throwable)? {
            complete_days(&mut query.records)?;
            let found = timesheet::preview(&services.database, &query.records, PREVIEW.min(limit));
            let (statistic, records) = found.map_err(throwable)?;
            preview = preview_view(statistic, records);
        }
    }

    let exporters = renderers(&services.database).map_err(throwable)?;
    let owner = if services.is_granted("view_other_timesheet")? {
        "other"
    } else {
        "own"
    };
    let view = form.create_view(None).map_err(throwable)?;
    let search = query_object(
        "App\\Repository\\Query\\ExportQuery",
        &query.records.base,
        query.records.count_changes(&default.records),
        &search,
    );
    // The button of the form reads the query.
    view.set_var("data", search.clone());
    let parameters = php_array![
        "page_setup" => PageSetup::new("export").with_help("export.html").value(),
        "query" => search,
        "preview" => preview,
        "form" => form_object(&view),
        "buttons" => buttons(&exporters),
        "max_export_items" => limit,
        "show_rates" => services.is_granted(&format!("view_rate_{owner}_timesheet"))?,
    ];
    render(services, request, "export/index.html.twig", parameters)
}

/// An error for a form that the page cannot send.
fn denied(text: &str) -> Throwable {
    throwable(SecurityError::access_denied(text))
}

/// `export()`: the file.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "create_export")?;
    let token = request.with(|request| request.request().all().get(&Key::from("_token")).cloned());
    let token = match token {
        Some(Value::String(token)) => Some(token.to_string_lossy().into_owned()),
        _ => None,
    };
    let token = CsrfToken::new("export.data", token.as_deref());
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if !is_valid.map_err(throwable)? {
        return Err(denied("Invalid security token for export."));
    }
    // The token is no field of the form.
    request.with_mut(|request| request.request_mut().remove("_token"));

    let user = signed_in(services)?;
    let mut query = default_query(services, &user)?;
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query, "POST")?;
    form.handle_request(&RequestObject::value(request.clone()))
        .map_err(throwable)?;
    if form.is_submitted() {
        if !form.is_valid().map_err(throwable)? {
            return Err(denied("Export form validation failed."));
        }
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }

    let missing = |text| HttpException::not_found(HttpArgs::message(text)).throwable();
    let renderer = query.renderer.as_ref();
    let renderer = renderer.ok_or_else(|| missing("Missing export renderer"))?;
    let exporters = renderers(&services.database).map_err(throwable)?;
    let exporter = find(exporters, renderer);
    let exporter = exporter.ok_or_else(|| missing("Unknown export renderer"))?;
    let exporter = exporter.for_user(&user);

    complete_days(&mut query.records)?;
    services.prepare_preferences(&user, Location::Export)?;
    let records = timesheet::find_all(&services.database, &query.records).map_err(throwable)?;
    if let Some(limit) = maximum()
        && usize::try_from(limit).is_ok_and(|limit| records.len() > limit)
    {
        let text = format!(
            "Limit reached! Found more than the allowed maximum of {limit} items for export."
        );
        return Err(throwable(Thrown::new(
            "TooManyItemsExportException",
            text,
            0,
        )));
    }
    let ids = records.iter().map(id).collect::<Result<Vec<_>, _>>();
    let ids = ids.map_err(throwable)?;
    let export = Export {
        query: &query.records,
        view: query_view(None, &query.records),
        shows_rates: services.is_granted("view_rate_other_timesheet")?,
        page: Page::Sums,
    };
    let document = export.document(services, request, &user, &exporter, records)?;
    // Only a file that a user can make again is shown in the browser.
    let response = document.response(if query.marks_as_exported {
        DISPOSITION_ATTACHMENT
    } else {
        DISPOSITION_INLINE
    })?;
    if query.marks_as_exported {
        timesheet::set_exported(&services.database, &ids).map_err(throwable)?;
    }
    Ok(response)
}
