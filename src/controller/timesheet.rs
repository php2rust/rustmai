//! `src/Controller/TimesheetController.php` and
//! `TimesheetAbstractController.php`: the time records of the user.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_routing::url_generator::ReferenceType;

use super::data_table::{Columns, DataTable, SortBy};
use super::page_setup::PageSetup;
use super::search::{Search, handle_search};
use super::timesheet_form::{create, duplicate, edit};
use super::{
    action, deny_access_unless_granted, redirect_to_route, render, timesheet_batch,
    timesheet_export,
};
use crate::error::{message, throwable};
use crate::form::multi_update::{MULTI_UPDATE_NAME, MULTI_UPDATE_TABLE, table_data};
use crate::form::toolbar::{self, TIMESHEET_TOOLBAR_FORM};
use crate::repository::query::TimesheetQuery;
use crate::repository::timesheet;
use crate::services::Services;
use crate::timesheet::TrackingMode;
use crate::twig::object::view_object;
use crate::user::User;

const CLASS: &str = "App\\Controller\\TimesheetController";
/// `getQueryNamePrefix()` and the suffix of a list.
pub(super) const SEARCH_NAME: &str = "MyTimesListing";
pub(super) const ROUTE: &str = "timesheet";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let page = Parameter::new("page").typed("int");
    let id = || vec![Parameter::new("id")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "indexAction", vec![page], index))
        .with_method(action(services, CLASS, "createAction", vec![], create))
        .with_method(action(services, CLASS, "editAction", id(), edit))
        .with_method(action(services, CLASS, "duplicateAction", id(), duplicate))
        .with_method(action(
            services,
            CLASS,
            "exportAction",
            vec![Parameter::new("exporter").typed("string")],
            timesheet_export::export,
        ))
        .with_method(action(
            services,
            CLASS,
            "multiUpdateAction",
            vec![],
            timesheet_batch::update,
        ))
        .with_method(action(
            services,
            CLASS,
            "multiDeleteAction",
            vec![],
            timesheet_batch::delete,
        ))
}

/// `generateUrl($route, $parameters)`.
pub(super) fn url(
    services: &Services,
    route: &str,
    parameters: PhpArray,
) -> Result<Value, Throwable> {
    let router = &services.router;
    router
        .generate(route.as_bytes(), parameters, ReferenceType::AbsolutePath)
        .map(Value::String)
        .map_err(throwable)
}

/// `getToolbarForm($query)`: the search form.
pub(super) fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &TimesheetQuery,
) -> Result<FormRef, Throwable> {
    let action = url(services, ROUTE, php_array!["page" => query.page])?;
    let options = php_array!["method" => "GET", "action" => action];
    let data = Value::Array(toolbar::data(query));
    factory
        .create_named("", TIMESHEET_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// `getMultiUpdateActionForm()`: the actions for the selected rows.
pub(super) fn batch_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
) -> Result<FormRef, Throwable> {
    let actions = php_array![
        "edit" => url(services, "timesheet_multi_update", PhpArray::new())?,
        "delete" => url(services, "timesheet_multi_delete", PhpArray::new())?,
    ];
    let options = php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        "method" => "POST",
        "actions" => actions,
    ];
    factory
        .create_named(MULTI_UPDATE_NAME, MULTI_UPDATE_TABLE, table_data(), options)
        .map_err(throwable)
}

/// The query as the templates read it.
fn query_object(query: &TimesheetQuery, search: &Search) -> Value {
    let bookmark = search.bookmark.as_ref().map_or(Value::Null, |bookmark| {
        let name = Value::from(bookmark.name.as_str());
        view_object("App\\Entity\\Bookmark", [("getName", name)])
    });
    view_object(
        "App\\Repository\\Query\\TimesheetQuery",
        [
            ("getOrderBy", Value::from(query.order_by.as_str())),
            ("getOrder", Value::from(query.order.keyword())),
            ("countFilter", Value::Int(query.count_filter())),
            ("getBookmark", bookmark),
            ("isBookmarkSearch", Value::Bool(search.is_bookmark)),
        ],
    )
}

/// The columns that the user can see.
fn columns(services: &Services, shows_rates: bool) -> Result<Columns, Throwable> {
    let mode = TrackingMode::active(&services.configuration).map_err(throwable)?;
    let mut columns = Columns::with_selection();
    let mut add = |name, class, sort| columns.add(name, class, sort);
    add("date", "alwaysVisible text-nowrap", SortBy::Field("begin"));
    if mode.shows_begin_and_end() {
        let class = "d-none d-sm-table-cell text-center text-nowrap";
        add("starttime", class, SortBy::Field("begin"));
        add("endtime", class, SortBy::Field("end"));
    }
    if services.configuration.is_break_time_enabled() {
        add("break", "text-end text-nowrap", SortBy::Nothing);
    }
    add("duration", "text-end text-nowrap", SortBy::Name);
    if shows_rates {
        add("hourlyRate", "text-end d-none text-nowrap", SortBy::Name);
        add("internalRate", "text-end text-nowrap d-none", SortBy::Name);
        add("rate", "text-end text-nowrap d-none", SortBy::Name);
    }
    add("customer", "d-none d-md-table-cell", SortBy::Name);
    add("project", "d-none d-xl-table-cell", SortBy::Name);
    add("activity", "d-none d-xl-table-cell", SortBy::Name);
    add("description", "d-none", SortBy::Name);
    add("tags", "d-none", SortBy::Nothing);
    add("billable", "text-center d-none w-min", SortBy::Name);
    add("exported", "text-center d-none w-min", SortBy::Name);
    add("actions", "actions", SortBy::Name);
    Ok(columns)
}

/// `indexAction($page)`: the list. The user must be able to see the own
/// records.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let user = services.current_user()?;
    let user = user.ok_or_else(|| message("the list needs a user"))?;

    let mut query = TimesheetQuery::new(None);
    query.page = arguments.get(1).map_or(1, to_int).max(1);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, SEARCH_NAME)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }
    query.user = Some(user.id());

    let result = timesheet::find(&services.database, &query).map_err(throwable)?;
    let shows_rates = services.is_granted("view_rate_own_timesheet")?;
    let table = DataTable {
        name: "timesheet",
        query: query_object(&query, &search),
        records: result.records,
        pagination: result.pagination,
        pagination_route: "timesheet_paginated",
        reload_events: "kimai.timesheetUpdate kimai.timesheetDelete",
        search_form: form,
        batch_form: batch_form(services, &*factory)?,
        columns: columns(services, shows_rates)?,
    };
    let page = PageSetup::new("timesheet.title")
        .with_help("timesheet.html")
        .with_actions("timesheets");
    let statistic = view_object(
        "App\\Repository\\Result\\TimesheetResultStatistic",
        [
            ("getCount", Value::Int(result.pagination.total)),
            ("getDuration", Value::Int(result.duration)),
        ],
    );
    let parameters = php_array![
        "view_rate" => shows_rates,
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
        "action_single" => "timesheet",
        "stats" => statistic,
        "showSummary" => shows_summary(&user),
        "metaColumns" => PhpArray::new(),
        "allowMarkdown" => true,
        "editRoute" => "timesheet_edit",
    ];
    render(services, request, "timesheet/index.html.twig", parameters)
}

/// `includeSummary()`: the user wants a row with the sums of each day.
fn shows_summary(user: &User) -> bool {
    user.preference("daily_stats")
        .is_some_and(|value| !["", "0"].contains(&value))
}
