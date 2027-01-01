//! `src/Controller/TimesheetController.php`, `TimesheetTeamController.php` and
//! `TimesheetAbstractController.php`: the time records of the user, and those
//! of all users.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_pages::list;
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::timesheet_form::{create, create_for_many, duplicate, edit};
use super::{
    action, deny_access_unless_granted, redirect_to_route, render, timesheet_batch,
    timesheet_export, url,
};
use crate::error::{message, throwable};
use crate::form::multi_update::{MULTI_UPDATE_NAME, MULTI_UPDATE_TABLE, table_data};
use crate::form::timesheet::{TIMESHEET_ADMIN_EDIT_FORM, TIMESHEET_EDIT_FORM};
use crate::form::toolbar::timesheet::{self as toolbar, TIMESHEET_TOOLBAR_FORM};
use crate::own_field::{self, Location, Owner};
use crate::repository::query::TimesheetQuery;
use crate::repository::timesheet;
use crate::services::Services;
use crate::timesheet::TrackingMode;
use crate::twig::object::view_object;
use crate::user::User;

/// The time records of a controller, with what is not the same in the two.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Records {
    class: &'static str,
    /// The part of a permission for the owner of the records.
    owner: &'static str,
    /// `getTimesheetRoute()`: the list. The other routes start with its name.
    pub(super) route: &'static str,
    /// `getQueryNamePrefix()` and the suffix of a list.
    pub(super) search: &'static str,
    title: &'static str,
    /// The names of the buttons for the list and for a record.
    actions: [&'static str; 2],
    pub(super) form: &'static str,
}

/// `TimesheetController`.
pub(super) static OWN: Records = Records {
    class: "App\\Controller\\TimesheetController",
    owner: "own",
    route: "timesheet",
    search: "MyTimesListing",
    title: "timesheet.title",
    actions: ["timesheets", "timesheet"],
    form: TIMESHEET_EDIT_FORM,
};

/// `TimesheetTeamController`.
pub(super) static TEAM: Records = Records {
    class: "App\\Controller\\TimesheetTeamController",
    owner: "other",
    route: "admin_timesheet",
    search: "TeamTimesListing",
    title: "all_times",
    actions: ["timesheets_team", "timesheet_team"],
    form: TIMESHEET_ADMIN_EDIT_FORM,
};

impl Records {
    /// If these are the records of all users.
    pub(super) fn is_team(&self) -> bool {
        self == &TEAM
    }

    /// A permission for these records, such as `edit_own_timesheet`.
    pub(super) fn permission(&self, action: &str) -> String {
        format!("{action}_{}_timesheet", self.owner)
    }

    /// The route of another page, such as `timesheet_edit`.
    pub(super) fn route_of(&self, page: &str) -> String {
        format!("{}_{page}", self.route)
    }

    /// `getEditRoute()`: who can edit only the own records cannot use the
    /// form for all users.
    fn edit_route(&self, services: &Services) -> Result<String, Throwable> {
        let can_edit = services.is_granted(&self.permission("edit"))?;
        Ok(if can_edit { self } else { &OWN }.route_of("edit"))
    }

    /// `createPageSetup()`.
    pub(super) fn page_setup(&self) -> PageSetup {
        PageSetup::new(self.title).with_help("timesheet.html")
    }
}

fn class_of(services: &Arc<Services>, records: &'static Records) -> Class {
    let class = records.class;
    let page = Parameter::new("page").typed("int");
    let exporter = Parameter::new("exporter").typed("string");
    let id = || vec![Parameter::new("id")];
    let methods: [(_, _, PageBody); 7] = [
        ("indexAction", vec![page], index),
        ("createAction", vec![], create),
        ("editAction", id(), edit),
        ("duplicateAction", id(), duplicate),
        ("exportAction", vec![exporter], timesheet_export::export),
        ("multiUpdateAction", vec![], timesheet_batch::update),
        ("multiDeleteAction", vec![], timesheet_batch::delete),
    ];
    let mut result = Class::new(class);
    for (name, parameters, body) in methods {
        let body = move |services: &_, request: &_, arguments: &[Value]| {
            body(records, services, request, arguments)
        };
        result = result.with_method(action(services, class, name, parameters, body));
    }
    result
}

