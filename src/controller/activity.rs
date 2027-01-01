//! `src/Controller/ActivityController.php`: the list of the activities. The
//! pages for one activity are in `activity_form.rs` and
//! `activity_details.rs`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_export::entity_file;
use super::entity_pages::{Deletion, Detail, EntityPages, Routes, list, now, signed_in};
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::{
    Body, action, activity_details, activity_form, deny_access_unless_granted_on,
    redirect_to_route, render, url,
};
use crate::activity::{link, service};
use crate::budget::Owner;
use crate::doctrine::mapping::{ACTIVITY, ACTIVITY_RATE};
use crate::error::throwable;
use crate::export::entity::{ACTIVITY_COLUMNS, Extra};
use crate::form::activity::{ACTIVITY_RATE_FORM, ACTIVITY_TEAM_PERMISSION_FORM};
use crate::form::select::ACTIVITY_TYPE;
use crate::form::toolbar::activity::{self as toolbar, ACTIVITY_TOOLBAR_FORM};
use crate::own_field::{self, Location};
use crate::repository::activity;
use crate::repository::query::ActivityQuery;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\ActivityController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "ActivityQuery";
const ROUTE: &str = "admin_activity";

/// The pages for one activity.
pub(super) const PAGES: EntityPages = EntityPages {
    class: ACTIVITY,
    name: "activity",
    owner: Owner::Activity,
    page_setup,
    routes: Routes {
        list: ROUTE,
        details: "activity_details",
        permissions: "admin_activity_permissions",
        create_team: "activity_team_create",
        delete: "admin_activity_delete",
        edit_rate: "admin_activity_rate_edit",
    },
    rate: Detail {
        class: ACTIVITY_RATE,
        form: ACTIVITY_RATE_FORM,
        add: "admin_activity_rate_add",
    },
    permission_form: ACTIVITY_TEAM_PERMISSION_FORM,
    link,
    deletion: Deletion {
        event: "kimai.activityDelete",
        field: ACTIVITY_TYPE,
        replacements: |manager, viewer, deleted, _| {
            activity::replacements(manager, viewer, deleted)
        },
        delete: service::delete,
    },
};

pub(super) fn class(services: &Arc<Services>) -> Class {
    let id_of = |name| Parameter::new(name).typed("int");
    let id = || vec![id_of("id")];
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("indexAction", vec![id_of("page")], index))
        .with_method(action("exportAction", vec![], export))
        .with_method(action("createAction", vec![], activity_form::create))
        .with_method(action(
            "createWithProjectAction",
            vec![id_of("project")],
            activity_form::create_with_project,
        ))
        .with_method(action("editAction", id(), activity_form::edit))
        .with_method(action("teamPermissionsAction", id(), |s, r, a| {
            PAGES.permissions(s, r, a)
        }))
        .with_method(action("createTeam", id(), |s, r, a| {
            PAGES.create_team(s, r, a)
        }))
        .with_method(action("deleteAction", id(), |s, r, a| {
            PAGES.delete(s, r, a)
        }))
        .with_method(action("detailsAction", id(), activity_details::details))
        .with_method(action("addRateAction", id(), |s, r, a| {
            PAGES.add_rate(s, r, a)
        }))
        .with_method(action(
            "editRateAction",
            vec![id_of("id"), id_of("rate")],
            |s, r, a| PAGES.edit_rate(s, r, a),
        ))
}

/// `createPageSetup()`.
pub(super) fn page_setup() -> PageSetup {
    PageSetup::new("activities").with_help("activity.html")
}

/// `getToolbarForm($query)`: the search form.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &ActivityQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
    ];
    let data = toolbar::data(query);
    factory
        .create_named("", ACTIVITY_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// The columns that the user can see.
fn columns(services: &Services, fields: &[Object]) -> Result<Columns, Throwable> {
    let activity = Value::from("activity");
    let mut columns = Columns::default();
    columns.add("name", "alwaysVisible", SortBy::Name);
    columns.add("project", "d-none", SortBy::Name);
    columns.add_with_title("comment", "d-none", "description");
    columns.add_with_title("number", "d-none w-min", "activity_number");
    columns.add_fields(fields).map_err(throwable)?;
    for (name, permission) in [("budget", "budget_money"), ("timeBudget", "budget_time")] {
        if services.is_granted_on(permission, &activity)? {
            columns.add_with_title(name, "d-none text-end w-min", name);
        }
    }
    columns.add("billable", "d-none text-center w-min", SortBy::Nothing);
    columns.add("team", "text-center w-min", SortBy::Nothing);
    columns.add("visible", "d-none text-center w-min", SortBy::Name);
    columns.add("actions", "actions", SortBy::Name);
    Ok(columns)
}

/// `indexAction($page)`: the list.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted_on(services, "listing", &"activity".into())?;
    let user = signed_in(services)?;
    let mut query = ActivityQuery::new(services.viewer(&user)?);
    query.base.page = arguments.get(1).map_or(1, to_int).max(1);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, QUERY)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }

    let manager = services.database.manager().map_err(throwable)?;
    let result = activity::find(manager, &query).map_err(throwable)?;
    let fields =
        own_field::columns(own_field::Owner::Activity, Location::List).map_err(throwable)?;
    let table = DataTable {
        name: "activity_admin".into(),
        query: query_object(
            "App\\Repository\\Query\\ActivityQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("admin_activity_paginated"),
        reload_events: "kimai.activityUpdate kimai.activityDelete kimai.activityTeamUpdate",
        search_form: Some(form),
        batch_form: None,
        columns: columns(services, &fields)?,
    };
    let page = page_setup().with_actions("activities");
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
        "metaColumns" => list(fields),
        "defaultCurrency" => services.configuration.default_currency(),
        "now" => DateTime::object(now(&user)?),
    ];
    render(services, request, "activity/index.html.twig", parameters)
}

/// `exportAction()`: a workbook with all activities that the search finds.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted_on(services, "listing", &"activity".into())?;
    let user = signed_in(services)?;
    let mut query = ActivityQuery::new(services.viewer(&user)?);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let parameters = request.with(|request| request.query().all().clone());
    form.submit(Value::Array(parameters), false)
        .map_err(throwable)?;
    toolbar::apply(&form, &mut query).map_err(throwable)?;

    let manager = services.database.manager().map_err(throwable)?;
    let activities = activity::find_all(manager, &query).map_err(throwable)?;
    entity_file(
        services,
        request,
        &ACTIVITY_COLUMNS,
        Extra::Fields(own_field::Owner::Activity, Location::Export),
        &activities,
        "activities",
    )
}