/// The code of a page for one of the two controllers.
type PageBody =
    fn(&'static Records, &Arc<Services>, &RequestHandle, &[Value]) -> Result<Response, Throwable>;

pub(super) fn class(services: &Arc<Services>) -> Class {
    class_of(services, &OWN)
}

pub(super) fn team_class(services: &Arc<Services>) -> Class {
    let name = "createForMultiUserAction";
    let many = action(services, TEAM.class, name, vec![], create_for_many);
    class_of(services, &TEAM).with_method(many)
}

/// `getToolbarForm($query)`: the search form.
pub(super) fn toolbar_form(
    records: &Records,
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &TimesheetQuery,
    has_order_by_user: bool,
) -> Result<FormRef, Throwable> {
    let action = url(
        services,
        records.route,
        php_array!["page" => query.base.page],
    )?;
    let options = php_array![
        "method" => "GET",
        "action" => action,
        toolbar::INCLUDE_USER => records.is_team(),
        toolbar::ORDER_BY_USER => has_order_by_user,
    ];
    let data = toolbar::data(query);
    factory
        .create_named("", TIMESHEET_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// `getMultiUpdateActionForm()`: the actions for the selected rows.
pub(super) fn batch_form(
    records: &Records,
    services: &Services,
    factory: &dyn FormFactoryInterface,
) -> Result<FormRef, Throwable> {
    let actions = php_array![
        "edit" => url(services, &records.route_of("multi_update"), PhpArray::new())?,
        "delete" => url(services, &records.route_of("multi_delete"), PhpArray::new())?,
    ];
    let options = php_array![
        "action" => url(services, records.route, PhpArray::new())?,
        "method" => "POST",
        "actions" => actions,
    ];
    factory
        .create_named(MULTI_UPDATE_NAME, MULTI_UPDATE_TABLE, table_data(), options)
        .map_err(throwable)
}

/// The columns that the user can see.
fn columns(
    records: &Records,
    services: &Services,
    shows_rates: bool,
    fields: &[Object],
) -> Result<Columns, Throwable> {
    let mode = TrackingMode::active(&services.configuration).map_err(throwable)?;
    let mut columns = Columns::with_selection();
    let mut add = |name, class, sort| columns.add(name, class, sort);
    add("date", "alwaysVisible text-nowrap", SortBy::Field("begin"));
    if records.is_team() || mode.shows_begin_and_end() {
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
    columns.add_fields(fields).map_err(throwable)?;
    let mut add = |name, class, sort| columns.add(name, class, sort);
    if records.is_team() {
        let class = "d-none d-md-table-cell";
        add("username", class, SortBy::Field("user"));
    }
    add("billable", "text-center d-none w-min", SortBy::Name);
    add("exported", "text-center d-none w-min", SortBy::Name);
    add("actions", "actions", SortBy::Name);
    Ok(columns)
}

/// `prepareQuery($query)`: whose records are in the list.
pub(super) fn new_query(
    records: &Records,
    services: &Services,
    user: &User,
) -> Result<TimesheetQuery, Throwable> {
    if records.is_team() {
        return Ok(TimesheetQuery::new(Some(services.viewer(user)?)));
    }
    let mut query = TimesheetQuery::new(None);
    query.user = Some(user.id());
    Ok(query)
}

/// `indexAction($page)`: the list.
fn index(
    records: &'static Records,
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, &records.permission("view"))?;
    let user = services.current_user()?;
    let user = user.ok_or_else(|| message("the list needs a user"))?;

    let mut query = new_query(records, services, &user)?;
    query.base.page = arguments.get(1).map_or(1, to_int).max(1);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(records, services, &*factory, &query, records.is_team())?;
    let Some(search) = handle_search(services, request, &user, &form, records.search)? else {
        return redirect_to_route(services, request, records.route);
    };
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }

    let result = timesheet::find(&services.database, &query).map_err(throwable)?;
    let shows_rates = services.is_granted(&records.permission("view_rate"))?;
    let location = if records.is_team() {
        Location::TeamList
    } else {
        Location::List
    };
    let fields = own_field::columns(Owner::Timesheet, location).map_err(throwable)?;
    let table = DataTable {
        name: if records.is_team() {
            "timesheet_admin".into()
        } else {
            "timesheet".into()
        },
        query: query_object(
            "App\\Repository\\Query\\TimesheetQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some(if records.is_team() {
            "admin_timesheet_paginated"
        } else {
            "timesheet_paginated"
        }),
        reload_events: "kimai.timesheetUpdate kimai.timesheetDelete",
        search_form: Some(form),
        batch_form: Some(batch_form(records, services, &*factory)?),
        columns: columns(records, services, shows_rates, &fields)?,
    };
    let [list_actions, record_actions] = records.actions;
    let page = records.page_setup().with_actions(list_actions);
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
        "action_single" => record_actions,
        "stats" => statistic,
        "showSummary" => shows_summary(&user),
        "metaColumns" => list(fields),
        "allowMarkdown" => !records.is_team(),
        "editRoute" => records.edit_route(services)?,
    ];
    render(services, request, "timesheet/index.html.twig", parameters)
}

/// `includeSummary()`: the user wants a row with the sums of each day.
fn shows_summary(user: &User) -> bool {
    user.preference("daily_stats")
        .is_some_and(|value| !["", "0"].contains(&value))
}
